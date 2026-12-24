//! Moderating a friend's server from your own Wisp. A member asks over the friends channel (the
//! message is signed, so the host's Wisp knows who asks); the host's Wisp checks the role it gave
//! that friend, does what was asked, and answers with the server as the member may see it.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex as SyncMutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;
use wisp_core::hosting::players::{self, List};
use wisp_core::hosting::roles::{Member, Power, Role};
use wisp_core::hosting::HostedServer;
use wisp_core::netlog::Level;
use wisp_core::social::{Message, ModAction, ModView, Moderating};

use super::{GONE, RunState, lock, netlog, process_of, store, view};
use crate::Paths;

/// How long a member waits for the host's Wisp to do something, and to only say how it is: that
/// takes a second or two when it's there.
const ANSWER_WAIT: Duration = Duration::from_secs(25);
const LOOK_WAIT: Duration = Duration::from_secs(10);

/// Asks waiting for the host's answer, by session.
/// Where a friend's answer goes: the view, or why they couldn't do it.
type Answer = oneshot::Sender<Result<ModView, String>>;
static ASKS: LazyLock<SyncMutex<HashMap<String, Answer>>> = LazyLock::new(Default::default);

/// Tells a friend member what their role on a server is now (None: they have none), so their
/// Wisp lists the server to moderate.
pub(super) async fn tell_member(app: &AppHandle, server: &HostedServer, member: &Member, role: Option<&Role>) {
    let Some(friend) = &member.friend else {
        return;
    };
    let message = Message::ServerRole { server_id: server.id.clone(), server_name: server.name.clone(), role: role.map(|role| role.name.clone()), powers: role.map(|role| role.powers.clone()).unwrap_or_default() };
    if let Err(problem) = crate::social::send(app, friend, &message).await {
        netlog(app, Some(&server.id), Level::Warn, "roles", &format!("Couldn't tell {} about their role: {problem}", member.name));
    }
}

/// The friend who plays as `name`, when exactly one does: a role given by typing their name is
/// theirs to use from their own Wisp too.
pub(super) fn friend_called(app: &AppHandle, name: &str) -> Option<String> {
    let social = app.try_state::<crate::social::Social>()?;
    let data = social.data();
    let mut called = data.friends.iter().filter(|friend| friend.profile.name.eq_ignore_ascii_case(name));
    let friend = called.next()?;
    called.next().is_none().then(|| friend.code.clone())
}

/// A friend came online: their Wisp hears again about the roles they have here. The first time may
/// have been lost, or the role given before Wisp knew the player was this friend.
pub fn remind(app: &AppHandle, friend: &str) {
    static REMINDED: LazyLock<SyncMutex<std::collections::HashSet<String>>> = LazyLock::new(Default::default);
    if !lock(&REMINDED).insert(friend.to_string()) {
        return;
    }
    let (app, friend) = (app.clone(), friend.to_string());
    tauri::async_runtime::spawn(async move {
        let store = store(&app.state::<Paths>());
        for server in store.list() {
            let theirs = |member: &Member| member.friend.as_deref() == Some(&friend) || (member.friend.is_none() && friend_called(&app, &member.name).as_deref() == Some(&friend));
            let Some(mut member) = server.roles.members.iter().find(|member| theirs(member)).cloned() else {
                continue;
            };
            if member.friend.is_none() {
                member.friend = Some(friend.clone());
                let _ = store.update(&server.id, |server| {
                    server.roles.members.iter_mut().filter(|known| known.name == member.name).for_each(|known| known.friend = member.friend.clone());
                });
            }
            tell_member(&app, &server, &member, server.roles.role(&member.role)).await;
        }
    });
}

/// The server is being deleted: friends with a role on it stop seeing it.
pub(super) async fn gone(app: &AppHandle, server: &HostedServer) {
    for member in &server.roles.members {
        tell_member(app, server, member, None).await;
    }
}

/// A member's ask, from the friends channel: done if their role allows it, and answered.
pub async fn answer(app: AppHandle, from: String, server_id: String, session: String, action: ModAction) {
    let result = act(&app, &from, &server_id, action).await;
    let message = match result {
        Ok(view) => Message::ModerateAnswer { session, view: Some(view), error: None },
        Err(error) => Message::ModerateAnswer { session, view: None, error: Some(error) },
    };
    let _ = crate::social::send(&app, &from, &message).await;
}

/// The host answered: whoever's waiting gets it.
pub fn answered(session: &str, view: Option<ModView>, error: Option<String>) {
    if let Some(waiting) = lock(&ASKS).remove(session) {
        let _ = waiting.send(view.ok_or_else(|| error.unwrap_or_else(|| "The host's Wisp didn't say what happened.".into())));
    }
}

async fn act(app: &AppHandle, from: &str, server_id: &str, action: ModAction) -> Result<ModView, String> {
    let server = store(&app.state::<Paths>()).get(server_id).ok_or(GONE)?;
    let member = server.roles.members.iter().find(|member| member.friend.as_deref() == Some(from)).cloned().ok_or(format!("You don't have a role on {} anymore.", server.name))?;
    let role = server.roles.role(&member.role).cloned().ok_or(format!("You don't have a role on {} anymore.", server.name))?;
    let may = |power: Power| role.has(power) || (role.has(Power::Operator) && !matches!(power, Power::WispConsole | Power::WispPower));
    let refuse = |what: &str| Err(format!("Your role on {} doesn't let you {what}.", server.name));
    let running = || process_of(app, server_id).filter(|process| process.state() == RunState::Running);
    let name_ok = |name: &str| if wisp_core::hosting::players::valid_name(name) { Ok(()) } else { Err("Minecraft names are 3 to 16 letters, numbers or underscores.".to_string()) };
    let who = format!("{} ({})", member.name, role.name);
    let done = match &action {
        ModAction::Look => None,
        ModAction::Kick { name } => {
            if !may(Power::Kick) {
                return refuse("kick players");
            }
            name_ok(name)?;
            let process = running().ok_or(format!("{} isn't running.", server.name))?;
            process.send(&format!("kick {name}")).await.map_err(|error| error.to_string())?;
            Some(format!("kicked {name}"))
        }
        ModAction::Ban { name } | ModAction::Pardon { name } => {
            if !may(Power::Ban) {
                return refuse("ban players");
            }
            name_ok(name)?;
            let ban = matches!(action, ModAction::Ban { .. });
            super::set_server_player(server_id.to_string(), List::Banned, name.clone(), ban, app.clone()).await?;
            Some(format!("{} {name}", if ban { "banned" } else { "unbanned" }))
        }
        ModAction::Whitelist { name, add } => {
            if !may(Power::Whitelist) {
                return refuse("change the whitelist");
            }
            name_ok(name)?;
            let lists = super::set_server_player(server_id.to_string(), List::Whitelist, name.clone(), *add, app.clone()).await?;
            if *add && lists.expects(List::Whitelist, name) {
                return Err("Their gamertag couldn't be looked up right now. Ask them to join: they're turned away once, and let in from then on.".into());
            }
            Some(format!("{} {name} {} the whitelist", if *add { "added" } else { "took" }, if *add { "to" } else { "off" }))
        }
        ModAction::Command { command } => {
            if !role.has(Power::WispConsole) {
                return refuse("use the console");
            }
            let command: String = command.trim().trim_start_matches('/').chars().filter(|c| !c.is_control()).take(256).collect();
            if command.is_empty() {
                return Err("Type a command first.".into());
            }
            let process = running().ok_or(format!("{} isn't running.", server.name))?;
            process.send(&command).await.map_err(|error| error.to_string())?;
            Some(format!("ran /{command}"))
        }
        ModAction::Start | ModAction::Stop | ModAction::Restart => {
            if !role.has(Power::WispPower) {
                return refuse("start and stop it");
            }
            let id = server_id.to_string();
            match action {
                ModAction::Start => drop(super::start_hosted_server(id, app.clone()).await?),
                ModAction::Stop => drop(super::stop_hosted_server(id, app.clone()).await?),
                _ => {
                    // Restarting waits for the server to stop: answer meanwhile.
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = super::restart_hosted_server(id, app).await;
                    });
                }
            }
            Some(match action {
                ModAction::Start => "started it".to_string(),
                ModAction::Stop => "stopped it".to_string(),
                _ => "restarted it".to_string(),
            })
        }
    };
    if let Some(done) = done {
        netlog(app, Some(server_id), Level::Info, "moderation", &format!("{who} {done}, from their Wisp."));
    }
    Ok(view_for(app, server_id, &role))
}

/// The server as a member with this role sees it.
fn view_for(app: &AppHandle, id: &str, role: &Role) -> ModView {
    let store = store(&app.state::<Paths>());
    let Some(server) = store.get(id) else {
        return ModView { name: String::new(), state: "stopped".into(), players: Vec::new(), max_players: 0, role: role.name.clone(), powers: role.powers.clone(), whitelist: Vec::new(), banned: Vec::new(), console: Vec::new(), phones: false };
    };
    let dir = store.dir_of(id);
    let shown = view(app, server.clone());
    let names = |list: List| dir.as_deref().map(|dir| players::read(dir, list).into_iter().map(|entry| entry.name).collect()).unwrap_or_default();
    let manages = |power: Power| role.has(power) || role.has(Power::Operator);
    ModView {
        name: server.name.clone(),
        state: shown.state.to_string(),
        players: shown.players.clone(),
        max_players: shown.max_players,
        role: role.name.clone(),
        powers: role.powers.clone(),
        whitelist: if manages(Power::Whitelist) { names(List::Whitelist) } else { Vec::new() },
        banned: if manages(Power::Ban) { names(List::Banned) } else { Vec::new() },
        console: if role.has(Power::WispConsole) { process_of(app, id).map(|process| process.console().into_iter().rev().take(120).rev().map(|line| line.text).collect()).unwrap_or_default() } else { Vec::new() },
        phones: server.phones.is_some(),
    }
}

/// A friend's server we moderate, as the Servers page lists it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeratedServer {
    #[serde(flatten)]
    server: Moderating,
    host_name: String,
    /// The friend seems to be there. When they don't, asking most likely gets no answer.
    host_on: bool,
}

#[tauri::command]
pub async fn get_moderated_servers(app: AppHandle) -> Result<Vec<ModeratedServer>, String> {
    let social = app.state::<crate::social::Social>();
    let data = social.data();
    Ok(data.moderating.iter().map(|server| ModeratedServer { server: server.clone(), host_name: data.name_of(&server.host), host_on: crate::social::is_online(&app, &server.host) }).collect())
}

/// Asks a friend's Wisp to do something on their server (or just how it is), and waits for the
/// answer.
#[tauri::command]
pub async fn moderate_server(host: String, server_id: String, action: ModAction, app: AppHandle) -> Result<ModView, String> {
    let session = wisp_core::journal::new_id(crate::now_ms());
    let wait = if matches!(action, ModAction::Look) { LOOK_WAIT } else { ANSWER_WAIT };
    let (sender, receiver) = oneshot::channel();
    lock(&ASKS).insert(session.clone(), sender);
    let message = Message::Moderate { server_id, session: session.clone(), action };
    if let Err(problem) = crate::social::send(&app, &host, &message).await {
        lock(&ASKS).remove(&session);
        return Err(problem);
    }
    match tokio::time::timeout(wait, receiver).await {
        Ok(Ok(answer)) => answer,
        _ => {
            lock(&ASKS).remove(&session);
            let host = app.state::<crate::social::Social>().data().name_of(&host);
            Err(format!("{host}'s Wisp isn't answering. Their computer may be asleep, or Wisp closed there."))
        }
    }
}

//! Roles on a hosted server, made real (see `wisp_core::hosting::roles` for what they are).
//! Operators the roles make go in ops.json before the server starts (and through the console
//! while it runs, where that can be done at once). LuckPerms hears through the console: while the
//! server's down, or before LuckPerms is loaded, its commands wait in the server's queue.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{LazyLock, Mutex as SyncMutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use wisp_core::hosting::gamertags::{self, Found};
use wisp_core::hosting::permissions::{self, Got};
use wisp_core::hosting::players::{self, List};
use wisp_core::hosting::roles::{self, Enforcement, Member, Power, Role};
use wisp_core::hosting::{HostedServer, content};
use wisp_core::netlog::Level;

use super::{Change, GONE, HostedView, Properties, RunState, emit, lock, netlog, process_of, signs_in_through_wisp, store, view, written_as};
use crate::{Network, Paths};

/// Servers that loaded LuckPerms when they last came up (one added while a server runs only
/// works once it restarts).
static LOADED: LazyLock<SyncMutex<HashSet<String>>> = LazyLock::new(Default::default);

/// What enforces roles on this kind of server.
fn best_enforcement(server: &HostedServer) -> Enforcement {
    roles::enforcement(server.loader, server.software)
}

/// What enforces them on this one now.
fn enforcement_of(server: &HostedServer) -> Enforcement {
    server.roles.enforced_by(best_enforcement(server))
}

/// Whether what enforces roles here is in the server's folder.
fn has_luckperms(server: &HostedServer, dir: &Path) -> bool {
    enforcement_of(server) != Enforcement::Levels && luckperms_in(server, dir)
}

/// Whether LuckPerms (and what it needs here, in a version that works with it) is in the server's
/// folder.
fn luckperms_in(server: &HostedServer, dir: &Path) -> bool {
    let Enforcement::LuckPerms { vanilla_permissions } = best_enforcement(server) else {
        return false;
    };
    if vanilla_permissions {
        return permissions::both_work(dir);
    }
    std::fs::read_dir(dir.join("plugins")).into_iter().flatten().flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        name.contains("luckperms") && name.ends_with(".jar")
    })
}

/// Sends LuckPerms commands now if the server's up with LuckPerms loaded, else keeps them for
/// when it is.
async fn tell(app: &AppHandle, id: &str, commands: Vec<String>) {
    if commands.is_empty() {
        return;
    }
    let loaded = lock(&LOADED).contains(id);
    match process_of(app, id).filter(|process| process.state() == RunState::Running && loaded) {
        Some(process) => {
            for command in commands {
                let _ = process.send(&command).await;
            }
        }
        None => {
            let _ = store(&app.state::<Paths>()).update(id, |server| server.roles.queued.extend(commands));
        }
    }
}

/// Who LuckPerms is told about: it takes no names with a dot, so phone players go by UUID.
fn called(app: &AppHandle, id: &str, name: &str) -> String {
    let known = || super::phones::known_uuid(app, id, &store(&app.state::<Paths>()).dir_of(id)?, name);
    if name.starts_with('.') { known().unwrap_or_else(|| name.to_string()) } else { name.to_string() }
}

/// The server is up: what LuckPerms was waiting to hear, and every member put in their group
/// (LuckPerms only finds players it has seen, so this is done again when they join).
pub(super) async fn ready(app: &AppHandle, id: &str) {
    let store = store(&app.state::<Paths>());
    let (Some(server), Some(dir)) = (store.get(id), store.dir_of(id)) else {
        return;
    };
    if !has_luckperms(&server, &dir) {
        lock(&LOADED).remove(id);
        return;
    }
    lock(&LOADED).insert(id.to_string());
    let Some(process) = process_of(app, id) else {
        return;
    };
    let queued = server.roles.queued.clone();
    if !queued.is_empty() {
        let _ = store.update(id, |server| server.roles.queued.clear());
        netlog(app, Some(id), Level::Info, "roles", &format!("Told LuckPerms about the roles ({} changes).", queued.len()));
    }
    let members: Vec<String> = server.roles.members.iter().flat_map(|member| roles::member_commands(&called(app, id, &member.name), None, server.roles.role(&member.role))).collect();
    for command in queued.into_iter().chain(members) {
        let _ = process.send(&command).await;
    }
}

/// A member joined: their group again, now that LuckPerms knows them.
pub(super) async fn joined(app: &AppHandle, id: &str, name: &str) {
    let Some(server) = store(&app.state::<Paths>()).get(id) else {
        return;
    };
    if !lock(&LOADED).contains(id) {
        return;
    }
    let Some(member) = server.roles.member(name) else {
        return;
    };
    let commands = roles::member_commands(&called(app, id, &member.name), None, server.roles.role(&member.role));
    if let Some(process) = process_of(app, id) {
        for command in commands {
            let _ = process.send(&command).await;
        }
    }
}

/// The operator level a member's role gives here.
fn level_of(server: &HostedServer, role: Option<&Role>) -> Option<u8> {
    let role = role?;
    match enforcement_of(server) {
        Enforcement::Levels => role.level(),
        Enforcement::LuckPerms { .. } => role.has(Power::Operator).then_some(4),
    }
}

/// Who a name is to the server, for its operator list.
async fn uuid_for(app: &AppHandle, id: &str, dir: &Path, name: &str) -> Result<String, String> {
    if name.starts_with('.') {
        return match super::phones::uuid_of(app, id, dir, name).await {
            Found::Player(uuid) => Ok(uuid),
            _ => Err("they play on a phone and haven't joined yet".into()),
        };
    }
    if let Some(entry) = players::read(dir, List::Ops).into_iter().find(|entry| entry.name.eq_ignore_ascii_case(name)) {
        return Ok(entry.uuid);
    }
    let online = Properties::read(dir).get("online-mode").is_none_or(|value| value.trim() == "true");
    if online && !signs_in_through_wisp() {
        let found = players::mojang_profile(&app.state::<Network>().client, name).await?;
        return found.map(|entry| entry.uuid).ok_or(format!("Mojang has no player called {name}."));
    }
    Ok(wisp_core::accounts::offline_uuid(name))
}

/// Before the server starts: LuckPerms where roles need it and it isn't there (it's come out for
/// this version since, or its jar went), one that works with Vanilla Permissions where the two
/// don't (that crashes the server when someone joins), then the operators.
pub(super) async fn before_start(app: &AppHandle, id: &str, dir: &Path) {
    if let Some(server) = store(&app.state::<Paths>()).get(id) {
        if let Err(message) = add_luckperms(app, &server, dir).await {
            netlog(app, Some(id), Level::Warn, "roles", &format!("Couldn't get LuckPerms: {message}"));
        }
        if best_enforcement(&server) != Enforcement::Levels && server.software.is_none() && permissions::both_clash(dir) {
            // Roles don't need them (or they couldn't be fetched just now).
            match permissions::get(&app.state::<Network>().downloads, &server, dir).await {
                Ok(Got::Ready(_)) => netlog(app, Some(id), Level::Info, "roles", "This LuckPerms and Vanilla Permissions crash a server together, so Wisp put in versions that work with each other."),
                _ => {
                    let _ = permissions::set_vanilla_aside(dir);
                    netlog(app, Some(id), Level::Warn, "roles", "This LuckPerms and Vanilla Permissions crash a server together, so Wisp turned Vanilla Permissions off for now.");
                }
            }
        }
    }
    write_operators(app, id, dir).await;
}

/// Before the server starts (it reads ops.json then): members' operator levels as their roles
/// say, and operator status Wisp gave taken back from players whose role no longer gives it.
/// Operators the host made by hand stay as they are.
async fn write_operators(app: &AppHandle, id: &str, dir: &Path) {
    let store = store(&app.state::<Paths>());
    let Some(server) = store.get(id) else {
        return;
    };
    let levels = server.roles.levels(enforcement_of(&server));
    let mut opped = Vec::new();
    for (name, level) in &levels {
        match uuid_for(app, id, dir, name).await {
            Ok(uuid) => {
                if players::set_op_level(dir, name, &uuid, *level).is_ok() {
                    opped.push(name.clone());
                }
            }
            Err(message) => netlog(app, Some(id), Level::Warn, "roles", &format!("Couldn't make {name} an operator for their role: {message}")),
        }
    }
    for name in server.roles.opped.iter().filter(|name| !levels.iter().any(|(kept, _)| kept.eq_ignore_ascii_case(name))) {
        let _ = players::remove(dir, List::Ops, name);
    }
    let _ = store.update(id, |server| server.roles.opped = opped);
}

/// A member's operator level changed. A stopped server's file changes now; a running one makes
/// operators (at the server's own level, 4) and takes operator status away at once, and other
/// levels when it restarts. True when it waits for a restart.
async fn operators_now(app: &AppHandle, id: &str, name: &str, before: Option<u8>, after: Option<u8>) -> bool {
    let store = store(&app.state::<Paths>());
    let Some(dir) = store.dir_of(id) else {
        return false;
    };
    if before == after {
        return false;
    }
    let Some(process) = process_of(app, id).filter(|process| !process.state().is_over()) else {
        write_operators(app, id, &dir).await;
        return false;
    };
    let server_level = Properties::read(&dir).get("op-permission-level").and_then(|level| level.trim().parse::<u8>().ok()).unwrap_or(4);
    match after {
        Some(level) if level == server_level => {
            if name.starts_with('.') {
                // Found their own way, and kept for later when the server hasn't seen them yet.
                let _ = super::phones::set_player(app, id, List::Ops, name, true).await;
            } else {
                let _ = process.send(&List::Ops.command(true, name)).await;
            }
            let _ = store.update(id, |server| {
                if !server.roles.opped.iter().any(|opped| opped.eq_ignore_ascii_case(name)) {
                    server.roles.opped.push(name.to_string());
                }
            });
            false
        }
        None => {
            let ours = store.get(id).is_some_and(|server| server.roles.opped.iter().any(|opped| opped.eq_ignore_ascii_case(name)));
            if ours {
                let _ = process.send(&List::Ops.command(false, name)).await;
                let _ = store.update(id, |server| server.roles.opped.retain(|opped| !opped.eq_ignore_ascii_case(name)));
            }
            false
        }
        Some(_) => true,
    }
}

/// Adds LuckPerms (and Vanilla Permissions on Fabric and Quilt) when a role first needs it, and
/// has every role's group made when the server next comes up. What was added: nothing when it isn't
/// out for the server's version yet, where roles go by operator levels meanwhile.
async fn add_luckperms(app: &AppHandle, server: &HostedServer, dir: &Path) -> Result<Vec<String>, String> {
    let best = best_enforcement(server);
    let Enforcement::LuckPerms { vanilla_permissions } = best else {
        return Ok(Vec::new());
    };
    if has_luckperms(server, dir) || !server.roles.needs_luckperms(best) {
        return Ok(Vec::new());
    }
    let network = app.state::<Network>();
    let mut added = Vec::new();
    if !luckperms_in(server, dir) {
        let got = if vanilla_permissions {
            permissions::get(&network.downloads, server, dir).await?
        } else if content::has_version(&network.client, server, roles::LUCKPERMS).await? {
            Got::Ready(content::install(&network.downloads, server, dir, roles::LUCKPERMS).await?)
        } else {
            Got::NotOut
        };
        match got {
            Got::Ready(names) => added = names,
            Got::NotOut => {
                if !server.roles.levels_only {
                    let _ = store(&app.state::<Paths>()).update(&server.id, |server| server.roles.levels_only = true);
                    netlog(app, Some(&server.id), Level::Info, "roles", &format!("LuckPerms isn't out for Minecraft {} yet, so roles go by operator levels here until it is.", server.game_version));
                }
                return Ok(Vec::new());
            }
        }
    }
    let groups = roles::all_group_commands(&server.roles);
    let _ = store(&app.state::<Paths>()).update(&server.id, |server| {
        server.roles.levels_only = false;
        server.roles.queued.retain(|command| !groups.contains(command));
        server.roles.queued.splice(0..0, groups.clone());
    });
    if !added.is_empty() {
        netlog(app, Some(&server.id), Level::Info, "roles", &format!("Added {} so roles work here.", added.join(" and ")));
    }
    emit(app, &server.id, Change::Changed);
    Ok(added)
}

/// What a change to roles did, for the page to say.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RolesChanged {
    server: HostedView,
    /// Plugins or mods Wisp added so roles work (they work once the server restarts).
    added: Vec<String>,
    /// Some of it applies when the server restarts.
    restart: bool,
}

fn changed(app: &AppHandle, id: &str, added: Vec<String>, restart: bool) -> Result<RolesChanged, String> {
    let server = store(&app.state::<Paths>()).get(id).ok_or(GONE)?;
    emit(app, id, Change::Changed);
    let running = process_of(app, id).is_some_and(|process| !process.state().is_over());
    Ok(RolesChanged { server: view(app, server), restart: restart || (running && !added.is_empty()), added })
}

/// Someone given a role can join: on the whitelist, when the server keeps one. (Losing the role
/// doesn't take them off it: they may have been on it before.)
async fn let_in(app: &AppHandle, id: &str, dir: &Path, name: &str) {
    if !needs_letting_in(dir, name) {
        return;
    }
    match super::set_server_player(id.to_string(), List::Whitelist, name.to_string(), true, app.clone()).await {
        Ok(_) => netlog(app, Some(id), Level::Info, "roles", &format!("{name} is on the whitelist too, so they can join.")),
        Err(message) => netlog(app, Some(id), Level::Warn, "roles", &format!("Couldn't put {name} on the whitelist, so they can't join yet: {message}")),
    }
}

/// Whether the server's whitelist would turn `name` away.
fn needs_letting_in(dir: &Path, name: &str) -> bool {
    let whitelist_on = Properties::read(dir).get("white-list").is_some_and(|value| value.trim() == "true");
    whitelist_on && !players::read(dir, List::Whitelist).iter().any(|entry| entry.name == name)
}

/// Gives a player a role, changes theirs, or takes it away (`role` None).
#[tauri::command]
pub async fn set_server_member(id: String, name: String, role: Option<String>, friend: Option<String>, app: AppHandle) -> Result<RolesChanged, String> {
    let name = name.trim().to_string();
    let name = if name.starts_with('.') {
        gamertags::player_name(&gamertags::clean(&name).ok_or("Gamertags are letters, numbers and spaces.")?)
    } else if wisp_core::accounts::valid_username(&name) {
        written_as(&app, &name)
    } else {
        return Err("Minecraft names are 3 to 16 letters, numbers or underscores.".into());
    };
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let dir = store.dir_of(&id).ok_or(GONE)?;
    if let Some(role) = &role
        && server.roles.role(role).is_none()
    {
        return Err("That role no longer exists.".into());
    }
    let before = server.roles.role_of(&name).cloned();
    let had_friend = server.roles.member(&name).and_then(|member| member.friend.clone()).or_else(|| super::moderation::friend_called(&app, &name));
    let server = store
        .update(&id, |server| {
            server.roles.members.retain(|member| !member.name.eq_ignore_ascii_case(&name));
            if let Some(role) = &role {
                server.roles.members.push(Member { name: name.clone(), role: role.clone(), friend: friend.clone().or(had_friend.clone()) });
            }
        })
        .map_err(|error| error.to_string())?;
    let after = role.as_deref().and_then(|role| server.roles.role(role)).cloned();
    if role.is_some() {
        crate::learn_name(&app, &name);
        let_in(&app, &id, &dir, &name).await;
    }
    let had_level = level_of(&server, before.as_ref());
    let added = add_luckperms(&app, &server, &dir).await?;
    // Adding it (or finding it isn't out for this version) changes what enforces roles.
    let server = store.get(&id).ok_or(GONE)?;
    if has_luckperms(&server, &dir) {
        tell(&app, &id, roles::member_commands(&called(&app, &id, &name), before.as_ref(), after.as_ref())).await;
    }
    let restart = operators_now(&app, &id, &name, had_level, level_of(&server, after.as_ref())).await;
    // A friend with Wisp hears about it, so their Wisp lists the server to moderate.
    let told = Member { name: name.clone(), role: role.clone().unwrap_or_default(), friend: server.roles.member(&name).and_then(|member| member.friend.clone()).or(had_friend) };
    super::moderation::tell_member(&app, &server, &told, after.as_ref()).await;
    let what = match &after {
        Some(role) => format!("{name} is a {} now.", role.name),
        None => format!("{name} has no role now."),
    };
    netlog(&app, Some(&id), Level::Info, "roles", &what);
    changed(&app, &id, added, restart)
}

/// A role as the page sends it: no id yet for a new one.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleEdit {
    #[serde(default)]
    id: Option<String>,
    name: String,
    powers: Vec<Power>,
}

/// Sets the server's roles: renamed, their powers changed, new ones, and ones taken away (their
/// members lose them).
#[tauri::command]
pub async fn set_server_roles(id: String, roles_sent: Vec<RoleEdit>, app: AppHandle) -> Result<RolesChanged, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let dir = store.dir_of(&id).ok_or(GONE)?;
    let mut after: Vec<Role> = Vec::new();
    for edit in roles_sent {
        let name = edit.name.trim().chars().take(32).collect::<String>();
        if name.is_empty() {
            return Err("Every role needs a name.".into());
        }
        if after.iter().any(|role| role.name.eq_ignore_ascii_case(&name)) {
            return Err(format!("There are two roles called {name}."));
        }
        let id = match edit.id.filter(|id| server.roles.role(id).is_some()) {
            Some(id) => id,
            None => roles::new_id(&name, &[server.roles.roles.clone(), after.clone()].concat()),
        };
        let mut powers: Vec<Power> = Vec::new();
        for power in edit.powers {
            if !powers.contains(&power) {
                powers.push(power);
            }
        }
        after.push(Role { id, name, powers });
    }
    let before = server.roles.roles.clone();
    let gone: Vec<Member> = server.roles.members.iter().filter(|member| !after.iter().any(|role| role.id == member.role)).cloned().collect();
    let server = store
        .update(&id, |server| {
            server.roles.roles = after.clone();
            server.roles.members.retain(|member| after.iter().any(|role| role.id == member.role));
        })
        .map_err(|error| error.to_string())?;

    let mut previous = server.clone();
    previous.roles.roles = before.clone();
    let added = add_luckperms(&app, &server, &dir).await?;
    // Adding it (or finding it isn't out for this version) changes what enforces roles.
    let server = store.get(&id).ok_or(GONE)?;
    if has_luckperms(&server, &dir) {
        let mut commands = Vec::new();
        for role in after.iter().filter(|role| !role.has(Power::Operator)) {
            let was = before.iter().find(|was| was.id == role.id).filter(|was| !was.has(Power::Operator));
            commands.extend(roles::group_commands(was, role));
        }
        for role in before.iter().filter(|role| !after.iter().any(|kept| kept.id == role.id) && !role.has(Power::Operator)) {
            commands.push(format!("lp deletegroup {}", role.group()));
        }
        for member in &gone {
            commands.extend(roles::member_commands(&called(&app, &id, &member.name), before.iter().find(|role| role.id == member.role), None));
        }
        // A role that became (or stopped being) Operator moves its members in or out of the group.
        for member in &server.roles.members {
            let was = before.iter().find(|role| role.id == member.role);
            let now = after.iter().find(|role| role.id == member.role);
            if was.map(|role| role.has(Power::Operator)) != now.map(|role| role.has(Power::Operator)) {
                commands.extend(roles::member_commands(&called(&app, &id, &member.name), was, now));
            }
        }
        tell(&app, &id, commands).await;
    }
    let mut restart = false;
    for member in server.roles.members.iter().chain(gone.iter()) {
        let was = level_of(&previous, before.iter().find(|role| role.id == member.role));
        let now = level_of(&server, server.roles.role(&member.role).filter(|_| server.roles.member(&member.name).is_some()));
        restart |= operators_now(&app, &id, &member.name, was, now).await;
    }
    // Friends whose role changed (or went) hear about it.
    for member in server.roles.members.iter().filter(|member| member.friend.is_some()) {
        let was = before.iter().find(|role| role.id == member.role);
        let now = server.roles.role(&member.role);
        if was != now {
            super::moderation::tell_member(&app, &server, member, now).await;
        }
    }
    for member in gone.iter().filter(|member| member.friend.is_some()) {
        super::moderation::tell_member(&app, &server, member, None).await;
    }
    netlog(&app, Some(&id), Level::Info, "roles", "The roles changed.");
    changed(&app, &id, added, restart)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_lets_someone_in_only_where_a_whitelist_would_stop_them() {
        let folder = std::env::temp_dir().join(format!("wisp-role-lets-in-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let dir = folder.as_path();
        assert!(!needs_letting_in(dir, "Friend"));
        std::fs::write(dir.join("server.properties"), "white-list=true\n").unwrap();
        assert!(needs_letting_in(dir, "Friend"));
        players::add(dir, List::Whitelist, "Friend", "00000000-0000-0000-0000-000000000000", 0).unwrap();
        assert!(!needs_letting_in(dir, "Friend"));
        std::fs::write(dir.join("server.properties"), "white-list=false\n").unwrap();
        assert!(!needs_letting_in(dir, "Stranger"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

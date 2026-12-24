//! Wisp on the player's own phone, linked to this Wisp (see wisp_core::companion for how the two
//! reach each other). A linked phone asks for the same things this window asks for, by the same
//! names; `answer` is the whole list of what it may ask. Anything that opens a window or a folder
//! here, reads a path of this computer's, or has to do with accounts and settings isn't on it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Listener, Manager};
use wisp_core::companion::{Desk, LinkCode, Seat};

use crate::hosting::{self, moderation, phones, roles, voice};
use crate::social::{self, Social};
use crate::{Paths, connections, fence, notifications, playit, server_chat, spectate};

/// Phones came, went, or linked.
pub const COMPANION_EVENT: &str = "companion";

pub struct Companion {
    desk: Option<Desk>,
    listening: AtomicBool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionView {
    /// This build shows phones at all: the phone app is still being tested.
    available: bool,
    phones: Vec<Seat>,
}

/// Whether to show the phone app: testers' builds and ones built on this computer.
fn available() -> bool {
    cfg!(debug_assertions) || crate::tester_updates::on() || std::env::var_os("WISP_COMPANION").is_some()
}

pub fn manage(app: &tauri::App, data: &std::path::Path) {
    let desk = available().then(|| Desk::new(data, &wisp_core::device::DeviceInfo::current().name).ok()).flatten();
    app.manage(Companion { desk, listening: AtomicBool::new(false) });
}

/// Listens for linked phones, when there are any.
pub fn start(app: &AppHandle) {
    let Some(desk) = app.state::<Companion>().desk.clone() else {
        return;
    };
    {
        let (asked, told) = (app.clone(), app.clone());
        desk.answer_with(
            Arc::new(move |_, method, params| {
                let app = asked.clone();
                // The commands' futures are large; each ask has its own task, so one that goes
                // wrong takes nothing else down.
                Box::pin(async move {
                    tauri::async_runtime::spawn(async move { answer(&app, &method, params).await }).await.unwrap_or_else(|_| Err("Something went wrong in Wisp on your computer.".into()))
                })
            }),
            Arc::new(move || {
                let _ = told.emit(COMPANION_EVENT, ());
            }),
        );
    }
    if desk.has_phones() {
        listen(app, desk);
    }
}

/// Passes on what happens here, and keeps trying until the relays are reached.
fn listen(app: &AppHandle, desk: Desk) {
    if app.state::<Companion>().listening.swap(true, Ordering::Relaxed) {
        return;
    }
    for name in [
        hosting::HOSTING_EVENT,
        social::SOCIAL_EVENT,
        social::CHAT_EVENT,
        social::TYPING_EVENT,
        server_chat::SERVER_CHATS_EVENT,
        connections::CONNECTIONS_EVENT,
        notifications::NOTIFICATION_EVENT,
        playit::PLAYIT_EVENT,
    ] {
        let desk = desk.clone();
        app.listen_any(name, move |event| {
            desk.happened(name, serde_json::from_str(event.payload()).unwrap_or(Value::Null));
        });
    }
    tauri::async_runtime::spawn(async move {
        while desk.start().await.is_err() {
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        }
    });
}

fn view(app: &AppHandle) -> CompanionView {
    let state = app.state::<Companion>();
    CompanionView { available: state.desk.is_some(), phones: state.desk.as_ref().map(Desk::phones).unwrap_or_default() }
}

#[tauri::command]
pub async fn get_companion(app: AppHandle) -> Result<CompanionView, String> {
    Ok(view(&app))
}

/// A code for a phone to scan. Works once, for ten minutes.
#[tauri::command]
pub async fn new_companion_code(app: AppHandle) -> Result<LinkCode, String> {
    let desk = app.state::<Companion>().desk.clone().ok_or("This build of Wisp doesn't link phones yet.")?;
    let code = desk.new_code().await.map_err(|error| format!("Couldn't make a code: {error}"))?;
    listen(&app, desk);
    Ok(code)
}

#[tauri::command]
pub async fn forget_companion_code(app: AppHandle) -> Result<(), String> {
    if let Some(desk) = &app.state::<Companion>().desk {
        desk.forget_code();
    }
    Ok(())
}

/// Unlinks a phone: it can't reach this computer from now on.
#[tauri::command]
pub async fn unlink_companion(id: String, app: AppHandle) -> Result<CompanionView, String> {
    let desk = app.state::<Companion>().desk.clone().ok_or("No phone is linked.")?;
    desk.unlink(&id).await;
    Ok(view(&app))
}

/// One of an ask's values, by the name the window's own calls use.
fn value<T: DeserializeOwned>(params: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(params.get(name).cloned().unwrap_or(Value::Null)).map_err(|_| "Wisp on your phone and your computer are different versions. Update both.".to_string())
}

fn give<T: Serialize>(result: Result<T, String>) -> Result<Value, String> {
    serde_json::to_value(result?).map_err(|error| error.to_string())
}

/// Everything a linked phone may ask for.
async fn answer(app: &AppHandle, method: &str, params: Value) -> Result<Value, String> {
    /// Runs a command with values taken from the ask by name, then the app.
    macro_rules! run {
        ($command:path $(, $name:literal)*) => {
            give($command($(value(&params, $name)?,)* app.clone()).await)
        };
    }
    /// The same for commands that also take one of the app's states.
    macro_rules! with {
        ($state:ty; $command:path $(, $name:literal)*) => {
            give($command($(value(&params, $name)?,)* app.clone(), app.state::<$state>()).await)
        };
    }
    match method {
        // Servers.
        "get_hosted_servers" => run!(hosting::get_hosted_servers),
        "get_hosted_server" => run!(hosting::get_hosted_server, "id"),
        "start_hosted_server" => run!(hosting::start_hosted_server, "id"),
        "stop_hosted_server" => run!(hosting::stop_hosted_server, "id"),
        "restart_hosted_server" => run!(hosting::restart_hosted_server, "id"),
        "agree_server_eula" => run!(hosting::agree_server_eula, "id"),
        "play_hosted_server" => run!(hosting::play_hosted_server, "id"),
        "invite_to_server" => run!(hosting::invite_to_server, "id", "code"),
        "create_hosted_server" => run!(hosting::create_hosted_server, "request"),
        "get_server_software_versions" => run!(hosting::get_server_software_versions, "software"),
        "update_hosted_server" => run!(hosting::update_hosted_server, "id", "changes"),
        "delete_hosted_server" => run!(hosting::delete_hosted_server, "id"),
        "send_server_command" => run!(hosting::send_server_command, "id", "command"),
        "get_server_console" => run!(hosting::get_server_console, "id"),
        "get_server_properties" => run!(hosting::get_server_properties, "id"),
        "set_server_properties" => run!(hosting::set_server_properties, "id", "values"),
        // Players and roles.
        "get_server_players" => run!(hosting::get_server_players, "id"),
        "set_server_player" => run!(hosting::set_server_player, "id", "list", "name", "add"),
        "set_server_member" => run!(roles::set_server_member, "id", "name", "role", "friend"),
        "set_server_roles" => run!(roles::set_server_roles, "id", "roles"),
        // Mods and plugins.
        "get_server_content" => run!(hosting::get_server_content, "id"),
        "search_server_content" => run!(hosting::search_server_content, "id", "query", "offset", "sort", "categories"),
        "install_server_content" => run!(hosting::install_server_content, "id", "projectId"),
        "get_server_content_updates" => run!(hosting::get_server_content_updates, "id"),
        "update_server_content" => run!(hosting::update_server_content, "id", "files"),
        "set_server_content_enabled" => run!(hosting::set_server_content_enabled, "id", "file", "enabled"),
        "remove_server_content" => run!(hosting::remove_server_content, "id", "file"),
        "put_back_server_mod" => run!(hosting::put_back_server_mod, "id", "file"),
        "set_server_platform" => run!(hosting::set_server_platform, "id", "platform"),
        "companion_add_file" => add_file(app, &params).await,
        "get_project" => give(crate::get_project(value(&params, "id")?, app.state(), app.state()).await),
        // World and backups.
        "get_server_backups" => run!(hosting::get_server_backups, "id"),
        "back_up_server" => run!(hosting::back_up_server, "id"),
        "restore_server_backup" => run!(hosting::restore_server_backup, "id", "backup"),
        "set_server_world" => run!(hosting::set_server_world, "id", "source"),
        "get_home" => give(crate::get_home(app.state::<Paths>()).await).map(worlds_and_setups),
        // How it looks in the game's list.
        "get_server_look" => run!(hosting::get_server_look, "id"),
        "set_server_look" => run!(hosting::set_server_look, "id", "motd", "icon"),
        // Its address, phones, voice chat, and how joining went.
        "set_up_server_address" => run!(hosting::set_up_server_address, "id"),
        "check_server_address" => run!(hosting::check_server_address, "id"),
        "get_playit" => give(playit::get_playit(app.clone()).await),
        "get_playit_account" => give(playit::get_playit_account(app.clone()).await),
        "reconnect_playit" => give(playit::reconnect_playit(app.clone()).await),
        "remove_playit_tunnel" => run!(hosting::address::remove_playit_tunnel, "id"),
        "renew_server_address" => run!(hosting::address::renew_server_address, "id"),
        "leave_server_private" => run!(hosting::address::leave_server_private, "id"),
        "check_phones" => run!(phones::check_phones, "id"),
        "set_phones" => run!(phones::set_phones, "id", "on"),
        "get_phone_code" => run!(phones::get_phone_code, "id"),
        "set_up_voice_chat" => run!(voice::set_up_voice_chat, "id"),
        "dismiss_voice_chat" => run!(voice::dismiss_voice_chat, "id"),
        "remove_voice_chat" => run!(voice::remove_voice_chat, "id"),
        "get_connection_log" => run!(connections::get_connection_log, "serverId"),
        "get_received_reports" => run!(connections::get_received_reports, "serverId"),
        "get_fence" => run!(fence::get_fence, "whose", "id"),
        "set_fence" => run!(fence::set_fence, "whose", "id", "on"),
        "get_system_memory" => give(crate::get_system_memory().await),
        "get_versions" => give(crate::get_versions(app.state()).await),
        // Watching a server's world.
        "spectate_open" => run!(spectate::spectate_open, "id", "dimension"),
        "spectate_chunks" => run!(spectate::chunks_for_phone, "id", "dimension", "chunks"),
        "spectate_now" => run!(spectate::spectate_now, "id"),
        "spectate_skin" => run!(spectate::spectate_skin, "name"),
        // Friends' servers we help run.
        "get_moderated_servers" => run!(moderation::get_moderated_servers),
        "moderate_server" => run!(moderation::moderate_server, "host", "serverId", "action"),
        // Friends and chats.
        "get_social" => run!(social::get_social),
        "add_friend" => with!(Social; social::add_friend, "code", "note"),
        "look_up_friend" => run!(social::look_up_friend, "code"),
        "find_friends_by_name" => run!(social::find_friends_by_name, "name"),
        "accept_friend" => with!(Social; social::accept_friend, "code"),
        "decline_friend" => with!(Social; social::decline_friend, "code"),
        "remove_friend" => with!(Social; social::remove_friend, "code"),
        "block_friend" => with!(Social; social::block_friend, "code"),
        "set_friend_nickname" => with!(Social; social::set_friend_nickname, "code", "nickname"),
        "set_friend_favorite" => with!(Social; social::set_friend_favorite, "code", "favorite"),
        "set_friend_muted" => with!(Social; social::set_friend_muted, "code", "muted"),
        "set_availability" => with!(Social; social::set_availability, "availability"),
        "set_status_text" => with!(Social; social::set_status_text, "text"),
        "create_party" => with!(Social; social::create_party, "name"),
        "invite_to_party" => with!(Social; social::invite_to_party, "code", "partyId"),
        "join_party" => with!(Social; social::join_party, "partyId"),
        "decline_party" => with!(Social; social::decline_party, "partyId"),
        "leave_party" => run!(social::leave_party, "partyId"),
        "edit_party" => with!(Social; social::edit_party, "partyId", "name", "picture", "open"),
        "put_out_of_party" => with!(Social; social::put_out_of_party, "partyId", "code"),
        "get_chat" => with!(Social; social::get_chat, "conversation"),
        "send_chat" => with!(Social; social::send_chat, "conversation", "text", "replyTo"),
        "retry_chat" => with!(Social; social::retry_chat, "conversation", "id"),
        "delete_chat_message" => with!(Social; social::delete_chat_message, "conversation", "id"),
        "get_server_chats" => run!(server_chat::get_server_chats),
        "set_server_chat_muted" => run!(server_chat::set_server_chat_muted, "conversation", "muted"),
        "set_server_chat_shared" => run!(server_chat::set_server_chat_shared, "serverId", "shared"),
        "set_server_chat_silenced" => run!(server_chat::set_server_chat_silenced, "serverId", "name", "silenced"),
        "companion_friends" => give(social::for_phone(app, value::<Option<i64>>(&params, "since")?.unwrap_or(0))),
        "companion_read" => {
            social::read_conversation(app, &value::<String>(&params, "conversation")?);
            Ok(Value::Null)
        }
        "companion_said" => give(social::said_on_phone(app, value(&params, "conversation")?, value(&params, "message")?)),
        // What happened lately.
        "get_notifications" => give(notifications::get_notifications(app.state()).await),
        "companion_seen" => {
            notifications::seen_on_phone(app, value(&params, "until")?);
            Ok(Value::Null)
        }
        "mark_all_notifications_read" => give(notifications::mark_all_notifications_read(app.clone(), app.state()).await),
        other => {
            crate::logs::warn(wisp_core::applog::Category::Hosting, "companion", &format!("A linked phone asked for {:?}, which phones can't do", other.chars().take(60).collect::<String>()));
            Err("Wisp on your computer can't do that yet. Update it and try again.".into())
        }
    }
}

/// Of the home page, only what a phone picks from: worlds to put on a server and instances to
/// make one for.
fn worlds_and_setups(home: Value) -> Value {
    json!({ "worlds": home.get("worlds"), "instances": home.get("instances") })
}

/// A mod or plugin file picked on the phone.
async fn add_file(app: &AppHandle, params: &Value) -> Result<Value, String> {
    use base64::Engine as _;
    let (id, name, data): (String, String, String) = (value(params, "id")?, value(params, "name")?, value(params, "data")?);
    let plain = name.ends_with(".jar") && name.len() <= 200 && !name.starts_with('.') && !name.contains(['/', '\\', ':']) && !name.contains("..");
    if !plain {
        return Err("Pick a mod or plugin file (.jar).".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| "That file didn't arrive whole. Try again.")?;
    let dir = std::env::temp_dir().join(format!("wisp-from-phone-{}", wisp_core::journal::new_id(crate::now_ms())));
    let path = dir.join(&name);
    std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, bytes)).map_err(|error| format!("Couldn't save it: {error}"))?;
    let added = hosting::add_server_files(id, Some(vec![path.to_string_lossy().into_owned()]), app.clone()).await;
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_dir(&dir);
    give(added)
}

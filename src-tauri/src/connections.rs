//! The connection log (see wisp_core::netlog), apart from each server's console: on the host,
//! what happened at the ways in (Wisp's door, the router, playit, the link to friends' Wisps) and
//! who asked to join; on a joining player's computer, each join step by step. When a join fails,
//! Wisp works out what most likely went wrong and on whose side, shows it to the player, and the
//! player can send it to whoever runs the server, whose server page then shows it.

use std::sync::{Arc, Mutex as SyncMutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use wisp_core::netlog::{Cause, Entry, JoinReport, Level, Log, Side};
use wisp_core::notifications::{Category, Notification, Target};
use wisp_core::social::Message;

use crate::{Paths, now_ms};

/// Sent with each new entry, for pages showing the log.
pub const CONNECTIONS_EVENT: &str = "connections";

fn log_of(app: &AppHandle) -> Option<Log> {
    Some(Log::new(app.try_state::<Paths>()?.data.join("logs").join("connections.log")))
}

/// Writes down something that happened (on a join's trail too, when it's part of one), and tells
/// the pages showing the log.
pub fn note(app: &AppHandle, server: Option<&str>, level: Level, area: &str, text: &str) {
    let entry = Entry::new(now_ms(), level, area, text).server(server);
    let entry = match TRAIL.try_with(|trail| {
        let entry = entry.clone().join(Some(&trail.joined));
        lock(&trail.steps).push(entry.clone());
        entry
    }) {
        Ok(entry) => entry,
        Err(_) => entry,
    };
    if let Some(log) = log_of(app) {
        let _ = log.write(&entry);
    }
    crate::logs::from_netlog(entry.server.as_deref(), entry.join.as_deref(), entry.level, &entry.area, &entry.text);
    let _ = app.emit(CONNECTIONS_EVENT, &entry);
}

fn lock<T>(mutex: &SyncMutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

// ── A join's trail ──

tokio::task_local! {
    static TRAIL: Arc<Trail>;
}

/// Where a report about a join can go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyTo {
    /// Only copied: an address, whose host Wisp can't write to.
    Nobody,
    /// The friend (by friend code) whose server it was.
    Friend(String),
    /// The server with this join code (its Wisp listens on the code's key while it runs, and
    /// relays keep the report a week).
    Code(String),
}

/// One join, followed step by step.
pub struct Trail {
    how: &'static str,
    joined: String,
    reply: ReplyTo,
    steps: SyncMutex<Vec<Entry>>,
    why: SyncMutex<Option<Why>>,
    server_id: SyncMutex<Option<String>>,
}

/// Runs a join with its steps written down, and what went wrong noted (see `why`).
pub async fn follow<T>(how: &'static str, joined: &str, reply: ReplyTo, join: impl std::future::Future<Output = T>) -> (T, Arc<Trail>) {
    let trail = Arc::new(Trail { how, joined: joined.to_string(), reply, steps: SyncMutex::default(), why: SyncMutex::default(), server_id: SyncMutex::default() });
    let outcome = TRAIL.scope(trail.clone(), join).await;
    (outcome, trail)
}

/// What went wrong with the join being followed (the last one said counts).
pub fn why(why: Why) {
    let _ = TRAIL.try_with(|trail| *lock(&trail.why) = Some(why));
}

/// Which of the host's servers the join being followed is for, once known.
pub fn joining_server(id: &str) {
    let _ = TRAIL.try_with(|trail| *lock(&trail.server_id) = Some(id.to_string()).filter(|id| !id.is_empty()));
}

/// What most likely went wrong with a join. Each becomes a `Cause` in plain words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// This computer couldn't reach the relays (or anything).
    NoInternet,
    /// The ask went out but the host's Wisp never answered.
    NoAnswer { host: String },
    StillStarting { server: String },
    NotRunning { server: String },
    InviteOnly { server: String },
    NotWhitelisted { player: String },
    Banned { player: String },
    /// No way through to the host's computer; `has_address` when the server had a public address
    /// (a tunnel or an open port) that didn't work either.
    Unreachable { has_address: bool },
    /// The mods or other files didn't come.
    Files { error: String },
    /// Something on this computer: the instance, Java, the game.
    Setup { error: String },
    NoCode { code: String },
    /// One Wisp is too old for the other.
    OldWisp,
}

impl Why {
    /// Reads a host's "no" (its own words, from `let_in` and `admits`) as a cause.
    pub fn turned_away(error: &str, player: &str) -> Self {
        let server = || error.split(" is ").next().unwrap_or("The server").trim().to_string();
        if error.contains("whitelist") {
            Self::NotWhitelisted { player: player.to_string() }
        } else if error.contains("banned") {
            Self::Banned { player: player.to_string() }
        } else if error.contains("invite-only") {
            Self::InviteOnly { server: server() }
        } else if error.contains("still starting") || error.contains("long time to start") {
            Self::StillStarting { server: server() }
        } else if error.contains("isn't running") || error.contains("isn't there anymore") {
            Self::NotRunning { server: error.split(" isn't").next().unwrap_or("The server").trim().to_string() }
        } else if error.contains("Update Wisp") || error.contains("can't read") {
            Self::OldWisp
        } else {
            Self::Setup { error: error.to_string() }
        }
    }

    pub fn cause(&self) -> Cause {
        let cause = |side, title: String, detail: &str, player_fix: Option<&str>, host_fix: Option<&str>| Cause { side, title, detail: detail.to_string(), player_fix: player_fix.map(str::to_string), host_fix: host_fix.map(str::to_string) };
        match self {
            Self::NoInternet => cause(
                Side::Player,
                "This computer couldn't reach the internet".into(),
                "The relays Wisp sends asks through didn't answer, so the ask never left this computer.",
                Some("Check the internet connection, and any VPN, proxy or firewall that might block Wisp, then try again."),
                None,
            ),
            Self::NoAnswer { host } => cause(
                Side::Host,
                format!("{host}'s Wisp didn't answer"),
                "The ask reached the relays, but nothing came back in time. Their Wisp is most likely closed, has Friends turned off, or their computer is asleep or offline.",
                Some("Ask them to open Wisp and keep it open while you play, then try again."),
                Some("Keep Wisp open (it can wait in the tray) with Friends turned on while people join, and keep the computer awake."),
            ),
            Self::StillStarting { server } => cause(
                Side::Host,
                format!("{server} took too long to start"),
                "It was still starting after five minutes of asking.",
                Some("Try again in a few minutes."),
                Some("Look at the server's console: a modded server can take a while the first time, or it may be stuck on an error."),
            ),
            Self::NotRunning { server } => cause(Side::Host, format!("{server} isn't running"), "Its Wisp answered, but the server itself is stopped.", Some("Ask them to start it."), Some("Start the server on its page in Wisp.")),
            Self::InviteOnly { server } => cause(Side::Host, format!("{server} is invite-only"), "Only friends it was shared with can join.", Some("Ask them to invite you."), Some("Invite them from the server's page, or let all friends join.")),
            Self::NotWhitelisted { player } => cause(
                Side::Host,
                format!("{player} isn't on the whitelist"),
                "The server only lets in players on its whitelist.",
                Some("Ask whoever runs it to add you."),
                Some(&format!("Add {player} on the server's Players tab, or turn the whitelist off in Settings.")),
            ),
            Self::Banned { player } => cause(Side::Host, format!("{player} is banned"), "The server turns away banned players.", None, Some("If that's a mistake, take them off Banned on the server's Players tab.")),
            Self::Unreachable { has_address: true } => cause(
                Side::Network,
                "Couldn't reach the server's computer".into(),
                "Neither a direct connection nor the server's public address got through. The address's tunnel or the router's opening may be down, or something on the way blocks games.",
                Some("Try again in a minute. School, work and some public networks block games: a phone's hotspot is a quick test."),
                Some("Press Check on the server's address. Its Connections tab shows whether playit is connected and what reached the door."),
            ),
            Self::Unreachable { has_address: false } => cause(
                Side::Network,
                "Both routers are strict".into(),
                "Both routers block connections the other side starts, and the server has no public address to fall back on.",
                Some("Playing on the same network works, or try another network (a phone's hotspot)."),
                Some("Give the server a public address on its page (playit), or turn on Open port if the router allows UPnP."),
            ),
            Self::Files { error } => cause(
                Side::Network,
                "The server's files didn't come".into(),
                error,
                Some("Check the connection and free disk space, then try again."),
                Some("Keep Wisp open while friends join: some files come from your computer."),
            ),
            Self::Setup { error } => cause(Side::Player, "Setting up the game here didn't work".into(), error, Some("Try again; if it keeps happening, send this report with a bug report."), None),
            Self::NoCode { code } => cause(
                Side::Unknown,
                format!("No running server has {code}"),
                "Codes work while their server runs. The code may be mistyped, or the server is stopped.",
                Some("Check the code with whoever gave it to you."),
                Some("Start the server: its code works while it runs."),
            ),
            Self::OldWisp => cause(Side::Unknown, "One Wisp is older than the other".into(), "The two Wisps don't speak the same way any more.", Some("Update Wisp."), Some("Update Wisp.")),
        }
    }
}

// ── Reports ──

/// Reports for this player's failed joins, newest last, and where each can go.
#[derive(Default)]
pub struct Reports(SyncMutex<Vec<(JoinReport, ReplyTo)>>);

/// The most reports kept for sending.
const KEPT_REPORTS: usize = 20;

fn system() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    }
}

/// Makes the report for a join that failed with `error`, and keeps it for sending.
pub fn report_failure(app: &AppHandle, trail: &Trail, error: &str) -> JoinReport {
    let player = app.state::<Paths>().accounts().active().map(|account| account.name).unwrap_or_default();
    let cause = lock(&trail.why).as_ref().map_or_else(
        || Cause { side: Side::Unknown, title: "Joining didn't work".into(), detail: error.to_string(), player_fix: Some("Try again; if it keeps happening, send this report to whoever runs the server.".into()), host_fix: None },
        Why::cause,
    );
    let report = JoinReport {
        id: wisp_core::journal::new_id(now_ms()),
        at: now_ms(),
        player,
        joined: trail.joined.clone(),
        how: trail.how.to_string(),
        server_id: lock(&trail.server_id).clone(),
        wisp: format!("Wisp {} on {}", env!("CARGO_PKG_VERSION"), system()),
        error: error.to_string(),
        cause,
        steps: lock(&trail.steps).clone(),
    }
    .trimmed();
    note(app, None, Level::Problem, "join", &format!("Joining {} didn't work: {}", trail.joined, report.cause.title));
    let reports = app.state::<Reports>();
    let mut kept = lock(&reports.0);
    kept.push((report.clone(), trail.reply.clone()));
    let extra = kept.len().saturating_sub(KEPT_REPORTS);
    kept.drain(..extra);
    report
}

/// A report as the player sees it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportView {
    report: JoinReport,
    /// The report as text, for copying.
    text: String,
    /// Who it can be sent to ("Tejas", "whoever runs the server"), if anyone.
    send_to: Option<String>,
}

pub fn view(app: &AppHandle, report: &JoinReport) -> ReportView {
    let reply = lock(&app.state::<Reports>().0).iter().find(|(kept, _)| kept.id == report.id).map(|(_, reply)| reply.clone()).unwrap_or(ReplyTo::Nobody);
    let send_to = match reply {
        ReplyTo::Nobody => None,
        ReplyTo::Friend(code) => Some(crate::social::friend_name(app, &code)),
        ReplyTo::Code(_) => Some("whoever runs the server".to_string()),
    };
    ReportView { report: report.clone(), text: report.text(), send_to }
}

#[tauri::command]
pub async fn get_join_report(id: String, app: AppHandle) -> Result<ReportView, String> {
    let report = lock(&app.state::<Reports>().0).iter().find(|(report, _)| report.id == id).map(|(report, _)| report.clone()).ok_or("That report is gone: try joining again.")?;
    Ok(view(&app, &report))
}

/// Sends a report to whoever runs the server (the friend, or the server's code).
#[tauri::command]
pub async fn send_join_report(id: String, app: AppHandle) -> Result<String, String> {
    let (report, reply) = lock(&app.state::<Reports>().0).iter().find(|(report, _)| report.id == id).cloned().ok_or("That report is gone: try joining again.")?;
    let message = Message::JoinReport { server_id: report.server_id.clone(), report: report.clone() };
    match reply {
        ReplyTo::Nobody => Err("This server's host can't be written to from Wisp: copy the report and send it to them.".into()),
        ReplyTo::Friend(code) => {
            crate::social::send(&app, &code, &message).await?;
            let name = crate::social::friend_name(&app, &code);
            note(&app, None, Level::Info, "report", &format!("Sent {name} the report about joining {}.", report.joined));
            Ok(name)
        }
        ReplyTo::Code(code) => {
            let relays = wisp_core::social::settled_relays(&[]);
            let found = wisp_core::codes::find(&code, &relays).await.map_err(|error| format!("Couldn't reach the relays: {error}"))?.ok_or(format!("No server has {code} any more, so the report can't reach it. Copy it instead."))?;
            let asking = wisp_core::codes::Asking::open(&relays).await.map_err(|error| format!("Couldn't reach the relays: {error}"))?;
            let sent = asking.send(&found.key, &message).await;
            asking.close().await;
            sent.map_err(|error| format!("Couldn't send it: {error}"))?;
            note(&app, None, Level::Info, "report", &format!("Sent the report about joining {} to the server's Wisp.", report.joined));
            Ok(found.card.name)
        }
    }
}

// ── Reports that reach the host ──

/// A report from a player, as the host keeps it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceivedReport {
    /// Who sent it: a friend's name, or the player's own name for a code join.
    pub from: String,
    pub received_at: i64,
    pub report: JoinReport,
    pub text: String,
}

/// The most received reports kept.
const KEPT_RECEIVED: usize = 50;

fn received_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    Some(app.try_state::<Paths>()?.data.join("logs").join("join-reports.json"))
}

fn read_received(app: &AppHandle) -> Vec<ReceivedReport> {
    received_path(app).and_then(|path| std::fs::read(path).ok()).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// A report arrived from a player who couldn't join a server hosted here: kept, logged under the
/// server, and the host told.
pub fn received(app: &AppHandle, from: &str, server_id: Option<String>, report: JoinReport) {
    let report = wisp_core::social::clean_report(report);
    // Only reports about servers hosted here (a code's key is the server's own, so its reports are).
    let server_id = server_id.or_else(|| report.server_id.clone());
    let server = server_id.as_deref().and_then(|id| crate::hosting::server_name(app, id));
    let mut kept = read_received(app);
    if kept.iter().any(|known| known.report.id == report.id) {
        return;
    }
    let text = report.text();
    let title = format!("{} couldn't join {}", report.player, server.as_deref().unwrap_or("your server"));
    note(app, server_id.as_deref(), Level::Problem, "report", &format!("{title}: {} ({}). They sent their report.", report.cause.title, report.error));
    kept.push(ReceivedReport { from: from.to_string(), received_at: now_ms(), report: report.clone(), text });
    let extra = kept.len().saturating_sub(KEPT_RECEIVED);
    kept.drain(..extra);
    if let Some(path) = received_path(app)
        && let Ok(bytes) = serde_json::to_vec(&kept)
    {
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(path, bytes);
    }
    let mut notification = Notification::new(format!("join-report:{}", report.id), Category::Servers, title, now_ms()).body(report.cause.host_fix.clone().unwrap_or(report.cause.title.clone()));
    if let Some(id) = server_id {
        notification = notification.target(Target::HostedServer { server_id: id });
    }
    crate::notifications::push(app, notification, false);
}

// ── What pages ask for ──

/// The log for a hosted server's Connections tab (its entries and this computer's, such as
/// playit's), or for this player's joins; newest last.
#[tauri::command]
pub async fn get_connection_log(server_id: Option<String>, app: AppHandle) -> Result<Vec<Entry>, String> {
    let log = log_of(&app).ok_or("Wisp isn't ready yet.")?;
    let entries = tauri::async_runtime::spawn_blocking(move || match server_id {
        Some(id) => log.read(&|entry| entry.server.as_deref() == Some(id.as_str()) || (entry.server.is_none() && entry.join.is_none() && entry.area != "join" && entry.area != "report"), 400),
        None => log.read(&|entry| entry.join.is_some() || entry.area == "join", 400),
    })
    .await
    .map_err(|error| error.to_string())?;
    Ok(entries)
}

/// Reports players sent about a server hosted here, newest last.
#[tauri::command]
pub async fn get_received_reports(server_id: String, app: AppHandle) -> Result<Vec<ReceivedReport>, String> {
    Ok(read_received(&app).into_iter().filter(|received| received.report.server_id.as_deref() == Some(server_id.as_str())).collect())
}

/// The last steps of joins as text lines (for "Copy details").
pub fn recent_join_lines(app: &AppHandle) -> Vec<String> {
    let Some(log) = log_of(app) else {
        return Vec::new();
    };
    log.read(&|entry| entry.join.is_some(), 60).into_iter().map(|entry| format!("{} [{}] {}: {}", entry.at, entry.area, entry.join.unwrap_or_default(), entry.text)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hosts_no_reads_as_the_right_cause() {
        assert_eq!(Why::turned_away("This server only takes players on its whitelist. Ask whoever runs it to add Alex.", "Alex"), Why::NotWhitelisted { player: "Alex".into() });
        assert_eq!(Why::turned_away("Alex is banned from this server.", "Alex"), Why::Banned { player: "Alex".into() });
        assert_eq!(Why::turned_away("Castle is invite-only.", "Alex"), Why::InviteOnly { server: "Castle".into() });
        assert_eq!(Why::turned_away("Castle is still starting. Try again in a minute.", "Alex"), Why::StillStarting { server: "Castle".into() });
        assert_eq!(Why::turned_away("Castle isn't running right now.", "Alex"), Why::NotRunning { server: "Castle".into() });
        assert_eq!(Why::turned_away("Update Wisp to join this server.", "Alex"), Why::OldWisp);
        assert!(matches!(Why::turned_away("Something new.", "Alex"), Why::Setup { .. }));
    }

    #[test]
    fn every_cause_says_whose_side_and_what_to_do() {
        let all = [
            Why::NoInternet,
            Why::NoAnswer { host: "Tejas".into() },
            Why::StillStarting { server: "Castle".into() },
            Why::NotRunning { server: "Castle".into() },
            Why::InviteOnly { server: "Castle".into() },
            Why::NotWhitelisted { player: "Alex".into() },
            Why::Banned { player: "Alex".into() },
            Why::Unreachable { has_address: true },
            Why::Unreachable { has_address: false },
            Why::Files { error: "x".into() },
            Why::Setup { error: "x".into() },
            Why::NoCode { code: "WISP-1".into() },
            Why::OldWisp,
        ];
        for why in all {
            let cause = why.cause();
            assert!(!cause.title.is_empty() && !cause.detail.is_empty());
            assert!(cause.player_fix.is_some() || cause.host_fix.is_some(), "{why:?} says what to try");
            if cause.side == Side::Host {
                assert!(cause.host_fix.is_some(), "{why:?} tells the host what to do");
            }
        }
    }

    #[tokio::test]
    async fn steps_and_causes_land_on_the_join_being_followed() {
        let ((), trail) = follow("friend", "Tejas's server", ReplyTo::Friend("x".into()), async {
            why(Why::NoInternet);
            joining_server("castle");
            why(Why::NoAnswer { host: "Tejas".into() });
        })
        .await;
        assert_eq!(*lock(&trail.why), Some(Why::NoAnswer { host: "Tejas".into() }), "the last cause said counts");
        assert_eq!(lock(&trail.server_id).as_deref(), Some("castle"));
        // Outside a join nothing is noted on any trail.
        why(Why::NoInternet);
        assert_eq!(*lock(&trail.why), Some(Why::NoAnswer { host: "Tejas".into() }));
    }
}

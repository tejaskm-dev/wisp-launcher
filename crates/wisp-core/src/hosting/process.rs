//! A running server: its console (kept, and passed on as it comes), the commands typed into it,
//! who's on, and stopping it carefully so it saves its world first.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot, watch};

use super::install::StartPlan;

/// How much of the console is kept.
const CONSOLE_LINES: usize = 1500;
/// How long a server gets to save and stop before it's ended.
const STOP_GRACE: Duration = Duration::from_secs(90);
/// How long a server that has closed its worlds may go without a word before it's told to end.
/// Some mods leave a connection open that keeps it running with nothing left to do (Floodgate on
/// Fabric does). Without a way to ask nicely (Windows), it gets longer.
const LINGERS: Duration = if cfg!(unix) { Duration::from_secs(8) } else { Duration::from_secs(20) };
/// Console lines are passed on in batches this far apart, not one event per line.
const BATCH_EVERY: Duration = Duration::from_millis(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    /// Java has started; the world is loading.
    Starting,
    /// Players can join.
    Running,
    Stopping,
    Stopped,
    Crashed,
}

impl RunState {
    pub fn is_over(self) -> bool {
        matches!(self, Self::Stopped | Self::Crashed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleLine {
    /// Unix milliseconds.
    pub at: i64,
    pub text: String,
    /// "info", "warn" or "error" as the server logged it, "input" for a command typed in, or
    /// "wisp" for what Wisp itself did.
    pub level: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum ServerEvent {
    Lines { lines: Vec<ConsoleLine> },
    State { state: RunState },
    Players { players: Vec<String> },
}

/// How a server ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exit {
    pub code: Option<i32>,
    pub crashed: bool,
    /// What went wrong, when the server said: "eula" (not agreed to) or "port" (taken).
    pub reason: Option<&'static str>,
}

/// What the server said that Wisp acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Ready,
    Joined(String),
    Left(String),
    NeedsEula,
    PortTaken,
    Stopping,
}

/// Reads one console line. Vanilla, Fabric, Forge and NeoForge all print these the same way
/// (Forge adds a logger name in brackets before the colon).
pub fn read_line(line: &str) -> Option<Said> {
    // Up to the first "]: " is the server's own. Anything later may be a player's: "x]: Stopping
    // server" typed in chat says nothing about the server.
    let message = line.split_once("]: ").map_or(line, |(_, message)| message).trim_end();
    // Minecraft 26.4 marks what it tells everyone. Chat never starts with it: there, the player's
    // name comes first.
    let message = message.strip_prefix("System chat: ").unwrap_or(message);
    if message.starts_with("Done (") && message.contains("For help, type") {
        return Some(Said::Ready);
    }
    if message.starts_with("You need to agree to the EULA") {
        return Some(Said::NeedsEula);
    }
    if message.trim_start_matches(['*', ' ']).starts_with("FAILED TO BIND TO PORT") {
        return Some(Said::PortTaken);
    }
    if message == "Stopping server" || message == "Stopping the server" {
        return Some(Said::Stopping);
    }
    let name_before = |suffix: &str| {
        let name = message.strip_suffix(suffix)?;
        // Players on phones have a dot before their name (Floodgate's doing).
        let plain = name.strip_prefix('.').unwrap_or(name);
        (!plain.is_empty() && name.len() <= 17 && plain.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then(|| name.to_string())
    };
    if let Some(name) = name_before(" joined the game") {
        return Some(Said::Joined(name));
    }
    name_before(" left the game").map(Said::Left)
}

fn level_of(line: &str) -> &'static str {
    let end = line.find("]: ").map_or(line.len(), |index| index + 1).min(160);
    let head = line.get(..end).unwrap_or(line);
    // Vanilla, Fabric and Forge write "[Server thread/WARN]"; Paper and its forks "[12:00:01 WARN]".
    if head.contains("/ERROR]") || head.contains("/FATAL]") || head.contains("[ERROR]") || head.contains(" ERROR]") || head.contains(" FATAL]") {
        "error"
    } else if head.contains("/WARN]") || head.contains("[WARN]") || head.contains(" WARN]") {
        "warn"
    } else {
        "info"
    }
}

/// Whether the server still has one of its worlds open (Bukkit's keep each dimension in its own).
fn world_open(dir: &Path) -> bool {
    std::fs::read_dir(dir).into_iter().flatten().flatten().any(|entry| crate::worlds::is_open(&entry.path()))
}

type Events = Arc<dyn Fn(ServerEvent) + Send + Sync>;
/// Told each line the server prints; true when it was the answer to something of its own.
pub type Ear = Arc<dyn Fn(&str) -> bool + Send + Sync>;

pub struct ServerProcess {
    stdin: tokio::sync::Mutex<Option<tokio::process::ChildStdin>>,
    console: Mutex<VecDeque<ConsoleLine>>,
    players: Mutex<Vec<String>>,
    state: watch::Sender<RunState>,
    stop_asked: AtomicBool,
    started_at: i64,
    ready_at: Mutex<Option<i64>>,
    exit: Mutex<Option<Exit>>,
    reason: Mutex<Option<&'static str>>,
    kill: Mutex<Option<oneshot::Sender<()>>>,
    pid: Option<u32>,
    dir: PathBuf,
    last_said: Mutex<Instant>,
    lines: mpsc::UnboundedSender<ConsoleLine>,
    events: Events,
    now: fn() -> i64,
    /// Hears each line first, and keeps what it asked for itself out of the console.
    ear: Mutex<Option<Ear>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Starts the server. `events` hears about console lines, the state and who's on as they change.
pub fn start(plan: &StartPlan, now: fn() -> i64, events: Events) -> std::io::Result<Arc<ServerProcess>> {
    let mut command = match &plan.fence {
        Some((fence, home)) => fence.command(&plan.java, home),
        None => tokio::process::Command::new(&plan.java),
    };
    command
        .args(&plan.args)
        .current_dir(&plan.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // If Wisp goes, the server goes with it rather than holding its port and world.
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = command.spawn()?;
    let (lines_tx, mut lines_rx) = mpsc::unbounded_channel::<ConsoleLine>();
    let (kill_tx, kill_rx) = oneshot::channel();
    let (state, _) = watch::channel(RunState::Starting);
    let process = Arc::new(ServerProcess {
        stdin: tokio::sync::Mutex::new(child.stdin.take()),
        console: Mutex::new(VecDeque::with_capacity(CONSOLE_LINES)),
        players: Mutex::new(Vec::new()),
        state,
        stop_asked: AtomicBool::new(false),
        started_at: now(),
        ready_at: Mutex::new(None),
        exit: Mutex::new(None),
        reason: Mutex::new(None),
        kill: Mutex::new(Some(kill_tx)),
        pid: child.id(),
        dir: plan.dir.clone(),
        last_said: Mutex::new(Instant::now()),
        lines: lines_tx,
        events: events.clone(),
        now,
        ear: Mutex::new(None),
    });
    (events)(ServerEvent::State { state: RunState::Starting });

    let mut readers = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        readers.push(tokio::spawn(read_output(stdout, process.clone())));
    }
    if let Some(stderr) = child.stderr.take() {
        readers.push(tokio::spawn(read_output(stderr, process.clone())));
    }
    tokio::spawn(process.clone().see_it_out(LINGERS));
    // Console lines go out in small batches.
    {
        let events = events.clone();
        tokio::spawn(async move {
            let mut batch = Vec::new();
            loop {
                let Some(line) = lines_rx.recv().await else {
                    break;
                };
                batch.push(line);
                tokio::time::sleep(BATCH_EVERY).await;
                while let Ok(line) = lines_rx.try_recv() {
                    batch.push(line);
                }
                (events)(ServerEvent::Lines { lines: std::mem::take(&mut batch) });
            }
        });
    }
    {
        let process = process.clone();
        tokio::spawn(async move {
            let status = tokio::select! {
                status = child.wait() => status,
                _ = kill_rx => {
                    let _ = child.start_kill();
                    child.wait().await
                }
            };
            for reader in readers {
                let _ = tokio::time::timeout(Duration::from_secs(2), reader).await;
            }
            let code = status.ok().and_then(|status| status.code());
            let asked = process.stop_asked.load(Ordering::SeqCst);
            let reason = *lock(&process.reason);
            // One that gives up while it loads may still leave politely (Fabric does).
            let crashed = !asked && (code != Some(0) || reason.is_some() || process.ready_at().is_none());
            *lock(&process.exit) = Some(Exit { code, crashed, reason });
            lock(&process.players).clear();
            *process.stdin.lock().await = None;
            process.set_state(if crashed { RunState::Crashed } else { RunState::Stopped });
            (process.events)(ServerEvent::Players { players: Vec::new() });
        });
    }
    Ok(process)
}

/// Reads the server's output to the end (past bytes that aren't UTF-8 too: an unread pipe would
/// stall the server once full).
async fn read_output(stream: impl AsyncRead + Unpin, process: Arc<ServerProcess>) {
    let mut reader = BufReader::new(stream);
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        match reader.read_until(b'\n', &mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let text = plain(&String::from_utf8_lossy(&buffer)).trim_end().to_string();
        if text.is_empty() {
            continue;
        }
        *lock(&process.last_said) = Instant::now();
        let ear = lock(&process.ear).clone();
        if ear.is_some_and(|ear| ear(&text)) {
            continue;
        }
        process.heard(&text);
        process.log(ConsoleLine { at: (process.now)(), level: level_of(&text), text });
    }
}

/// The text without terminal colour codes (NeoForge colours its console, which shows as `[m[32m`
/// anywhere but a terminal).
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        // CSI: ESC [ … final byte in @–~.
        if chars.next_if_eq(&'[').is_some() {
            for next in chars.by_ref() {
                if ('@'..='~').contains(&next) {
                    break;
                }
            }
        }
    }
    out
}

impl ServerProcess {
    fn set_state(&self, state: RunState) {
        if *self.state.borrow() != state {
            self.state.send_replace(state);
            (self.events)(ServerEvent::State { state });
        }
    }

    fn log(&self, line: ConsoleLine) {
        {
            let mut console = lock(&self.console);
            if console.len() == CONSOLE_LINES {
                console.pop_front();
            }
            console.push_back(line.clone());
        }
        let _ = self.lines.send(line);
    }

    fn heard(&self, line: &str) {
        let Some(said) = read_line(line) else {
            return;
        };
        match said {
            Said::Ready => {
                *lock(&self.ready_at) = Some((self.now)());
                if self.state() == RunState::Starting {
                    self.set_state(RunState::Running);
                }
            }
            Said::Joined(name) => {
                let players = {
                    let mut players = lock(&self.players);
                    if !players.contains(&name) {
                        players.push(name);
                    }
                    players.clone()
                };
                (self.events)(ServerEvent::Players { players });
            }
            Said::Left(name) => {
                let players = {
                    let mut players = lock(&self.players);
                    players.retain(|player| *player != name);
                    players.clone()
                };
                (self.events)(ServerEvent::Players { players });
            }
            Said::NeedsEula => *lock(&self.reason) = Some("eula"),
            Said::PortTaken => *lock(&self.reason) = Some("port"),
            Said::Stopping => {
                if !self.state().is_over() {
                    self.set_state(RunState::Stopping);
                }
            }
        }
    }

    pub fn state(&self) -> RunState {
        *self.state.borrow()
    }

    /// The state as it changes (to wait for the server to come up, say).
    pub fn watch_state(&self) -> watch::Receiver<RunState> {
        self.state.subscribe()
    }

    pub fn players(&self) -> Vec<String> {
        lock(&self.players).clone()
    }

    /// Writes a line of Wisp's own into the console (what it did about the server).
    pub fn note(&self, text: &str) {
        self.log(ConsoleLine { at: (self.now)(), text: format!("[Wisp] {text}"), level: "wisp" });
    }

    pub fn console(&self) -> Vec<ConsoleLine> {
        lock(&self.console).iter().cloned().collect()
    }

    pub fn started_at(&self) -> i64 {
        self.started_at
    }

    /// When players could first join.
    pub fn ready_at(&self) -> Option<i64> {
        *lock(&self.ready_at)
    }

    /// How it ended, once it has.
    pub fn exit(&self) -> Option<Exit> {
        lock(&self.exit).clone()
    }

    /// Types a command into the server's console (without the slash).
    pub async fn send(&self, command: &str) -> std::io::Result<()> {
        let command = command.trim().trim_start_matches('/');
        if command.is_empty() {
            return Ok(());
        }
        self.type_in(command).await?;
        self.log(ConsoleLine { at: (self.now)(), text: format!("> {command}"), level: "input" });
        Ok(())
    }

    /// Lets somebody hear the server's lines before the console does (none: nobody anymore).
    pub fn listen(&self, ear: Option<Ear>) {
        *lock(&self.ear) = ear;
    }

    /// Asks the server something of Wisp's own that the console shows nothing of: whoever
    /// listens takes the answer.
    pub async fn ask(&self, commands: &[&str]) -> std::io::Result<()> {
        self.type_in(&commands.join("\n")).await
    }

    /// Types a command of Wisp's own, which the console shows as `note` rather than as typed.
    pub async fn send_as(&self, command: &str, note: &str) -> std::io::Result<()> {
        // One line is one command: nothing may smuggle in a second.
        if command.contains(['\n', '\r']) {
            return Err(std::io::Error::other("a command is one line"));
        }
        self.type_in(command).await?;
        self.note(note);
        Ok(())
    }

    async fn type_in(&self, command: &str) -> std::io::Result<()> {
        let mut stdin = self.stdin.lock().await;
        let Some(stdin) = stdin.as_mut() else {
            return Err(std::io::Error::other("the server isn't running"));
        };
        stdin.write_all(format!("{command}\n").as_bytes()).await?;
        stdin.flush().await
    }

    /// Asks the server to save and stop, and waits; ends it if it hasn't after a while.
    pub async fn stop(&self) -> Exit {
        if !self.state().is_over() {
            self.stop_asked.store(true, Ordering::SeqCst);
            self.set_state(RunState::Stopping);
            if self.send("stop").await.is_err() {
                self.kill();
            }
            if tokio::time::timeout(STOP_GRACE, self.wait()).await.is_err() {
                self.kill();
            }
        }
        self.wait().await
    }

    /// Once it's stopping, whoever asked for that: ends what's left of a server that has saved and
    /// closed its worlds but doesn't go.
    async fn see_it_out(self: Arc<Self>, lingers: Duration) {
        let mut state = self.state.subscribe();
        let _ = state.wait_for(|state| *state == RunState::Stopping || state.is_over()).await;
        let mut closed_since: Option<Instant> = None;
        loop {
            if self.state().is_over() {
                return;
            }
            if world_open(&self.dir) {
                closed_since = None;
            } else {
                let quiet = closed_since.get_or_insert_with(Instant::now).elapsed().min(lock(&self.last_said).elapsed());
                if quiet >= lingers {
                    break;
                }
            }
            tokio::time::sleep(lingers.min(Duration::from_secs(1))).await;
        }
        self.stop_asked.store(true, Ordering::SeqCst);
        self.note("It saved and closed its world but didn't end by itself, so Wisp ended it.");
        // Minecraft answers this by finishing what its own thread still does, then going.
        #[cfg(unix)]
        if let Some(pid) = self.pid.and_then(|pid| libc::pid_t::try_from(pid).ok()) {
            unsafe { libc::kill(pid, libc::SIGTERM) };
            if tokio::time::timeout(STOP_GRACE, self.wait()).await.is_ok() {
                return;
            }
        }
        self.kill();
    }

    /// Ends the server at once, without saving.
    pub fn kill(&self) {
        self.stop_asked.store(true, Ordering::SeqCst);
        if let Some(kill) = lock(&self.kill).take() {
            let _ = kill.send(());
        }
    }

    /// Waits for the server to end.
    pub async fn wait(&self) -> Exit {
        let mut state = self.state.subscribe();
        let _ = state.wait_for(|state| state.is_over()).await;
        self.exit().unwrap_or(Exit { code: None, crashed: false, reason: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_papers_levels_too() {
        assert_eq!(level_of("[16:15:19 WARN]: Failed to load eula.txt"), "warn");
        assert_eq!(level_of("[16:15:19 ERROR]: Could not load plugin"), "error");
        assert_eq!(level_of("[16:15:19 INFO]: Done (3.1s)! For help, type \"help\""), "info");
        assert_eq!(read_line("[16:15:19 INFO]: Done (3.1s)! For help, type \"help\""), Some(Said::Ready));
    }

    #[test]
    fn takes_colour_codes_out_of_console_lines() {
        assert_eq!(plain("\u{1b}[m\u{1b}[32m[15:52:31.192] [main/INFO] [LaunchServiceHandler/MODLAUNCHER]: Launching\u{1b}[0m"), "[15:52:31.192] [main/INFO] [LaunchServiceHandler/MODLAUNCHER]: Launching");
        assert_eq!(plain("no codes [here]"), "no codes [here]");
    }

    #[test]
    fn reads_what_servers_say() {
        assert_eq!(read_line(r#"[12:00:01] [Server thread/INFO]: Done (3.912s)! For help, type "help""#), Some(Said::Ready));
        assert_eq!(read_line(r#"[12:00:01] [Server thread/INFO] [minecraft/DedicatedServer]: Done (21.40s)! For help, type "help""#), Some(Said::Ready));
        assert_eq!(read_line("[12:01:00] [Server thread/INFO]: Alex_2 joined the game"), Some(Said::Joined("Alex_2".into())));
        assert_eq!(read_line("[12:01:00] [Server thread/INFO] [minecraft/MinecraftServer]: Steve left the game"), Some(Said::Left("Steve".into())));
        assert_eq!(read_line("[12:01:00] [Server thread/INFO]: .Alex_on_phone joined the game"), Some(Said::Joined(".Alex_on_phone".into())));
        // Chat that only looks like it.
        assert_eq!(read_line("[12:01:00] [Server thread/INFO]: <Steve> Alex joined the game"), None);
        // As 26.4.1 writes them.
        assert_eq!(read_line("[14:46:50] [Server thread/INFO]: System chat: Tester joined the game"), Some(Said::Joined("Tester".into())));
        assert_eq!(read_line("[14:46:56] [Server thread/INFO]: System chat: Tester left the game"), Some(Said::Left("Tester".into())));
        assert_eq!(read_line("[14:46:56] [Server thread/INFO]: System chat: Stopping the server"), Some(Said::Stopping));
        assert_eq!(read_line("[14:46:53] [Server thread/INFO]: [Not Secure] <Tester> System chat: Alex joined the game"), None);
        // Chat written to look like the server's own lines.
        for typed in ["x]: Stopping server", "x]: Alex joined the game", "]: Steve left the game", "x]: Done (1s)! For help, type \"help\"", "FAILED TO BIND TO PORT", "You need to agree to the EULA"] {
            assert_eq!(read_line(&format!("[12:01:00] [Server thread/INFO]: <Steve> {typed}")), None, "{typed}");
            assert_eq!(read_line(&format!("[12:01:00] [Server thread/INFO]: [Not Secure] <Steve> {typed}")), None, "{typed}");
            assert_eq!(read_line(&format!("[12:01:00 INFO]: * Steve {typed}")), None, "{typed}");
        }
        assert_eq!(read_line("[12:00:00] [ServerMain/WARN]: Failed to load eula.txt"), None);
        assert_eq!(read_line("[12:00:00] [ServerMain/INFO]: You need to agree to the EULA in order to run the server. Go to eula.txt for more info."), Some(Said::NeedsEula));
        assert_eq!(read_line("[12:00:00] [Server thread/WARN]: **** FAILED TO BIND TO PORT!"), Some(Said::PortTaken));
        assert_eq!(read_line("[12:09:00] [Server thread/INFO]: Stopping server"), Some(Said::Stopping));
        assert_eq!(level_of("[12:00:00] [Server thread/WARN]: Can't keep up!"), "warn");
        assert_eq!(level_of("[12:00:00] [Server thread/ERROR]: Encountered an unexpected exception"), "error");
        assert_eq!(level_of("[12:00:00] [Server thread/INFO]: ERROR is just a word here"), "info");
    }

    /// Runs a stand-in server (a shell script) and talks to it.
    #[cfg(unix)]
    #[tokio::test]
    async fn runs_talks_to_and_stops_a_server() {
        let dir = std::env::temp_dir().join(format!("wisp-server-process-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = r#"echo '[12:00:00] [Server thread/INFO]: Starting minecraft server'
echo '[12:00:01] [Server thread/INFO]: Done (1.0s)! For help, type "help"'
while read line; do
  case "$line" in
    join) echo '[12:00:02] [Server thread/INFO]: Alex joined the game' ;;
    leave) echo '[12:00:03] [Server thread/INFO]: Alex left the game' ;;
    stop) echo '[12:00:04] [Server thread/INFO]: Stopping server'; exit 0 ;;
  esac
done"#;
        let plan = StartPlan { java: "/bin/sh".into(), args: vec!["-c".into(), script.into()], dir: dir.clone(), fence: None };
        let heard = Arc::new(Mutex::new(Vec::new()));
        let events: Events = {
            let heard = heard.clone();
            Arc::new(move |event| lock(&heard).push(event))
        };
        let server = start(&plan, || 7, events).unwrap();
        let mut state = server.state.subscribe();
        state.wait_for(|state| *state == RunState::Running).await.unwrap();
        server.send("/join").await.unwrap();
        for _ in 0..50 {
            if server.players() == ["Alex"] {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(server.players(), ["Alex"]);
        server.send("leave").await.unwrap();
        let exit = server.stop().await;
        assert_eq!(exit, Exit { code: Some(0), crashed: false, reason: None });
        assert_eq!(server.state(), RunState::Stopped);
        assert!(server.players().is_empty());
        let console = server.console();
        assert!(console.iter().any(|line| line.text == "> join" && line.level == "input"));
        assert!(console.iter().any(|line| line.text.ends_with("Stopping server")));
        tokio::time::sleep(BATCH_EVERY * 3).await;
        let heard = lock(&heard);
        assert!(heard.iter().any(|event| matches!(event, ServerEvent::State { state: RunState::Running })));
        assert!(heard.iter().any(|event| matches!(event, ServerEvent::Lines { lines } if !lines.is_empty())));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// One that saved, let go of its world and then hangs is ended; one still saving isn't.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_server_with_nothing_left_to_do_is_ended() {
        let dir = std::env::temp_dir().join(format!("wisp-server-lingers-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("world")).unwrap();
        std::fs::write(dir.join("world/session.lock"), "x").unwrap();
        let script = r#"
import fcntl, sys, time
world = open('world/session.lock', 'r+')
fcntl.lockf(world, fcntl.LOCK_EX)
print('[12:00:04] [Server thread/INFO]: Stopping server', flush=True)
time.sleep(1.5)
open('saved', 'w').write('all of it')
world.close()
time.sleep(60)"#;
        let plan = StartPlan { java: "/usr/bin/python3".into(), args: vec!["-c".into(), script.into()], dir: dir.clone(), fence: None };
        let quiet: Events = Arc::new(|_| {});
        let server = start(&plan, || 0, quiet).unwrap();
        tokio::spawn(server.clone().see_it_out(Duration::from_millis(300)));
        let exit = tokio::time::timeout(Duration::from_secs(20), server.wait()).await.expect("ended");
        assert!(!exit.crashed, "{exit:?}");
        assert_eq!(std::fs::read_to_string(dir.join("saved")).unwrap(), "all of it");
        assert!(server.console().iter().any(|line| line.level == "wisp"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_server_that_dies_crashed_and_one_without_the_eula_says_so() {
        let dir = std::env::temp_dir().join(format!("wisp-server-crash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let run = |script: &str| StartPlan { java: "/bin/sh".into(), args: vec!["-c".into(), script.into()], dir: dir.clone(), fence: None };
        let quiet: Events = Arc::new(|_| {});
        let crashed = start(&run("echo boom; exit 1"), || 0, quiet.clone()).unwrap().wait().await;
        assert_eq!(crashed, Exit { code: Some(1), crashed: true, reason: None });
        let gave_up = start(&run("echo \"can't proceed with server load\"; exit 0"), || 0, quiet.clone()).unwrap().wait().await;
        assert_eq!(gave_up, Exit { code: Some(0), crashed: true, reason: None });
        let eula = start(&run("echo '[12:00:00] [ServerMain/INFO]: You need to agree to the EULA in order to run the server.'; exit 0"), || 0, quiet).unwrap().wait().await;
        assert_eq!(eula.reason, Some("eula"));
        assert!(eula.crashed);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

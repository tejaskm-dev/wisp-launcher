//! Reads Minecraft client stdout/stderr lines (Vanilla, Fabric, Quilt, Forge, NeoForge) and turns
//! them into structured `LogEntry` items.
//!
//! Important milestones (mods loading, opening/closing a singleplayer world, connecting to a
//! server, resource reloads, window up, warnings, errors, crashes) surface at `Default` / `Quiet`.
//! Everything else stays preserved as raw lines at `Extreme` so nothing is ever lost.

use serde_json::json;

use super::{Category, LogEntry, LogLevel, Verbosity};

/// Per-run context tracked while streaming a game's output so later lines (like `Stopping server`
/// or the indented Fabric mod list) keep the right world name and mod details.
#[derive(Debug, Default)]
pub struct Tracker {
    instance_id: Option<String>,
    instance_name: Option<String>,
    current_world: Option<String>,
    current_server: Option<String>,
    window_logged: bool,
    pending_mods: Option<PendingMods>,
    in_crash_report: bool,
    /// The last line was chat, so a line that starts without a time goes on with it.
    in_chat: bool,
}

#[derive(Debug)]
struct PendingMods {
    loader: &'static str,
    count: usize,
    items: Vec<String>,
}

impl Tracker {
    pub fn new(instance_id: impl Into<String>, instance_name: impl Into<String>, quick_play_world: Option<&str>) -> Self {
        Self {
            instance_id: Some(instance_id.into()),
            instance_name: Some(instance_name.into()),
            current_world: quick_play_world.map(str::to_string),
            ..Self::default()
        }
    }

    /// Processes one stdout/stderr line and returns zero, one, or two entries (when a buffered
    /// mod list closes just before the next event).
    pub fn feed(&mut self, at: i64, stream: &str, raw_line: &str) -> Vec<LogEntry> {
        let mut out = Vec::new();
        let clean = strip_codes(raw_line).trim_end().to_string();
        if clean.trim().is_empty() {
            return out;
        }

        // Chat is between the players: that something was said is noted, never what.
        let chat = without_chat(&clean);
        if chat.is_some() || (self.in_chat && parse_line(&clean).is_none()) {
            self.in_chat = true;
            return chat.map(|line| self.raw_entry(at, stream, LogLevel::Trace, Verbosity::Extreme, &line, None)).into_iter().collect();
        }
        self.in_chat = false;

        // Collect Fabric/Quilt indented mod list lines immediately after `Loading N mods:`.
        if let Some(pending) = self.pending_mods.as_mut() {
            if let Some(mod_line) = clean.strip_prefix("\t- ").or_else(|| clean.trim_start().strip_prefix("- "))
                && (clean.starts_with('\t') || clean.starts_with("  "))
            {
                if pending.items.len() < 300 {
                    pending.items.push(mod_line.trim().to_string());
                }
                // Still keep the raw line at Extreme so nothing disappears.
                out.push(self.raw_entry(at, stream, LogLevel::Trace, Verbosity::Extreme, &clean, None));
                return out;
            }
            let finished = self.pending_mods.take().unwrap();
            out.push(self.mods_loaded_entry(at, finished));
        }

        let parsed = parse_line(&clean);
        let message = parsed.as_ref().map_or(clean.as_str(), |p| p.message);
        let raw_level = parsed.as_ref().map(|p| p.level);
        let thread = parsed.as_ref().and_then(|p| p.thread);

        // Crash markers always surface at Quiet/Fatal.
        if message.contains("---- Minecraft Crash Report ----")
            || message.contains("#@!@# Game crashed!")
            || message.contains("#@?@# Game crashed!")
        {
            // The report and the line about where it was saved are one crash.
            if std::mem::replace(&mut self.in_crash_report, true) {
                return vec![self.raw_entry(at, stream, LogLevel::Trace, Verbosity::Extreme, &clean, thread)];
            }
            out.push(self.milestone(at, LogLevel::Fatal, Verbosity::Quiet, "Minecraft crashed", &clean, thread, raw_level));
            return out;
        }
        if message.contains("java.lang.OutOfMemoryError") {
            out.push(self.milestone(at, LogLevel::Fatal, Verbosity::Quiet, "Minecraft ran out of memory", &clean, thread, raw_level));
            return out;
        }

        // Fabric / Quilt mod loading header: `[main/INFO] (FabricLoader/...) Loading 84 mods:`.
        if let Some((loader, count)) = parse_loading_mods(&clean, message) {
            self.pending_mods = Some(PendingMods { loader, count, items: Vec::new() });
            out.push(self.raw_entry(at, stream, LogLevel::Debug, Verbosity::Detailed, &clean, thread));
            return out;
        }

        // Forge / NeoForge mod loading signals.
        if let Some(summary) = forge_mod_milestone(message) {
            out.push(self.milestone(at, LogLevel::Info, Verbosity::Default, &summary, &clean, thread, raw_level));
            return out;
        }

        // Mod resolution / loading failures.
        if message.contains("Incompatible mods found!")
            || message.contains("Missing or unsupported mandatory dependencies")
            || message.contains("Mod resolution encountered an incompatible mod set")
            || message.contains("ModLoadingException")
            || message.contains("LoadingFailedException")
        {
            out.push(self.milestone(at, LogLevel::Error, Verbosity::Quiet, "Mod loading failed", &clean, thread, raw_level));
            return out;
        }

        // World lifecycle (singleplayer integrated server).
        if let Some(world) = parse_preparing_level(message) {
            self.current_world = Some(world.clone());
            self.current_server = None;
            out.push(self.milestone(at, LogLevel::Info, Verbosity::Default, &format!("Loading world \"{world}\""), &clean, thread, raw_level));
            return out;
        }
        if message.contains("Starting integrated minecraft server") {
            let summary = match &self.current_world {
                Some(world) => format!("Opening world \"{world}\""),
                None => "Opening singleplayer world".into(),
            };
            out.push(self.milestone(at, LogLevel::Info, Verbosity::Default, &summary, &clean, thread, raw_level));
            return out;
        }
        if message.starts_with("Preparing start region for dimension") {
            out.push(self.milestone(at, LogLevel::Debug, Verbosity::Detailed, message, &clean, thread, raw_level));
            return out;
        }
        if message.starts_with("Time elapsed:") && self.current_world.is_some() {
            let world = self.current_world.as_deref().unwrap_or("world");
            out.push(self.milestone(at, LogLevel::Info, Verbosity::Default, &format!("World \"{world}\" loaded ({message})"), &clean, thread, raw_level));
            return out;
        }
        if message == "Saving and pausing game..." {
            let summary = match &self.current_world {
                Some(world) => format!("Saving world \"{world}\" (paused)"),
                None => "Saving world (paused)".into(),
            };
            out.push(self.milestone(at, LogLevel::Debug, Verbosity::Detailed, &summary, &clean, thread, raw_level));
            return out;
        }
        if message.starts_with("Saving chunks for level") {
            let world = parse_quoted_bracket(message).or_else(|| self.current_world.clone());
            if let Some(name) = &world {
                self.current_world = Some(name.clone());
            }
            let summary = match world {
                Some(w) => format!("Saving chunks for \"{w}\""),
                None => "Saving world chunks".into(),
            };
            out.push(self.milestone(at, LogLevel::Debug, Verbosity::Detailed, &summary, &clean, thread, raw_level));
            return out;
        }
        if message == "Stopping server" {
            let summary = match &self.current_world {
                Some(world) => format!("Closing world \"{world}\""),
                None => "Closing singleplayer world".into(),
            };
            out.push(self.milestone(at, LogLevel::Info, Verbosity::Default, &summary, &clean, thread, raw_level));
            return out;
        }
        if message.contains("All dimensions are saved") {
            let summary = match &self.current_world {
                Some(world) => format!("Saved and closed world \"{world}\""),
                None => "World saved".into(),
            };
            out.push(self.milestone(at, LogLevel::Info, Verbosity::Default, &summary, &clean, thread, raw_level));
            self.current_world = None;
            return out;
        }

        // Multiplayer connect / disconnect.
        if let Some(address) = crate::servers::connecting_to(&clean) {
            self.current_server = Some(address.clone());
            self.current_world = None;
            out.push(self.milestone(at, LogLevel::Info, Verbosity::Default, &format!("Connecting to server {address}"), &clean, thread, raw_level));
            return out;
        }
        if message.starts_with("Failed to connect to the server") || message.starts_with("Disconnected:") || message.starts_with("Lost connection:") {
            let summary = match &self.current_server {
                Some(server) => format!("Disconnected from {server}: {message}"),
                None => message.to_string(),
            };
            out.push(self.milestone(at, LogLevel::Warn, Verbosity::Default, &summary, &clean, thread, raw_level));
            self.current_server = None;
            return out;
        }

        // Window / resources / game stopping.
        if !self.window_logged && (message.contains("Backend library") || message.contains("LWJGL version")) {
            self.window_logged = true;
            out.push(self.milestone(at, LogLevel::Info, Verbosity::Default, "Game window opened", &clean, thread, raw_level));
            return out;
        }
        if message.starts_with("Reloading ResourceManager") {
            out.push(self.milestone(at, LogLevel::Info, Verbosity::Default, "Reloading resource packs", &clean, thread, raw_level));
            return out;
        }
        if message == "Stopping!" {
            out.push(self.milestone(at, LogLevel::Info, Verbosity::Default, "Minecraft is closing", &clean, thread, raw_level));
            return out;
        }

        // Preserve Minecraft's own severities for non-milestone lines.
        match raw_level {
            Some("FATAL") => out.push(self.raw_entry(at, stream, LogLevel::Fatal, Verbosity::Quiet, &clean, thread)),
            Some("ERROR") => out.push(self.raw_entry(at, stream, LogLevel::Error, Verbosity::Quiet, &clean, thread)),
            Some("WARN") => out.push(self.raw_entry(at, stream, LogLevel::Warn, Verbosity::Default, &clean, thread)),
            Some("DEBUG") => out.push(self.raw_entry(at, stream, LogLevel::Debug, Verbosity::Extreme, &clean, thread)),
            Some("TRACE") => out.push(self.raw_entry(at, stream, LogLevel::Trace, Verbosity::Extreme, &clean, thread)),
            // Where an error came from goes on for dozens of lines: those are for Extreme.
            _ if stream == "stderr" && !self.in_crash_report && !is_trace_line(&clean) => {
                out.push(self.raw_entry(at, stream, LogLevel::Warn, Verbosity::Detailed, &clean, thread));
            }
            _ => {
                out.push(self.raw_entry(at, stream, LogLevel::Trace, Verbosity::Extreme, &clean, thread));
            }
        }
        out
    }

    /// Flushes any buffered mod list when the game process ends.
    pub fn finish(&mut self, at: i64) -> Vec<LogEntry> {
        self.pending_mods.take().map(|pending| vec![self.mods_loaded_entry(at, pending)]).unwrap_or_default()
    }

    fn mods_loaded_entry(&self, at: i64, pending: PendingMods) -> LogEntry {
        let noun = if pending.count == 1 { "mod" } else { "mods" };
        let summary = format!("Loaded {} {noun} ({})", pending.count, pending.loader);
        let mut entry = LogEntry::new(at, LogLevel::Info, Category::Mods, "minecraft::mods", &summary)
            .tier(Verbosity::Default)
            .instance(self.instance_id.as_deref(), self.instance_name.as_deref())
            .data(json!({ "loader": pending.loader, "count": pending.count }));
        if !pending.items.is_empty() {
            entry = entry.detail(pending.items.join("\n"));
        }
        entry
    }

    #[allow(clippy::too_many_arguments)]
    fn milestone(
        &self,
        at: i64,
        level: LogLevel,
        tier: Verbosity,
        summary: &str,
        raw_line: &str,
        thread: Option<&str>,
        raw_level: Option<&str>,
    ) -> LogEntry {
        // By how it starts: worlds and servers can have any word in their names.
        const WORLDS: [&str; 9] = ["Loading world", "Opening world", "Opening singleplayer", "World ", "Saving ", "Saved ", "Closing world", "Closing singleplayer", "Preparing start region"];
        const ELSEWHERE: [&str; 6] = ["Connecting to", "Disconnected", "Failed to connect", "Lost connection", "Minecraft ", "Reloading "];
        let category = if WORLDS.iter().any(|start| summary.starts_with(start)) {
            Category::Worlds
        } else if !ELSEWHERE.iter().any(|start| summary.starts_with(start)) && summary.to_lowercase().contains("mod") {
            Category::Mods
        } else {
            Category::Minecraft
        };
        let mut data = serde_json::Map::new();
        if let Some(thread) = thread {
            data.insert("thread".into(), json!(thread));
        }
        if let Some(raw_level) = raw_level {
            data.insert("rawLevel".into(), json!(raw_level));
        }
        let mut entry = LogEntry::new(at, level, category, "minecraft", summary)
            .tier(tier)
            .instance(self.instance_id.as_deref(), self.instance_name.as_deref())
            .world(self.current_world.as_deref())
            .detail(raw_line);
        if !data.is_empty() {
            entry = entry.data(serde_json::Value::Object(data));
        }
        entry
    }

    fn raw_entry(&self, at: i64, stream: &str, level: LogLevel, tier: Verbosity, line: &str, thread: Option<&str>) -> LogEntry {
        let mut data = serde_json::Map::new();
        data.insert("stream".into(), json!(stream));
        if let Some(thread) = thread {
            data.insert("thread".into(), json!(thread));
        }
        LogEntry::new(at, level, Category::Minecraft, "minecraft::output", line)
            .tier(tier)
            .instance(self.instance_id.as_deref(), self.instance_name.as_deref())
            .world(self.current_world.as_deref())
            .detail(line)
            .data(serde_json::Value::Object(data))
    }
}

/// A chat line without what was said, or None when it isn't chat: what the game's chat shows
/// (`[CHAT] ...`), and what a singleplayer or LAN world hears (`<Name> ...`).
fn without_chat(line: &str) -> Option<String> {
    if let Some((before, _)) = line.split_once("[CHAT]") {
        return Some(format!("{before}[CHAT] (chat isn't kept)"));
    }
    let message = parse_line(line)?.message;
    let said = message.strip_prefix("[Not Secure] ").unwrap_or(message);
    if said.strip_prefix('<')?.split_once("> ")?.0.chars().count() > 64 {
        return None;
    }
    Some(format!("{}(chat isn't kept)", &line[..line.len() - said.len()]))
}

/// A line of a stack trace.
fn is_trace_line(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("at ") || line.starts_with("Caused by:") || line.starts_with("Suppressed:") || (line.starts_with("... ") && line.ends_with(" more"))
}

struct ParsedLine<'a> {
    thread: Option<&'a str>,
    level: &'a str,
    message: &'a str,
}

/// Parses standard Minecraft / Fabric / Quilt / Forge / NeoForge prefixes:
/// - `[12:34:56] [Server thread/INFO]: msg`
/// - `[12:34:56] [main/INFO] (FabricLoader): msg`
/// - `[14Dec2026 15:38:53.454] [main/INFO] [logger/]: msg`
/// - `[12:34:56 INFO]: msg`
fn parse_line(line: &str) -> Option<ParsedLine<'_>> {
    let (stamp, rest) = line.strip_prefix('[')?.split_once(']')?;
    if !is_time_stamp(stamp) {
        return None;
    }
    if let Some(message) = rest.strip_prefix(": ") {
        let (_, level) = stamp.rsplit_once(' ')?;
        return Some(ParsedLine { thread: None, level, message });
    }
    let (source, rest) = rest.strip_prefix(" [")?.split_once(']')?;
    let (thread, level) = source.rsplit_once('/')?;
    let message = if let Some(msg) = rest.strip_prefix(": ") {
        msg
    } else if let Some(after) = rest.strip_prefix(" [") {
        after.split_once("]: ")?.1
    } else if let Some(after) = rest.strip_prefix(" (") {
        after.split_once(") ").map(|(_, m)| m).or_else(|| after.split_once("): ").map(|(_, m)| m))?
    } else {
        return None;
    };
    Some(ParsedLine { thread: Some(thread), level, message })
}

fn is_time_stamp(stamp: &str) -> bool {
    let clock = stamp.rsplit(' ').next().unwrap_or(stamp);
    let (clock, frac) = clock.split_once(['.', ',']).unwrap_or((clock, "0"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    stamp.len() <= 40 && digits(frac) && clock.split(':').count() == 3 && clock.split(':').all(|p| p.len() == 2 && digits(p))
}

fn parse_loading_mods(full_line: &str, message: &str) -> Option<(&'static str, usize)> {
    let rest = message.strip_prefix("Loading ")?;
    let (num, tail) = rest.split_once(' ')?;
    if !tail.starts_with("mods:") && !tail.starts_with("mod:") {
        return None;
    }
    let count = num.parse::<usize>().ok()?;
    let loader = if full_line.contains("Quilt") { "Quilt" } else { "Fabric" };
    Some((loader, count))
}

fn forge_mod_milestone(message: &str) -> Option<String> {
    if let Some(rest) = message.strip_prefix("ModLauncher running:") {
        return Some(format!("ModLauncher starting ({})", rest.trim()));
    }
    if let Some(rest) = message.strip_prefix("Found mod file ") {
        let file = rest.split_whitespace().next().unwrap_or(rest.trim());
        return Some(format!("Found mod file {file}"));
    }
    if message.contains("Mod List:") || message.starts_with("Constructing ") && message.contains(" mods") {
        return Some(message.trim().to_string());
    }
    None
}

fn parse_preparing_level(message: &str) -> Option<String> {
    let rest = message.strip_prefix("Preparing level \"")?;
    rest.strip_suffix('"').map(str::to_string)
}

fn parse_quoted_bracket(message: &str) -> Option<String> {
    let (_, after) = message.split_once("ServerLevel[")?;
    let (name, _) = after.split_once(']')?;
    (!name.is_empty()).then(|| name.to_string())
}

fn strip_codes(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '§' => {
                chars.next();
            }
            '\u{1b}' => {
                if chars.next_if_eq(&'[').is_some() {
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fabric_mod_list_and_world_lifecycle() {
        let mut tracker = Tracker::new("inst-1", "Fabric 26.3", None);
        let e1 = tracker.feed(1, "stdout", "[12:00:00] [main/INFO] (FabricLoader/GameProvider) Loading 2 mods:");
        assert_eq!(e1.len(), 1);
        assert_eq!(e1[0].tier, Verbosity::Detailed);
        let _ = tracker.feed(2, "stdout", "\t- fabricloader 0.16.9");
        let _ = tracker.feed(3, "stdout", "\t- sodium 0.6.0");
        let e4 = tracker.feed(4, "stdout", "[12:00:05] [Render thread/INFO]: Backend library: LWJGL version 3.3.3");
        assert_eq!(e4.len(), 2);
        assert_eq!(e4[0].summary, "Loaded 2 mods (Fabric)");
        assert_eq!(e4[0].tier, Verbosity::Default);
        assert!(e4[0].detail.as_deref().unwrap().contains("sodium 0.6.0"));
        assert_eq!(e4[1].summary, "Game window opened");

        let w1 = tracker.feed(10, "stdout", "[12:01:00] [Server thread/INFO]: Starting integrated minecraft server version 1.21.4");
        assert_eq!(w1[0].summary, "Opening singleplayer world");
        let w2 = tracker.feed(11, "stdout", "[12:01:01] [Server thread/INFO]: Preparing level \"My World\"");
        assert_eq!(w2[0].summary, "Loading world \"My World\"");
        assert_eq!(w2[0].world.as_deref(), Some("My World"));
        let w3 = tracker.feed(12, "stdout", "[12:01:04] [Server thread/INFO]: Time elapsed: 2450 ms");
        assert_eq!(w3[0].summary, "World \"My World\" loaded (Time elapsed: 2450 ms)");
        let w4 = tracker.feed(20, "stdout", "[12:05:00] [Server thread/INFO]: Stopping server");
        assert_eq!(w4[0].summary, "Closing world \"My World\"");
        let w5 = tracker.feed(21, "stdout", "[12:05:01] [Server thread/INFO]: ThreadedAnvilChunkStorage: All dimensions are saved");
        assert_eq!(w5[0].summary, "Saved and closed world \"My World\"");
    }

    #[test]
    fn parses_forge_errors_and_crashes() {
        let mut tracker = Tracker::new("inst-2", "Forge 1.20.1", None);
        let mod_line = tracker.feed(1, "stdout", "[14Dec2026 15:38:53.454] [main/INFO] [cp.mo.mo.Launcher/MODLAUNCHER]: ModLauncher running: args [--gameDir]");
        assert_eq!(mod_line[0].category, Category::Mods);
        assert_eq!(mod_line[0].tier, Verbosity::Default);

        let err = tracker.feed(2, "stderr", "[14Dec2026 15:38:54.000] [main/ERROR] [minecraft/Main]: Something exploded");
        assert_eq!(err[0].level, LogLevel::Error);
        assert_eq!(err[0].tier, Verbosity::Quiet);

        let crash = tracker.feed(3, "stdout", "---- Minecraft Crash Report ----");
        assert_eq!(crash[0].level, LogLevel::Fatal);
        assert_eq!(crash[0].summary, "Minecraft crashed");
    }

    #[test]
    fn keeps_raw_lines_at_extreme_and_strips_ansi() {
        let mut tracker = Tracker::new("inst-3", "Vanilla", None);
        let raw = tracker.feed(1, "stdout", "\u{1b}[32m[12:00:00] [Render thread/INFO]: Loaded 123 recipes\u{1b}[0m");
        assert_eq!(raw.len(), 1);
        assert_eq!(raw[0].tier, Verbosity::Extreme);
        assert_eq!(raw[0].level, LogLevel::Trace);
        assert!(!raw[0].summary.contains("\u{1b}"));
    }

    #[test]
    fn tracks_multiplayer_connect_and_disconnect() {
        let mut tracker = Tracker::new("inst-4", "Fabric", None);
        let c = tracker.feed(1, "stdout", "[12:00:00] [Render thread/INFO]: Connecting to play.example.net, 25565");
        assert_eq!(c[0].summary, "Connecting to server play.example.net");
        let d = tracker.feed(2, "stdout", "[12:10:00] [Render thread/WARN]: Failed to connect to the server: Timed out");
        assert_eq!(d[0].level, LogLevel::Warn);
        assert!(d[0].summary.contains("play.example.net"));
    }

    #[test]
    fn never_keeps_what_players_say() {
        let mut tracker = Tracker::new("i1", "Fabric", None);
        let lines = [
            "[12:00:01] [Render thread/INFO]: [System] [CHAT] Alex joined, secret one",
            "a second line of secret two",
            "[12:00:02] [Render thread/INFO]: [CHAT] <Alex> java.lang.OutOfMemoryError secret three",
            "[12:00:03] [Server thread/INFO]: [Not Secure] <Alex> secret four",
            "[12:00:04] [Server thread/INFO]: <Alex> secret five",
        ];
        for line in lines {
            for entry in tracker.feed(1, "stdout", line) {
                assert_eq!(entry.level, LogLevel::Trace);
                assert!(!serde_json::to_string(&entry).unwrap().contains("secret"), "{entry:?}");
            }
        }
        // And the line after chat is itself again.
        assert_eq!(tracker.feed(2, "stdout", "[12:00:05] [Render thread/INFO]: Stopping!")[0].summary, "Minecraft is closing");
    }

    #[test]
    fn a_crash_is_one_problem_and_names_dont_pick_the_category() {
        let mut tracker = Tracker::new("i1", "Fabric", None);
        let world = tracker.feed(1, "stdout", "[12:00:01] [Server thread/INFO]: Preparing level \"My modded world\"");
        assert_eq!(world[0].category, Category::Worlds);
        let server = tracker.feed(1, "stdout", "[12:00:01] [Render thread/INFO]: Connecting to modded.example.net, 25565");
        assert_eq!(server[0].category, Category::Minecraft);
        let lines = ["java.lang.IllegalStateException: no", "\tat net.minecraft.Thing.run(Thing.java:1)", "\t... 12 more"];
        let warnings = lines.iter().flat_map(|line| tracker.feed(2, "stderr", line)).filter(|entry| entry.level == LogLevel::Warn).count();
        assert_eq!(warnings, 1);
        let crash = ["---- Minecraft Crash Report ----", "#@!@# Game crashed! Crash report saved to: #@!@# x.txt"];
        let fatal = crash.iter().flat_map(|line| tracker.feed(3, "stdout", line)).filter(|entry| entry.level == LogLevel::Fatal).count();
        assert_eq!(fatal, 1);
    }
}

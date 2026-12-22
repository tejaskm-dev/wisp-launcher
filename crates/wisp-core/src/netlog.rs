//! The connection log: what Wisp did to let players onto servers, kept apart from each server's
//! own console. On the host it follows the ways in (Wisp's door on the server's port, the router's
//! opening, the playit tunnel, the link to friends' Wisps), who asked to join and what they were
//! told, and the reports players send when joining didn't work. On a joining player's computer it
//! follows each join step by step, and when one fails, says what most likely went wrong, on whose
//! side, and what to try: the report the player can send to whoever runs the server.
//!
//! One JSON line per entry in `logs/connections.log`, started over (the last one kept beside it)
//! past a megabyte.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// How much an entry matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    /// Worth knowing: something didn't work, but there's another way.
    Warn,
    /// Something players will notice.
    Problem,
}

/// One thing that happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// Unix milliseconds.
    pub at: i64,
    /// The server hosted here it's about (its id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// The join it's part of, on the joining side: whose server, or which address or code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join: Option<String>,
    pub level: Level,
    /// Which part of the way in: "door", "router", "playit", "link", "join", "skins", "names",
    /// "players", "report", "server".
    pub area: String,
    pub text: String,
}

/// The longest text kept in an entry.
const LONGEST_TEXT: usize = 600;
/// Past this the log starts over.
const LIMIT: u64 = 1024 * 1024;

impl Entry {
    pub fn new(at: i64, level: Level, area: &str, text: &str) -> Self {
        let mut text = text.trim().to_string();
        if text.len() > LONGEST_TEXT {
            let mut cut = LONGEST_TEXT;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            text.truncate(cut);
            text.push('…');
        }
        Self { at, server: None, join: None, level, area: area.to_string(), text }
    }

    pub fn server(mut self, id: Option<&str>) -> Self {
        self.server = id.map(str::to_string);
        self
    }

    pub fn join(mut self, joined: Option<&str>) -> Self {
        self.join = joined.map(str::to_string);
        self
    }
}

/// The log file.
#[derive(Debug, Clone)]
pub struct Log {
    path: PathBuf,
}

impl Log {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Where it is (in Wisp's logs folder).
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn older(&self) -> PathBuf {
        self.path.with_extension("old.log")
    }

    pub fn write(&self, entry: &Entry) -> std::io::Result<()> {
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        if std::fs::metadata(&self.path).is_ok_and(|meta| meta.len() > LIMIT) {
            let _ = std::fs::rename(&self.path, self.older());
        }
        let mut line = serde_json::to_string(entry).map_err(std::io::Error::other)?;
        line.push('\n');
        std::fs::OpenOptions::new().create(true).append(true).open(&self.path)?.write_all(line.as_bytes())
    }

    /// The newest `most` entries that `keep` keeps, oldest first (from the last log too, when the
    /// current one is short of them).
    pub fn read(&self, keep: &dyn Fn(&Entry) -> bool, most: usize) -> Vec<Entry> {
        let parse = |text: String| -> Vec<Entry> { text.lines().filter_map(|line| serde_json::from_str::<Entry>(line).ok()).filter(|entry| keep(entry)).collect() };
        let mut entries = parse(std::fs::read_to_string(&self.path).unwrap_or_default());
        if entries.len() < most {
            let mut older = parse(std::fs::read_to_string(self.older()).unwrap_or_default());
            older.append(&mut entries);
            entries = older;
        }
        let extra = entries.len().saturating_sub(most);
        entries.drain(..extra);
        entries
    }
}

/// Which side of a join something went wrong on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// The joining player's computer or connection.
    Player,
    /// The computer running the server, or how it's set up.
    Host,
    /// Between them: routers, tunnels, the internet.
    Network,
    Unknown,
}

/// What most likely went wrong with a join, in words for both sides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cause {
    pub side: Side,
    /// "Their Wisp didn't answer".
    pub title: String,
    /// What that means.
    pub detail: String,
    /// What the joining player can try.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_fix: Option<String>,
    /// What whoever runs the server can try.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_fix: Option<String>,
}

/// What a player's Wisp found when joining a server didn't work: shown to them, and sent to
/// whoever runs the server if they choose to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinReport {
    pub id: String,
    /// Unix milliseconds.
    pub at: i64,
    /// The player's Minecraft name.
    pub player: String,
    /// What they tried to join: the friend's name, the address or the code.
    pub joined: String,
    /// "friend", "address" or "code".
    pub how: String,
    /// The hosted server's id, when the host told it (friend and code joins).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_id: Option<String>,
    /// Their Wisp's version and their system ("Wisp 0.2.0 on macOS").
    pub wisp: String,
    /// What they were told.
    pub error: String,
    pub cause: Cause,
    /// What their Wisp did, step by step.
    pub steps: Vec<Entry>,
}

/// The most steps a report carries (the last ones).
pub const REPORT_STEPS: usize = 40;

impl JoinReport {
    /// The report as plain text, for pasting into a chat or a bug report.
    pub fn text(&self) -> String {
        let mut text = format!(
            "Wisp join report\n{} tried to join {} ({}), {}\nWhat they saw: {}\nLikely cause ({}): {}\n{}\n",
            self.player,
            self.joined,
            self.how,
            self.wisp,
            self.error,
            match self.cause.side {
                Side::Player => "the player's side",
                Side::Host => "the host's side",
                Side::Network => "between them",
                Side::Unknown => "not sure",
            },
            self.cause.title,
            self.cause.detail
        );
        if let Some(fix) = &self.cause.player_fix {
            text.push_str(&format!("For the player: {fix}\n"));
        }
        if let Some(fix) = &self.cause.host_fix {
            text.push_str(&format!("For the host: {fix}\n"));
        }
        text.push_str("\nSteps:\n");
        let start = self.steps.first().map_or(self.at, |step| step.at);
        for step in &self.steps {
            let mark = match step.level {
                Level::Info => " ",
                Level::Warn => "!",
                Level::Problem => "x",
            };
            text.push_str(&format!("{mark} +{:>6} ms  [{}] {}\n", step.at - start, step.area, step.text));
        }
        text
    }

    /// Trimmed to what's worth sending (the last steps, no overlong texts).
    pub fn trimmed(mut self) -> Self {
        let extra = self.steps.len().saturating_sub(REPORT_STEPS);
        self.steps.drain(..extra);
        self.error = Entry::new(0, Level::Info, "", &self.error).text;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_entries_and_reads_back_the_newest() {
        let dir = std::env::temp_dir().join(format!("wisp-netlog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let log = Log::new(dir.join("logs").join("connections.log"));
        assert!(log.read(&|_| true, 10).is_empty(), "nothing yet");
        for at in 0..30 {
            let entry = Entry::new(at, if at % 10 == 0 { Level::Problem } else { Level::Info }, "door", &format!("step {at}")).server(Some(if at % 2 == 0 { "a" } else { "b" }));
            log.write(&entry).unwrap();
        }
        let newest = log.read(&|entry| entry.server.as_deref() == Some("a"), 5);
        assert_eq!(newest.iter().map(|entry| entry.at).collect::<Vec<_>>(), vec![20, 22, 24, 26, 28]);
        let problems = log.read(&|entry| entry.level == Level::Problem, 100);
        assert_eq!(problems.len(), 3);
        // Past the limit it starts over, and the last log still answers.
        std::fs::write(log.path(), vec![b'x'; LIMIT as usize + 1]).unwrap();
        log.write(&Entry::new(99, Level::Info, "door", "after")).unwrap();
        assert_eq!(log.read(&|_| true, 1)[0].at, 99);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn long_texts_are_cut_on_a_character() {
        let entry = Entry::new(0, Level::Info, "join", &"é".repeat(LONGEST_TEXT));
        assert!(entry.text.len() <= LONGEST_TEXT + '…'.len_utf8());
        assert!(entry.text.ends_with('…'));
    }

    #[test]
    fn a_report_reads_as_text_and_trims() {
        let steps: Vec<Entry> = (0..50).map(|at| Entry::new(1000 + at * 10, Level::Info, "join", &format!("step {at}"))).collect();
        let report = JoinReport {
            id: "r1".into(),
            at: 1000,
            player: "Alex".into(),
            joined: "Tejas's server".into(),
            how: "friend".into(),
            server_id: Some("s".into()),
            wisp: "Wisp 0.2.0 on macOS".into(),
            error: "Couldn't reach their computer.".into(),
            cause: Cause { side: Side::Network, title: "Couldn't reach them".into(), detail: "Both routers are strict.".into(), player_fix: None, host_fix: Some("Give the server a playit address.".into()) },
            steps,
        }
        .trimmed();
        assert_eq!(report.steps.len(), REPORT_STEPS);
        assert_eq!(report.steps[0].text, "step 10");
        let text = report.text();
        assert!(text.contains("Likely cause (between them): Couldn't reach them"));
        assert!(text.contains("For the host: Give the server a playit address."));
        assert!(text.contains("+     0 ms  [join] step 10"));
        let again: JoinReport = serde_json::from_str(&serde_json::to_string(&report).unwrap()).unwrap();
        assert_eq!(again, report);
    }
}

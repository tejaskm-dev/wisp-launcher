//! Wisp's unified application log: everything Wisp and Minecraft do, written as one JSON object
//! per line in daily files under `<data>/logs/app/`.
//!
//! Files are named by UTC date and segment (`YYYY-MM-DD.000.jsonl`, `YYYY-MM-DD.001.jsonl`, …),
//! rotated within a day past `MAX_PART_BYTES`, and pruned automatically past the retention window
//! (`retention_days`) or total disk cap (`max_total_mb`).
//!
//! Every entry is always recorded (up to `extreme`) with secrets redacted before hitting disk.
//! The verbosity level in Settings controls what is displayed, so raising it reveals detail from
//! earlier events retroactively.

pub mod minecraft;

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A single rotated file inside a day stops growing past 5 MB so cleanup stays granular.
pub const MAX_PART_BYTES: u64 = 5 * 1024 * 1024;
/// Per-day cap (25 MB) so one runaway game loop cannot crowd out 30 days of history.
pub const DEFAULT_MAX_DAY_BYTES: u64 = 25 * 1024 * 1024;
pub const DEFAULT_RETENTION_DAYS: u32 = 30;
pub const DEFAULT_MAX_TOTAL_MB: u32 = 100;
pub const RETENTION_DAYS_RANGE: (u32, u32) = (1, 365);
pub const MAX_TOTAL_MB_RANGE: (u32, u32) = (10, 1024);

const MAX_SUMMARY_BYTES: usize = 600;
const MAX_DETAIL_BYTES: usize = 8 * 1024;
const PRUNE_EVERY_WRITES: u64 = 200;
const MS_PER_DAY: i64 = 86_400_000;
const DEFAULT_QUERY_LIMIT: usize = 400;
const MAX_QUERY_LIMIT: usize = 2000;

/// Severity of one entry, from lowest (`trace`) to highest (`fatal`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
    Fatal,
}

impl LogLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
            Self::Fatal => "fatal",
        }
    }

    pub fn default_tier(self) -> Verbosity {
        match self {
            Self::Error | Self::Fatal => Verbosity::Quiet,
            Self::Warn | Self::Info => Verbosity::Default,
            Self::Debug => Verbosity::Detailed,
            Self::Trace => Verbosity::Extreme,
        }
    }
}

/// How much detail to display in Settings → Logs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verbosity {
    Quiet,
    #[default]
    Default,
    Detailed,
    Extreme,
}

/// Broad area an entry belongs to, for filtering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    Startup,
    Settings,
    Instances,
    Mods,
    Worlds,
    Minecraft,
    Launch,
    Sync,
    Hosting,
    Connections,
    Friends,
    Accounts,
    Skins,
    Updates,
    Fixes,
    Ui,
    System,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Startup => "startup",
            Self::Settings => "settings",
            Self::Instances => "instances",
            Self::Mods => "mods",
            Self::Worlds => "worlds",
            Self::Minecraft => "minecraft",
            Self::Launch => "launch",
            Self::Sync => "sync",
            Self::Hosting => "hosting",
            Self::Connections => "connections",
            Self::Friends => "friends",
            Self::Accounts => "accounts",
            Self::Skins => "skins",
            Self::Updates => "updates",
            Self::Fixes => "fixes",
            Self::Ui => "ui",
            Self::System => "system",
        }
    }
}

/// One recorded event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub id: String,
    /// Unix milliseconds (UTC).
    pub at: i64,
    pub level: LogLevel,
    /// Minimum verbosity tier required for this entry to appear.
    pub tier: Verbosity,
    pub category: Category,
    /// Short module or subsystem tag, e.g. `launch::run`, `instance_page`, `ui::nav`.
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world: Option<String>,
    /// True for routine background polls, heartbeats, and no-op ticks hidden by "Hide noise".
    #[serde(default)]
    pub noise: bool,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl LogEntry {
    pub fn new(at: i64, level: LogLevel, category: Category, source: &str, summary: &str) -> Self {
        Self {
            id: crate::journal::new_id(at),
            at,
            level,
            tier: level.default_tier(),
            category,
            source: source.to_string(),
            instance_id: None,
            instance_name: None,
            server_id: None,
            world: None,
            noise: false,
            summary: truncate_utf8(summary.trim(), MAX_SUMMARY_BYTES),
            detail: None,
            data: None,
        }
    }

    pub fn tier(mut self, tier: Verbosity) -> Self {
        self.tier = tier;
        self
    }

    pub fn instance(mut self, id: Option<&str>, name: Option<&str>) -> Self {
        self.instance_id = id.map(str::to_string);
        self.instance_name = name.map(str::to_string);
        self
    }

    pub fn server(mut self, id: Option<&str>) -> Self {
        self.server_id = id.map(str::to_string);
        self
    }

    pub fn world(mut self, world: Option<&str>) -> Self {
        self.world = world.map(str::to_string);
        self
    }

    pub fn noise(mut self, noise: bool) -> Self {
        self.noise = noise;
        self
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        let text = detail.into();
        let trimmed = text.trim_end();
        // What the summary already says in full isn't kept twice.
        if !trimmed.is_empty() && trimmed.trim() != self.summary {
            self.detail = Some(truncate_utf8(trimmed, MAX_DETAIL_BYTES));
        }
        self
    }

    pub fn data(mut self, data: Value) -> Self {
        if !data.is_null() {
            self.data = Some(data);
        }
        self
    }

    fn redacted(mut self, redactor: &Redactor) -> Self {
        self.summary = redactor.scrub(&self.summary);
        self.detail = self.detail.map(|text| redactor.scrub(&text));
        self.data = self.data.map(|value| redactor.scrub_value(value));
        self
    }
}

/// Retention and rotation limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionConfig {
    pub retention_days: u32,
    pub max_total_bytes: u64,
    pub max_day_bytes: u64,
    pub max_part_bytes: u64,
}

impl Default for RetentionConfig {
    fn default() -> Self {
        Self {
            retention_days: DEFAULT_RETENTION_DAYS,
            max_total_bytes: u64::from(DEFAULT_MAX_TOTAL_MB) * 1024 * 1024,
            max_day_bytes: DEFAULT_MAX_DAY_BYTES,
            max_part_bytes: MAX_PART_BYTES,
        }
    }
}

impl RetentionConfig {
    pub fn from_prefs(retention_days: u32, max_total_mb: u32) -> Self {
        let retention_days = retention_days.clamp(RETENTION_DAYS_RANGE.0, RETENTION_DAYS_RANGE.1);
        let max_total_mb = max_total_mb.clamp(MAX_TOTAL_MB_RANGE.0, MAX_TOTAL_MB_RANGE.1);
        let max_total_bytes = u64::from(max_total_mb) * 1024 * 1024;
        Self {
            retention_days,
            max_total_bytes,
            max_day_bytes: DEFAULT_MAX_DAY_BYTES.min(max_total_bytes),
            max_part_bytes: MAX_PART_BYTES.min(max_total_bytes / 2).max(64 * 1024),
        }
    }
}

/// Summary of one calendar day in the user's local timezone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogDay {
    /// Local calendar date: `YYYY-MM-DD`.
    pub date: String,
    pub count: usize,
    pub bytes: u64,
    pub warn_count: usize,
    pub error_count: usize,
}

/// Total disk usage for `<data>/logs/app/`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogUsage {
    pub bytes: u64,
    pub files: usize,
    pub days: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelCounts {
    pub fatal: usize,
    pub error: usize,
    pub warn: usize,
    pub info: usize,
    pub debug: usize,
    pub trace: usize,
}

impl LevelCounts {
    fn add(&mut self, level: LogLevel) {
        match level {
            LogLevel::Fatal => self.fatal += 1,
            LogLevel::Error => self.error += 1,
            LogLevel::Warn => self.warn += 1,
            LogLevel::Info => self.info += 1,
            LogLevel::Debug => self.debug += 1,
            LogLevel::Trace => self.trace += 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceRef {
    pub id: String,
    pub name: String,
}

/// Filter parameters for querying logs.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LogQuery {
    /// Inclusive lower bound (Unix ms UTC).
    pub start_ms: Option<i64>,
    /// Exclusive upper bound (Unix ms UTC).
    pub end_ms: Option<i64>,
    pub verbosity: Verbosity,
    /// Empty means all levels.
    pub levels: Vec<LogLevel>,
    /// Empty means all categories.
    pub categories: Vec<Category>,
    pub instance_id: Option<String>,
    pub hide_noise: bool,
    pub search: Option<String>,
    /// Only entries recorded before this one (ids go up in the order entries are recorded).
    pub before_id: Option<String>,
    pub limit: Option<usize>,
}

impl LogQuery {
    fn needle(&self) -> Option<String> {
        self.search
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_lowercase)
    }

    fn matches_level(&self, entry: &LogEntry) -> bool {
        self.levels.is_empty() || self.levels.contains(&entry.level)
    }

    /// Everything but the level and the noise, which are counted before they're left out.
    fn matches_scope(&self, entry: &LogEntry, needle: Option<&str>) -> bool {
        if self.start_ms.is_some_and(|start| entry.at < start) {
            return false;
        }
        if self.end_ms.is_some_and(|end| entry.at >= end) {
            return false;
        }
        if entry.tier > self.verbosity {
            return false;
        }
        if !self.categories.is_empty() && !self.categories.contains(&entry.category) {
            return false;
        }
        if let Some(instance) = &self.instance_id
            && entry.instance_id.as_deref() != Some(instance.as_str())
        {
            return false;
        }
        if let Some(needle) = needle {
            let hit = entry.summary.to_lowercase().contains(needle)
                || entry.detail.as_deref().is_some_and(|d| d.to_lowercase().contains(needle))
                || entry.source.to_lowercase().contains(needle)
                || entry.category.as_str().contains(needle)
                || entry.instance_name.as_deref().is_some_and(|n| n.to_lowercase().contains(needle))
                || entry.world.as_deref().is_some_and(|w| w.to_lowercase().contains(needle));
            if !hit {
                return false;
            }
        }
        true
    }

    /// True if an entry matches every filter including `hide_noise`.
    pub fn matches(&self, entry: &LogEntry) -> bool {
        let needle = self.needle();
        (!self.hide_noise || !entry.noise) && self.matches_level(entry) && self.matches_scope(entry, needle.as_deref())
    }
}

/// One page of entries returned to the UI, ordered chronologically (oldest first).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogPage {
    pub entries: Vec<LogEntry>,
    pub has_more: bool,
    pub hidden_noise: usize,
    pub counts: LevelCounts,
    pub instances: Vec<InstanceRef>,
}

/// Always-on secret scrubber applied before any entry hits disk.
pub struct Redactor {
    secrets: RwLock<Vec<String>>,
    /// The player's home folder, which has their name in it.
    home: RwLock<Option<Regex>>,
    patterns: Vec<(Regex, &'static str)>,
}

impl Default for Redactor {
    fn default() -> Self {
        Self::new()
    }
}

impl Redactor {
    pub fn new() -> Self {
        let patterns = vec![
            (Regex::new(r"(?i)(--accessToken[=\s]+)[^\s]+").expect("regex"), "$1[redacted]"),
            (Regex::new(r"(?i)(--authAccessToken[=\s]+)[^\s]+").expect("regex"), "$1[redacted]"),
            // Who the player is to Microsoft and Xbox.
            (Regex::new(r"(?i)(--(?:clientId|xuid)[=\s]+)[^\s]+").expect("regex"), "$1[redacted]"),
            // Signed tokens, wherever they turn up.
            (Regex::new(r"\beyJ[\w-]{10,}\.[\w-]+\.[\w-]*").expect("regex"), "[redacted]"),
            (Regex::new(r"(?i)\btoken:[^\s,'\x22}\]]+").expect("regex"), "token:[redacted]"),
            (Regex::new(r"(?i)(authorization[:=]\s*(?:bearer\s+)?)[^\s,\x22';}]+").expect("regex"), "$1[redacted]"),
            (Regex::new(r"(?i)(x-api-key[:=]\s*)[^\s,\x22';}]+").expect("regex"), "$1[redacted]"),
            (Regex::new(r"\bWISP-[A-Z0-9]{4}(?:-[A-Z0-9]{4}){2,}\b").expect("regex"), "WISP-[redacted]"),
            (Regex::new(r"\bnsec1[0-9a-z]{20,}\b").expect("regex"), "nsec1[redacted]"),
        ];
        Self { secrets: RwLock::new(Vec::new()), home: RwLock::new(None), patterns }
    }

    /// Writes the home folder as `~` from now on, so a log sent to someone doesn't name its owner.
    pub fn set_home(&self, home: &Path) {
        let home = home.to_string_lossy();
        let home = home.trim_end_matches(['/', '\\']);
        if home.len() > 3
            && let Ok(regex) = Regex::new(&format!(r#"(?i){}([/\\\s"':;,)\]]|$)"#, regex::escape(home)))
            && let Ok(mut guard) = self.home.write()
        {
            *guard = Some(regex);
        }
    }

    /// Replaces the list of exact secret strings (API keys, seeds, tokens). Strings shorter than
    /// 6 characters are ignored so ordinary words are never mangled.
    pub fn set_secrets(&self, secrets: Vec<String>) {
        let mut cleaned: Vec<String> = secrets
            .into_iter()
            .map(|secret| secret.trim().to_string())
            .filter(|secret| secret.len() >= 6)
            .collect();
        cleaned.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
        cleaned.dedup();
        if let Ok(mut guard) = self.secrets.write() {
            *guard = cleaned;
        }
    }

    pub fn scrub(&self, text: &str) -> String {
        let mut out = text.to_string();
        if let Ok(secrets) = self.secrets.read() {
            for secret in secrets.iter() {
                if out.contains(secret.as_str()) {
                    out = out.replace(secret.as_str(), "[redacted]");
                }
            }
        }
        if let Ok(home) = self.home.read()
            && let Some(regex) = home.as_ref()
            && regex.is_match(&out)
        {
            out = regex.replace_all(&out, "~$1").into_owned();
        }
        for (regex, replacement) in &self.patterns {
            if regex.is_match(&out) {
                out = regex.replace_all(&out, *replacement).into_owned();
            }
        }
        out
    }

    fn scrub_value(&self, value: Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.scrub(&text)),
            Value::Array(items) => Value::Array(items.into_iter().map(|item| self.scrub_value(item)).collect()),
            Value::Object(map) => Value::Object(
                map.into_iter()
                    .map(|(key, val)| {
                        let lower = key.to_ascii_lowercase();
                        if matches!(lower.as_str(), "apikey" | "api_key" | "accesstoken" | "access_token" | "authorization" | "password" | "secret" | "token" | "seed" | "privkey") {
                            (key, Value::String("[redacted]".into()))
                        } else {
                            (key, self.scrub_value(val))
                        }
                    })
                    .collect(),
            ),
            other => other,
        }
    }
}

#[derive(Default)]
struct WriterState {
    date: String,
    part: u32,
    bytes: u64,
    writes_since_prune: u64,
    retention: RetentionConfig,
    /// The segment being written, kept open: a game prints thousands of lines.
    file: Option<File>,
    /// When the last id was given out, and how many that millisecond had.
    last_id: (i64, u32),
}

impl WriterState {
    /// Ids go up in the order entries are written, so a page can carry on from one exactly.
    fn next_id(&mut self, now: i64) -> String {
        self.last_id = if now > self.last_id.0 { (now, 0) } else { (self.last_id.0, self.last_id.1 + 1) };
        format!("{:011x}{:08x}", self.last_id.0.max(0), self.last_id.1)
    }
}

#[derive(Default)]
struct CachedFileStats {
    len: u64,
    modified_ms: i64,
    utc_offset_minutes: i32,
    per_day: BTreeMap<String, LogDay>,
}

/// Thread-safe daily JSONL log store.
pub struct AppLog {
    dir: PathBuf,
    writer: Mutex<WriterState>,
    redactor: Arc<Redactor>,
    stats_cache: Mutex<HashMap<String, CachedFileStats>>,
}

impl AppLog {
    pub fn new(dir: impl Into<PathBuf>, retention: RetentionConfig) -> Self {
        let dir = dir.into();
        let _ = fs::create_dir_all(&dir);
        let log = Self {
            dir,
            writer: Mutex::new(WriterState { retention, ..WriterState::default() }),
            redactor: Arc::new(Redactor::new()),
            stats_cache: Mutex::new(HashMap::new()),
        };
        let _ = log.prune_now(now_ms());
        log
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn redactor(&self) -> &Arc<Redactor> {
        &self.redactor
    }

    pub fn set_secrets(&self, secrets: Vec<String>) {
        self.redactor.set_secrets(secrets);
    }

    pub fn set_retention(&self, retention: RetentionConfig) {
        if let Ok(mut state) = self.writer.lock() {
            state.retention = retention;
        }
        let _ = self.prune_now(now_ms());
    }

    /// Redacts and appends one entry to the UTC day segment for `entry.at`. Returns the redacted
    /// entry so live UI subscribers never see unredacted text.
    pub fn record(&self, entry: LogEntry) -> std::io::Result<LogEntry> {
        let mut entry = entry.redacted(&self.redactor);
        let date = date_from_ms(entry.at);

        let mut should_prune = false;
        {
            let mut state = self.writer.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            entry.id = state.next_id(now_ms());
            let mut line = serde_json::to_string(&entry).map_err(std::io::Error::other)?;
            line.push('\n');
            let line_bytes = line.len() as u64;
            let max_part = state.retention.max_part_bytes;
            if state.date != date {
                let (part, bytes) = latest_segment(&self.dir, &date);
                state.date = date.clone();
                state.file = None;
                state.part = part;
                state.bytes = bytes;
            }
            if state.bytes > 0 && state.bytes + line_bytes > max_part {
                state.part += 1;
                state.file = None;
                state.bytes = 0;
                should_prune = true;
            }
            if state.file.is_none() {
                fs::create_dir_all(&self.dir)?;
                state.file = Some(OpenOptions::new().create(true).append(true).open(self.dir.join(segment_name(&state.date, state.part)))?);
            }
            let written = state.file.as_mut().map_or(Ok(()), |file| file.write_all(line.as_bytes()));
            if written.is_err() {
                state.file = None;
            }
            written?;
            state.bytes += line_bytes;
            state.writes_since_prune += 1;
            if state.writes_since_prune >= PRUNE_EVERY_WRITES {
                state.writes_since_prune = 0;
                should_prune = true;
            }
        }
        if should_prune {
            let _ = self.prune_now(entry.at);
        }
        Ok(entry)
    }

    /// Enforces retention days, per-day cap, and total disk cap.
    pub fn prune_now(&self, now_ms: i64) -> std::io::Result<()> {
        let retention = {
            let mut state = self.writer.lock().unwrap_or_else(|p| p.into_inner());
            // Opened again at the next entry, in case its file is one of those that go.
            state.file = None;
            state.retention
        };
        let mut segments = list_segments(&self.dir);
        if segments.is_empty() {
            return Ok(());
        }
        // Keep +1 day slack on the UTC cutoff so the oldest local day never gets cut in half.
        let oldest_keep_day = date_from_ms(now_ms - i64::from(retention.retention_days + 1) * MS_PER_DAY);
        let mut kept = Vec::with_capacity(segments.len());
        for seg in segments.drain(..) {
            if seg.date < oldest_keep_day {
                let _ = fs::remove_file(&seg.path);
            } else {
                kept.push(seg);
            }
        }
        // Per-day cap: drop oldest parts within any day over the limit.
        let mut by_day: BTreeMap<String, Vec<Segment>> = BTreeMap::new();
        for seg in kept {
            by_day.entry(seg.date.clone()).or_default().push(seg);
        }
        let mut survivors = Vec::new();
        for (_, mut day_segs) in by_day {
            day_segs.sort_by_key(|s| s.part);
            let mut day_bytes: u64 = day_segs.iter().map(|s| s.size).sum();
            let mut idx = 0;
            while day_bytes > retention.max_day_bytes && idx + 1 < day_segs.len() {
                let _ = fs::remove_file(&day_segs[idx].path);
                day_bytes = day_bytes.saturating_sub(day_segs[idx].size);
                idx += 1;
            }
            survivors.extend(day_segs.into_iter().skip(idx));
        }
        // Total cap: drop oldest segments across all days (keep the very newest segment).
        survivors.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.part.cmp(&b.part)));
        let mut total: u64 = survivors.iter().map(|s| s.size).sum();
        let mut idx = 0;
        while total > retention.max_total_bytes && idx + 1 < survivors.len() {
            let _ = fs::remove_file(&survivors[idx].path);
            total = total.saturating_sub(survivors[idx].size);
            idx += 1;
        }
        if let Ok(mut cache) = self.stats_cache.lock() {
            let alive: std::collections::HashSet<&str> = survivors[idx..].iter().map(|s| s.name.as_str()).collect();
            cache.retain(|name, _| alive.contains(name.as_str()));
        }
        Ok(())
    }

    /// Disk usage summary across `<data>/logs/app/`.
    pub fn usage(&self) -> LogUsage {
        let segments = list_segments(&self.dir);
        let mut days = std::collections::HashSet::new();
        let mut bytes = 0;
        for seg in &segments {
            bytes += seg.size;
            days.insert(seg.date.as_str());
        }
        LogUsage { bytes, files: segments.len(), days: days.len() }
    }

    /// Lists available local calendar days (newest first) with counts and warn/error totals.
    /// `utc_offset_minutes` is positive east of UTC (e.g. `+330` for UTC+05:30).
    pub fn list_days(&self, utc_offset_minutes: i32) -> Vec<LogDay> {
        let offset_ms = i64::from(utc_offset_minutes.clamp(-14 * 60, 14 * 60)) * 60_000;
        let segments = list_segments(&self.dir);
        let mut merged: BTreeMap<String, LogDay> = BTreeMap::new();
        let mut cache = self.stats_cache.lock().unwrap_or_else(|p| p.into_inner());
        for seg in segments {
            let fresh = cache.get(&seg.name).is_some_and(|entry| {
                entry.len == seg.size && entry.modified_ms == seg.modified_ms && entry.utc_offset_minutes == utc_offset_minutes
            });
            if !fresh {
                let mut per_day: BTreeMap<String, LogDay> = BTreeMap::new();
                if let Ok(file) = File::open(&seg.path) {
                    let reader = BufReader::new(file);
                    for line in reader.lines().map_while(Result::ok) {
                        if line.trim().is_empty() {
                            continue;
                        }
                        let line_bytes = line.len() as u64 + 1;
                        let Ok(entry) = serde_json::from_str::<LogEntry>(&line) else {
                            continue;
                        };
                        let local_date = date_from_ms(entry.at + offset_ms);
                        let bucket = per_day.entry(local_date.clone()).or_insert(LogDay {
                            date: local_date,
                            count: 0,
                            bytes: 0,
                            warn_count: 0,
                            error_count: 0,
                        });
                        bucket.count += 1;
                        bucket.bytes += line_bytes;
                        match entry.level {
                            LogLevel::Warn => bucket.warn_count += 1,
                            LogLevel::Error | LogLevel::Fatal => bucket.error_count += 1,
                            _ => {}
                        }
                    }
                }
                cache.insert(seg.name.clone(), CachedFileStats { len: seg.size, modified_ms: seg.modified_ms, utc_offset_minutes, per_day });
            }
            if let Some(stats) = cache.get(&seg.name) {
                for (date, day) in &stats.per_day {
                    let acc = merged.entry(date.clone()).or_insert(LogDay {
                        date: date.clone(),
                        count: 0,
                        bytes: 0,
                        warn_count: 0,
                        error_count: 0,
                    });
                    acc.count += day.count;
                    acc.bytes += day.bytes;
                    acc.warn_count += day.warn_count;
                    acc.error_count += day.error_count;
                }
            }
        }
        merged.into_values().rev().collect()
    }

    /// Queries entries matching `query`, returning the newest `limit` entries ordered oldest→newest.
    pub fn query(&self, query: &LogQuery) -> LogPage {
        let limit = query.limit.unwrap_or(DEFAULT_QUERY_LIMIT).clamp(1, MAX_QUERY_LIMIT);
        let needle = query.needle();
        let segments = self.segments_for_range(query.start_ms, query.end_ms);
        let mut collected: Vec<LogEntry> = Vec::with_capacity(limit.min(512));
        let mut has_more = false;
        let mut hidden_noise = 0usize;
        let mut counts = LevelCounts::default();
        let mut instances: BTreeMap<String, String> = BTreeMap::new();

        // Walk newest segment → oldest segment, and newest line → oldest line within each segment.
        for seg in segments.into_iter().rev() {
            let Ok(text) = fs::read_to_string(&seg.path) else {
                continue;
            };
            for line in text.lines().rev() {
                if line.trim().is_empty() {
                    continue;
                }
                let Ok(entry) = serde_json::from_str::<LogEntry>(line) else {
                    continue;
                };
                if query.end_ms.is_some_and(|end| entry.at >= end) {
                    continue;
                }
                if query.start_ms.is_some_and(|start| entry.at < start) {
                    continue;
                }
                if let (Some(id), Some(name)) = (&entry.instance_id, &entry.instance_name) {
                    instances.entry(id.clone()).or_insert_with(|| name.clone());
                }
                if !query.matches_scope(&entry, needle.as_deref()) {
                    continue;
                }
                if entry.noise && query.hide_noise {
                    hidden_noise += 1;
                    continue;
                }
                counts.add(entry.level);
                if !query.matches_level(&entry) || query.before_id.as_ref().is_some_and(|before| entry.id >= *before) {
                    continue;
                }
                if collected.len() < limit {
                    collected.push(entry);
                } else {
                    has_more = true;
                }
            }
        }
        collected.reverse();
        let instances = instances.into_iter().map(|(id, name)| InstanceRef { id, name }).collect();
        LogPage { entries: collected, has_more, hidden_noise, counts, instances }
    }

    /// Reads all entries matching `query` (chronological, oldest→newest) for exporting.
    pub fn export_entries(&self, query: &LogQuery) -> Vec<LogEntry> {
        let needle = query.needle();
        let mut out = Vec::new();
        for seg in self.segments_for_range(query.start_ms, query.end_ms) {
            let Ok(file) = File::open(&seg.path) else {
                continue;
            };
            for line in BufReader::new(file).lines().map_while(Result::ok) {
                if line.trim().is_empty() {
                    continue;
                }
                let Ok(entry) = serde_json::from_str::<LogEntry>(&line) else {
                    continue;
                };
                if (!query.hide_noise || !entry.noise) && query.matches_level(&entry) && query.matches_scope(&entry, needle.as_deref()) {
                    out.push(entry);
                }
            }
        }
        out.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(&b.id)));
        out
    }

    /// Formats entries as plain text for sharing or pasting into bug reports.
    pub fn format_text(entries: &[LogEntry], header: &str) -> String {
        let mut out = String::new();
        if !header.is_empty() {
            out.push_str(header);
            out.push('\n');
            out.push_str(&"-".repeat(header.len().min(72)));
            out.push('\n');
        }
        for entry in entries {
            let iso = iso_utc_from_ms(entry.at);
            let level = format!("{:<5}", entry.level.as_str().to_ascii_uppercase());
            let mut tags = format!("[{}]", entry.category.as_str());
            if let Some(inst) = entry.instance_name.as_deref().or(entry.instance_id.as_deref()) {
                tags.push_str(&format!(" [{inst}]"));
            }
            if let Some(world) = &entry.world {
                tags.push_str(&format!(" [world:{world}]"));
            }
            if entry.noise {
                tags.push_str(" [noise]");
            }
            out.push_str(&format!("{iso} {level} {tags} {}\n", entry.summary));
            if let Some(detail) = &entry.detail
                && detail != &entry.summary
            {
                for line in detail.lines() {
                    out.push_str("    ");
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
        out
    }

    /// Formats entries as JSONL (one JSON object per line).
    pub fn format_jsonl(entries: &[LogEntry]) -> String {
        let mut out = String::new();
        for entry in entries {
            if let Ok(line) = serde_json::to_string(entry) {
                out.push_str(&line);
                out.push('\n');
            }
        }
        out
    }

    /// Deletes all logs, or only entries falling inside `[start_ms, end_ms)`.
    pub fn clear(&self, start_ms: Option<i64>, end_ms: Option<i64>) -> std::io::Result<u64> {
        let mut state = self.writer.lock().unwrap_or_else(|p| p.into_inner());
        state.file = None;
        let mut freed = 0u64;
        if start_ms.is_none() && end_ms.is_none() {
            for seg in list_segments(&self.dir) {
                freed += seg.size;
                let _ = fs::remove_file(&seg.path);
            }
            state.date.clear();
            state.part = 0;
            state.bytes = 0;
        } else {
            // Rewrite only segments overlapping the cleared range.
            let segments = self.segments_for_range(start_ms, end_ms);
            for seg in segments {
                let Ok(text) = fs::read_to_string(&seg.path) else {
                    continue;
                };
                let mut kept = String::new();
                for line in text.lines() {
                    if line.trim().is_empty() {
                        continue;
                    }
                    let drop_line = serde_json::from_str::<LogEntry>(line).is_ok_and(|entry| {
                        start_ms.is_none_or(|start| entry.at >= start) && end_ms.is_none_or(|end| entry.at < end)
                    });
                    if !drop_line {
                        kept.push_str(line);
                        kept.push('\n');
                    }
                }
                if kept.is_empty() {
                    freed += seg.size;
                    let _ = fs::remove_file(&seg.path);
                    if state.date == seg.date && state.part == seg.part {
                        state.date.clear();
                        state.bytes = 0;
                    }
                } else if (kept.len() as u64) != seg.size {
                    let temp = seg.path.with_extension("jsonl.tmp");
                    fs::write(&temp, &kept)?;
                    fs::rename(temp, &seg.path)?;
                    freed += seg.size.saturating_sub(kept.len() as u64);
                    if state.date == seg.date && state.part == seg.part {
                        state.bytes = kept.len() as u64;
                    }
                }
            }
        }
        if let Ok(mut cache) = self.stats_cache.lock() {
            cache.clear();
        }
        Ok(freed)
    }

    fn segments_for_range(&self, start_ms: Option<i64>, end_ms: Option<i64>) -> Vec<Segment> {
        let min_date = start_ms.map(date_from_ms);
        let max_date = end_ms.map(|end| date_from_ms(end.saturating_sub(1)));
        let mut segments: Vec<Segment> = list_segments(&self.dir)
            .into_iter()
            .filter(|seg| {
                min_date.as_ref().is_none_or(|min| &seg.date >= min)
                    && max_date.as_ref().is_none_or(|max| &seg.date <= max)
            })
            .collect();
        segments.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.part.cmp(&b.part)));
        segments
    }
}

struct Segment {
    name: String,
    path: PathBuf,
    date: String,
    part: u32,
    size: u64,
    modified_ms: i64,
}

fn segment_name(date: &str, part: u32) -> String {
    format!("{date}.{part:03}.jsonl")
}

fn parse_segment_name(name: &str) -> Option<(String, u32)> {
    let stem = name.strip_suffix(".jsonl")?;
    let (date, part) = stem.split_once('.')?;
    if date.len() != 10
        || date.as_bytes()[4] != b'-'
        || date.as_bytes()[7] != b'-'
        || !date.bytes().enumerate().all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return None;
    }
    let part = part.parse::<u32>().ok()?;
    Some((date.to_string(), part))
}

fn list_segments(dir: &Path) -> Vec<Segment> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((date, part)) = parse_segment_name(&name) else {
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64);
        out.push(Segment { name, path: entry.path(), date, part, size: meta.len(), modified_ms });
    }
    out
}

fn latest_segment(dir: &Path, date: &str) -> (u32, u64) {
    list_segments(dir)
        .into_iter()
        .filter(|seg| seg.date == date)
        .max_by_key(|seg| seg.part)
        .map_or((0, 0), |seg| (seg.part, seg.size))
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn truncate_utf8(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut cut = max_bytes;
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}…", &text[..cut])
}

/// Converts Unix days since 1970-01-01 to `(year, month, day)` using Howard Hinnant's civil
/// calendar algorithm (no external date crate needed).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}

/// Formats Unix milliseconds as UTC `YYYY-MM-DD`.
pub fn date_from_ms(ms: i64) -> String {
    let days = ms.div_euclid(MS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Formats Unix milliseconds as UTC ISO-8601 `YYYY-MM-DDTHH:MM:SS.mmmZ`.
pub fn iso_utc_from_ms(ms: i64) -> String {
    let days = ms.div_euclid(MS_PER_DAY);
    let rem = ms.rem_euclid(MS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    let hour = rem / 3_600_000;
    let min = (rem % 3_600_000) / 60_000;
    let sec = (rem % 60_000) / 1000;
    let millis = rem % 1000;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}.{millis:03}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisp-applog-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn converts_unix_ms_to_dates_and_iso_timestamps() {
        assert_eq!(date_from_ms(0), "1970-01-01");
        assert_eq!(iso_utc_from_ms(0), "1970-01-01T00:00:00.000Z");
        // 2024-02-29T23:59:59.500Z (leap day)
        let leap = 1_709_251_199_500_i64;
        assert_eq!(date_from_ms(leap), "2024-02-29");
        assert_eq!(iso_utc_from_ms(leap), "2024-02-29T23:59:59.500Z");
        assert_eq!(date_from_ms(leap + 500), "2024-03-01");
        // Negative timestamp boundary
        assert_eq!(date_from_ms(-1), "1969-12-31");
    }

    #[test]
    fn redacts_secrets_tokens_and_codes() {
        let redactor = Redactor::new();
        redactor.set_secrets(vec!["super-secret-cf-key".into(), "short".into()]);
        let scrubbed = redactor.scrub(
            "key=super-secret-cf-key --accessToken abc123 token:xyz:uuid Authorization: Bearer mytok x-api-key: k123456 WISP-ABCD-EF12-3456-7890 nsec1qqqqqqqqqqqqqqqqqqqqqqqqqqq short word",
        );
        assert!(!scrubbed.contains("super-secret-cf-key"));
        assert!(!scrubbed.contains("abc123"));
        assert!(!scrubbed.contains("xyz:uuid"));
        assert!(!scrubbed.contains("mytok"));
        assert!(!scrubbed.contains("k123456"));
        assert!(!scrubbed.contains("ABCD-EF12"));
        assert!(!scrubbed.contains("nsec1qqq"));
        assert!(scrubbed.contains("short word"));

        let value = redactor.scrub_value(serde_json::json!({
            "apiKey": "hidden",
            "note": "using super-secret-cf-key"
        }));
        assert_eq!(value["apiKey"], "[redacted]");
        assert_eq!(value["note"], "using [redacted]");
    }

    #[test]
    fn records_filters_by_verbosity_noise_search_and_local_day() {
        let dir = temp_dir("query");
        let log = AppLog::new(&dir, RetentionConfig::default());
        // 2026-12-22T20:00:00Z = 2026-12-23T01:30:00+05:30 (IST!)
        let utc_dec22_late = 1_797_969_600_000_i64;
        // 2026-12-22T10:00:00Z = 2026-12-22T15:30:00+05:30
        let utc_dec22_mid = utc_dec22_late - 10 * 3_600_000;

        log.record(LogEntry::new(utc_dec22_mid, LogLevel::Info, Category::Startup, "main", "Wisp started")).unwrap();
        log.record(LogEntry::new(utc_dec22_mid + 1000, LogLevel::Info, Category::Updates, "updates", "Checked updates (none)").noise(true)).unwrap();
        log.record(LogEntry::new(utc_dec22_mid + 2000, LogLevel::Debug, Category::Sync, "sync", "Planned 3 files").tier(Verbosity::Detailed)).unwrap();
        log.record(LogEntry::new(utc_dec22_late, LogLevel::Trace, Category::Minecraft, "mc", "Raw tick line").tier(Verbosity::Extreme).instance(Some("i1"), Some("Fabric"))).unwrap();
        log.record(LogEntry::new(utc_dec22_late + 1000, LogLevel::Error, Category::Launch, "launch", "Crash detected").instance(Some("i1"), Some("Fabric"))).unwrap();

        // IST (+330) splits those 5 entries across 2026-12-22 and 2026-12-23!
        let days = log.list_days(330);
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].date, "2026-12-23");
        assert_eq!(days[0].count, 2);
        assert_eq!(days[0].error_count, 1);
        assert_eq!(days[1].date, "2026-12-22");
        assert_eq!(days[1].count, 3);

        // Default + hide_noise hides updates noise, detailed sync, and extreme trace.
        let page = log.query(&LogQuery { verbosity: Verbosity::Default, hide_noise: true, ..Default::default() });
        assert_eq!(page.entries.len(), 2);
        assert_eq!(page.hidden_noise, 1);
        assert_eq!(page.entries[0].summary, "Wisp started");
        assert_eq!(page.entries[1].summary, "Crash detected");

        // Quiet only shows Error/Fatal.
        let quiet = log.query(&LogQuery { verbosity: Verbosity::Quiet, ..Default::default() });
        assert_eq!(quiet.entries.len(), 1);

        // Extreme shows everything.
        let extreme = log.query(&LogQuery { verbosity: Verbosity::Extreme, hide_noise: false, ..Default::default() });
        assert_eq!(extreme.entries.len(), 5);
        assert_eq!(extreme.instances, vec![InstanceRef { id: "i1".into(), name: "Fabric".into() }]);

        // Search and export.
        let filtered = log.export_entries(&LogQuery { verbosity: Verbosity::Extreme, search: Some("tick".into()), ..Default::default() });
        assert_eq!(filtered.len(), 1);
        let text = AppLog::format_text(&filtered, "Wisp log");
        assert!(text.contains("Raw tick line"));
        let jsonl = AppLog::format_jsonl(&filtered);
        assert!(jsonl.contains("\"raw tick line\"") || jsonl.contains("Raw tick line"));

        // Clear range removes only the late entries.
        log.clear(Some(utc_dec22_late), Some(utc_dec22_late + 5000)).unwrap();
        assert_eq!(log.query(&LogQuery { verbosity: Verbosity::Extreme, ..Default::default() }).entries.len(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotates_and_prunes_by_age_and_total_cap() {
        let dir = temp_dir("retention");
        let cfg = RetentionConfig { retention_days: 2, max_total_bytes: 1500, max_day_bytes: 1500, max_part_bytes: 400 };
        let log = AppLog::new(&dir, cfg);
        let now = 1_797_969_600_000_i64;
        // Write one entry from 10 days ago — pruned immediately.
        log.record(LogEntry::new(now - 10 * MS_PER_DAY, LogLevel::Info, Category::System, "old", "ancient entry")).unwrap();
        for i in 0..20 {
            log.record(LogEntry::new(now + i * 1000, LogLevel::Info, Category::Minecraft, "mc", &format!("entry {i} {}", "x".repeat(120)))).unwrap();
        }
        log.prune_now(now + 20_000).unwrap();
        let remaining = log.query(&LogQuery { verbosity: Verbosity::Extreme, ..Default::default() });
        assert!(!remaining.entries.iter().any(|entry| entry.summary == "ancient entry"));
        assert!(log.usage().bytes <= cfg.max_total_bytes + cfg.max_part_bytes);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_segment_names_strictly() {
        assert_eq!(parse_segment_name("2026-12-22.000.jsonl"), Some(("2026-12-22".into(), 0)));
        assert_eq!(parse_segment_name("2026-12-22.012.jsonl"), Some(("2026-12-22".into(), 12)));
        assert_eq!(parse_segment_name("connections.log"), None);
        assert_eq!(parse_segment_name("../2026-12-22.000.jsonl"), None);
    }

    #[test]
    fn earlier_pages_carry_on_exactly_even_when_lines_share_a_moment() {
        let dir = temp_dir("pages");
        let log = AppLog::new(&dir, RetentionConfig::default());
        let at = now_ms();
        for n in 0..250 {
            // A burst in one millisecond, with now and then one noted late, as the window's are.
            let at = if n % 7 == 0 { at - 400 } else { at };
            log.record(LogEntry::new(at, LogLevel::Info, Category::Minecraft, "test", &format!("line {n}"))).unwrap();
        }
        let mut query = LogQuery { limit: Some(40), ..Default::default() };
        let mut seen = Vec::new();
        loop {
            let page = log.query(&query);
            query.before_id = page.entries.first().map(|entry| entry.id.clone());
            seen.splice(0..0, page.entries.into_iter().map(|entry| entry.summary));
            if !page.has_more {
                break;
            }
        }
        assert_eq!(seen, (0..250).map(|n| format!("line {n}")).collect::<Vec<_>>());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn counts_every_level_whichever_are_shown() {
        let dir = temp_dir("levels");
        let log = AppLog::new(&dir, RetentionConfig::default());
        for level in [LogLevel::Info, LogLevel::Info, LogLevel::Warn, LogLevel::Error] {
            log.record(LogEntry::new(now_ms(), level, Category::System, "test", "something")).unwrap();
        }
        let page = log.query(&LogQuery { levels: vec![LogLevel::Error], ..Default::default() });
        assert_eq!((page.entries.len(), page.counts.info, page.counts.warn, page.counts.error), (1, 2, 1, 1));
        assert_eq!(log.export_entries(&LogQuery { levels: vec![LogLevel::Error], ..Default::default() }).len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn keeps_writing_after_clearing_and_leaves_out_who_the_player_is() {
        let dir = temp_dir("clear");
        let log = AppLog::new(&dir, RetentionConfig::default());
        log.redactor().set_home(Path::new("/Users/someone"));
        let note = |text: &str| log.record(LogEntry::new(now_ms(), LogLevel::Info, Category::System, "test", text)).unwrap().summary;
        assert_eq!(note("Java: /Users/someone/Library/java, not /Users/someone2/x"), "Java: ~/Library/java, not /Users/someone2/x");
        assert_eq!(note("--clientId abc --xuid 2535 --width 854"), "--clientId [redacted] --xuid [redacted] --width 854");
        assert_eq!(note("got eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiIxIn0.c2ln back"), "got [redacted] back");
        log.clear(None, None).unwrap();
        note("after");
        let page = log.query(&LogQuery::default());
        assert_eq!(page.entries.iter().map(|entry| entry.summary.as_str()).collect::<Vec<_>>(), ["after"]);
        let _ = fs::remove_dir_all(dir);
    }
}

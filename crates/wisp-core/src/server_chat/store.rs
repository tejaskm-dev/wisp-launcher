//! Server chat kept on this computer: `server-chats.json` (each conversation's name, read mark and
//! settings) beside a `server-chat` folder with one file of lines per conversation, appended to as
//! people talk.

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::rules::Players;
use super::{Kept, Place};
use crate::social::Delivery;

/// How many lines a conversation keeps.
pub const KEPT: usize = 500;
const ENTRIES: &str = "server-chats.json";
const LINES_DIR: &str = "server-chat";

impl Kept {
    /// A line of ours the host has said, later than this one (both times are the host's).
    fn is_ours_later_than(&self, other: &Kept) -> bool {
        self.mine && self.delivery.is_none() && self.line.wisp && self.line.sent_as.is_some() && self.line.at > other.line.at
    }
}

/// What's kept about a conversation besides its lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Entry {
    /// The server's name, as last known.
    pub name: String,
    /// The last line read (its id). Lines after it that aren't ours are unread.
    pub read_to: Option<String>,
    /// Its messages don't alert.
    pub muted: bool,
    /// Taken off the list by the player; comes back when someone speaks.
    pub hidden: bool,
    /// When it was last played on or heard from.
    pub seen: i64,
    // Servers this Wisp hosts:
    /// Friends on it may follow its chat from their own Wisp.
    /// Until the host decides: on, except where plugins make channels Wisp can't always tell
    /// from public chat.
    #[serde(default)]
    pub shared: Option<bool>,
    /// Since when: what's said while it's off stays here.
    pub shared_since: i64,
    /// Players who may not speak from Wisp here.
    pub silenced: Vec<String>,
    /// The friends among them, with that name: another name doesn't get them past it.
    pub silenced_friends: Vec<(String, String)>,
    /// Which player each friend is here.
    pub players: Players,
}

impl Default for Entry {
    fn default() -> Self {
        Self { name: String::new(), read_to: None, muted: false, hidden: false, seen: 0, shared: None, shared_since: 0, silenced: Vec::new(), silenced_friends: Vec::new(), players: Players::default() }
    }
}

/// A record of a deleted line. The others in a line file are the lines themselves, one JSON object
/// each, new or changed (the later one counts).
#[derive(Deserialize, Serialize)]
struct Gone {
    gone: String,
}

/// A conversation's lines, and how its file stands.
#[derive(Debug, Default)]
struct Lines {
    kept: Vec<Kept>,
    /// How many records the file holds.
    records: usize,
    /// The file has to be written anew: something in it can't be put right by adding to it.
    rewrite: bool,
}

impl Lines {
    fn read(path: &Path) -> Self {
        let Ok(bytes) = std::fs::read(path) else {
            return Self::default();
        };
        // Wisp was closed halfway through a line: what's added next mustn't end up on it.
        let mut lines = Self { rewrite: bytes.last().is_some_and(|last| *last != b'\n'), ..Self::default() };
        for record in bytes.split(|byte| *byte == b'\n').filter(|record| !record.is_empty()) {
            if let Ok(kept) = serde_json::from_slice::<Kept>(record) {
                lines.replay(kept);
            } else if let Ok(Gone { gone }) = serde_json::from_slice(record) {
                lines.kept.retain(|kept| kept.line.id != gone);
            } else {
                lines.rewrite = true;
                continue;
            }
            lines.records += 1;
        }
        if lines.records == 0 && !bytes.is_empty() {
            set_aside(path);
        }
        for kept in lines.kept.iter_mut().filter(|kept| kept.delivery == Some(Delivery::Sending)) {
            kept.delivery = Some(Delivery::Failed);
            kept.problem = Some("Wisp closed before the host answered, so it may not have been said.".into());
        }
        lines
    }

    /// Takes a record from the file the way it was meant when it was written.
    fn replay(&mut self, kept: Kept) {
        match self.position(&kept.line.id).or_else(|| self.sent(&kept)) {
            Some(index) => self.kept[index] = kept,
            None => {
                self.kept.push(kept);
                self.trim();
            }
        }
    }

    fn position(&self, id: &str) -> Option<usize> {
        self.kept.iter().rposition(|kept| kept.line.id == id)
    }

    /// The message of ours this is, coming back from the host. Only one that's still on its way (or
    /// thought not to have gone) can be: everyone on a server sees the ids of lines, and someone
    /// could send theirs under one of ours.
    fn sent(&self, back: &Kept) -> Option<usize> {
        let sent_as = back.line.sent_as.as_deref()?;
        self.kept.iter().rposition(|kept| {
            let ours = kept.mine && kept.delivery.is_some() && kept.line.id == sent_as;
            ours && (back.mine || kept.line.player.is_empty() || kept.line.player.eq_ignore_ascii_case(&back.line.player))
        })
    }

    fn trim(&mut self) {
        let extra = self.kept.len().saturating_sub(KEPT);
        self.kept.drain(..extra);
    }

    /// Adds records to the file, or writes it anew when that's due.
    fn save(&mut self, path: &Path, records: &[String]) {
        self.records += records.len();
        if !self.rewrite && self.records <= 2 * KEPT && append(path, records).is_ok() {
            return;
        }
        let whole = self.kept.iter().filter_map(|kept| serde_json::to_string(kept).ok()).map(|record| record + "\n").collect::<String>();
        // When this fails too (a full disk), the next change tries again.
        self.rewrite = write_whole(path, whole.as_bytes()).is_err();
        self.records = self.kept.len();
    }
}

fn record(record: &impl Serialize) -> Vec<String> {
    serde_json::to_string(record).into_iter().collect()
}

fn append(path: &Path, records: &[String]) -> std::io::Result<()> {
    if records.is_empty() {
        return Ok(());
    }
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = match options.open(path) {
        Ok(file) => file,
        Err(_) => {
            // The first line of the first conversation.
            std::fs::create_dir_all(path.parent().unwrap_or(path))?;
            options.open(path)?
        }
    };
    file.write_all((records.join("\n") + "\n").as_bytes())
}

/// Writes a file atomically, readable only by this user.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    std::fs::write(&temp, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(temp, path)
}

/// Moves a file that can't be read out of the way, so saving doesn't write over it.
fn set_aside(path: &Path) {
    let mut aside = path.as_os_str().to_owned();
    aside.push(".damaged");
    let _ = std::fs::rename(path, aside);
}

/// A conversation's file. Its key holds colons and whatever a server list can hold as an address,
/// and some file systems don't tell capitals from small letters, so the name is a hash of it.
fn file_name(conversation: &str) -> String {
    let kind = match Place::parse(conversation) {
        Some(Place::Own(_)) => "own",
        Some(Place::Friend { .. }) => "friend",
        Some(Place::Address(_)) => "address",
        None => "other",
    };
    let hash = Sha256::digest(conversation.as_bytes());
    format!("{kind}-{}.jsonl", crate::launch::hex(&hash[..16]))
}

/// Every server conversation on this computer. Conversations are named by their key ([`super::Place::key`]).
#[derive(Debug, Default)]
pub struct ServerChats {
    dir: PathBuf,
    entries: BTreeMap<String, Entry>,
    /// Lines read so far: a conversation's come in the first time they're needed.
    lines: HashMap<String, Lines>,
}

impl ServerChats {
    /// Opens the store in `dir` (made when first needed). Damaged files are set aside, never fatal.
    pub fn open(dir: impl Into<PathBuf>) -> Self {
        let mut chats = Self { dir: dir.into(), ..Self::default() };
        let path = chats.dir.join(ENTRIES);
        let Ok(bytes) = std::fs::read(&path) else {
            return chats;
        };
        // One at a time, so a damaged entry doesn't take the others with it.
        let entries: Option<BTreeMap<String, serde_json::Value>> = serde_json::from_slice(&bytes).ok();
        let found = entries.as_ref().map(BTreeMap::len);
        chats.entries = entries.into_iter().flatten().filter_map(|(conversation, entry)| Some((conversation, serde_json::from_value(entry).ok()?))).collect();
        if found != Some(chats.entries.len()) {
            set_aside(&path);
            chats.save_entries();
        }
        chats
    }

    fn save_entries(&self) {
        if let Ok(json) = serde_json::to_vec_pretty(&self.entries) {
            let _ = write_whole(&self.dir.join(ENTRIES), &json);
        }
    }

    fn path_of(&self, conversation: &str) -> PathBuf {
        self.dir.join(LINES_DIR).join(file_name(conversation))
    }

    /// A conversation's lines, read from its file the first time.
    fn loaded(&mut self, conversation: &str) -> &mut Lines {
        let path = self.path_of(conversation);
        self.lines.entry(conversation.to_string()).or_insert_with(|| Lines::read(&path))
    }

    pub fn entries(&self) -> &BTreeMap<String, Entry> {
        &self.entries
    }

    pub fn entry(&self, conversation: &str) -> Option<&Entry> {
        self.entries.get(conversation)
    }

    /// Changes a conversation's entry (made if missing) and saves it.
    pub fn edit<T>(&mut self, conversation: &str, change: impl FnOnce(&mut Entry) -> T) -> T {
        let before = self.entries.get(conversation).cloned();
        let entry = self.entries.entry(conversation.to_string()).or_default();
        let result = change(entry);
        if before.as_ref() != Some(entry) {
            self.save_entries();
        }
        result
    }

    /// A conversation's lines, oldest first.
    pub fn lines(&mut self, conversation: &str) -> &[Kept] {
        &self.loaded(conversation).kept
    }

    /// Adds lines, in the order given; one whose id is already there is left alone, and one that
    /// is ours coming back (`sent_as` is a line we sent) takes that line's place. How many were new
    /// (not counting ours coming back). A line that isn't said to be ours (`mine`) only takes our
    /// line's place when it's from the same player.
    pub fn add(&mut self, conversation: &str, lines: Vec<Kept>) -> usize {
        if lines.is_empty() {
            return 0;
        }
        let path = self.path_of(conversation);
        let read_to = self.entries.get(conversation).and_then(|entry| entry.read_to.clone());
        let mut read_to_now = None;
        let stored = self.loaded(conversation);
        let end = stored.kept.len();
        let mut records = Vec::new();
        let mut new = 0;
        // Lines that were missing (their batch got lost, and comes again) go in before the ones
        // already here that came after them. So the last line first, each before the one after it.
        let mut before = end;
        for (index, kept) in lines.iter().enumerate().rev() {
            if lines[..index].iter().any(|earlier| earlier.line.id == kept.line.id) {
                continue;
            }
            if let Some(known) = stored.position(&kept.line.id) {
                before = known;
            } else if let Some(sent) = stored.sent(kept) {
                let kept = Kept { line: kept.line.clone(), mine: true, delivery: None, problem: None };
                if read_to.as_ref() == Some(&stored.kept[sent].line.id) {
                    read_to_now = Some(kept.line.id.clone());
                }
                records.extend(record(&kept));
                // What was said before it but told while it was on its way goes above it.
                let after = stored.kept[sent + 1..].iter().take_while(|next| next.delivery.is_none() && next.line.at < kept.line.at).count();
                stored.kept[sent] = kept;
                stored.kept[sent..=sent + after].rotate_left(1);
                stored.rewrite |= after > 0;
                before = sent + after;
            } else {
                // The answer to ours can come before the lines said just ahead of it.
                while before > 0 && stored.kept[before - 1].is_ours_later_than(kept) {
                    before -= 1;
                }
                // Adding to the file only puts lines at the end.
                stored.rewrite |= before < end;
                records.extend(record(kept));
                stored.kept.insert(before, kept.clone());
                new += 1;
            }
        }
        if !records.is_empty() {
            records.reverse();
            stored.trim();
            stored.save(&path, &records);
        }
        if read_to_now.is_some() || !self.entries.contains_key(conversation) {
            self.edit(conversation, |entry| entry.read_to = read_to_now.or(entry.read_to.take()));
        }
        new
    }

    /// Changes one line (its delivery). False when it's gone.
    pub fn change(&mut self, conversation: &str, id: &str, change: impl FnOnce(&mut Kept)) -> bool {
        let path = self.path_of(conversation);
        let stored = self.loaded(conversation);
        let Some(index) = stored.position(id) else {
            return false;
        };
        let before = stored.kept[index].clone();
        change(&mut stored.kept[index]);
        if stored.kept[index] != before {
            // Under another id it would be a new line.
            stored.rewrite |= stored.kept[index].line.id != before.line.id;
            let records = record(&stored.kept[index]);
            stored.save(&path, &records);
        }
        true
    }

    pub fn delete(&mut self, conversation: &str, id: &str) -> bool {
        let path = self.path_of(conversation);
        let stored = self.loaded(conversation);
        let Some(index) = stored.position(id) else {
            return false;
        };
        stored.kept.remove(index);
        let previous = index.checked_sub(1).map(|index| stored.kept[index].line.id.clone());
        stored.save(&path, &record(&Gone { gone: id.to_string() }));
        if self.entries.get(conversation).is_some_and(|entry| entry.read_to.as_deref() == Some(id)) {
            self.edit(conversation, |entry| entry.read_to = previous);
        }
        true
    }

    /// The line a player said from Wisp under this id of their own, if it's already in: their Wisp
    /// sends it again when the answer got lost, and it mustn't be said twice.
    pub fn said(&mut self, conversation: &str, player: &str, sent_as: &str) -> Option<&Kept> {
        self.loaded(conversation).kept.iter().rev().find(|kept| kept.line.sent_as.as_deref() == Some(sent_as) && kept.line.player.eq_ignore_ascii_case(player))
    }

    /// How many lines came since it was last read, ours aside. When the last line read isn't kept
    /// anymore, everything that is came after it.
    pub fn unread(&mut self, conversation: &str) -> usize {
        let read_to = self.entries.get(conversation).and_then(|entry| entry.read_to.clone());
        let stored = self.loaded(conversation);
        let from = read_to.and_then(|id| stored.position(&id)).map_or(0, |index| index + 1);
        stored.kept[from..].iter().filter(|kept| !kept.mine).count()
    }

    /// Marks everything there as read. True when something wasn't.
    pub fn mark_read(&mut self, conversation: &str) -> bool {
        let unread = self.unread(conversation) > 0;
        let last = self.lines(conversation).last().map(|kept| kept.line.id.clone());
        // Only when it changes what counts as unread: with the chat open this comes with every line.
        if unread {
            self.edit(conversation, |entry| entry.read_to = last);
        }
        unread
    }

    /// Deletes a conversation: its lines and what's kept about it.
    pub fn forget(&mut self, conversation: &str) {
        self.lines.remove(conversation);
        let path = self.path_of(conversation);
        for extra in ["", ".tmp", ".damaged"] {
            let mut path = path.as_os_str().to_owned();
            path.push(extra);
            let _ = std::fs::remove_file(path);
        }
        if self.entries.remove(conversation).is_some() {
            self.save_entries();
        }
    }
}

/// Whether a message names a player, as a word of its own and whatever the case ("alex, over here").
pub fn mentions(text: &str, player: &str) -> bool {
    let (text, player) = (text.to_lowercase(), player.trim().to_lowercase());
    let part_of_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    !player.is_empty() && text.match_indices(&player).any(|(at, found)| !part_of_word(text[..at].chars().next_back()) && !part_of_word(text[at + found.len()..].chars().next()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server_chat::ChatLine;

    const PLACE: &str = "server:friend:npub1host:cozy-isles";

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisp-server-chat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn theirs(id: &str) -> Kept {
        Kept { line: ChatLine { id: id.into(), player: "Bob".into(), text: format!("text of {id}"), at: 5, action: false, wisp: false, sent_as: None }, mine: false, delivery: None, problem: None }
    }

    /// One of ours, on its way to the host.
    fn sending(id: &str) -> Kept {
        let kept = theirs(id);
        Kept { line: ChatLine { player: "Alex".into(), wisp: true, ..kept.line }, mine: true, delivery: Some(Delivery::Sending), ..kept }
    }

    /// A line said from Wisp under the sender's own id, as the host passes it on.
    fn passed_on(id: &str, player: &str, sent_as: &str) -> Kept {
        let kept = theirs(id);
        Kept { line: ChatLine { player: player.into(), wisp: true, sent_as: Some(sent_as.into()), ..kept.line }, ..kept }
    }

    fn ids(chats: &mut ServerChats) -> Vec<String> {
        chats.lines(PLACE).iter().map(|kept| kept.line.id.clone()).collect()
    }

    fn file(dir: &Path) -> PathBuf {
        dir.join(LINES_DIR).join(file_name(PLACE))
    }

    fn records(dir: &Path) -> usize {
        std::fs::read_to_string(file(dir)).unwrap().lines().count()
    }

    /// What's in memory is what's read back from the files.
    fn same_after_restart(dir: &Path, chats: &mut ServerChats) {
        let mut again = ServerChats::open(dir);
        assert_eq!(again.entries(), chats.entries());
        assert_eq!(again.lines(PLACE), chats.lines(PLACE));
        assert_eq!(again.unread(PLACE), chats.unread(PLACE));
    }

    #[test]
    fn lines_are_added_once_in_order_and_survive_a_restart() {
        let dir = temp("order");
        let mut chats = ServerChats::open(&dir);
        assert!(chats.lines(PLACE).is_empty() && !dir.exists(), "nothing is made by looking");
        assert_eq!(chats.add(PLACE, vec![theirs("a"), theirs("b")]), 2);
        // Known ones are left alone, whatever they say now.
        let changed = Kept { line: ChatLine { text: "something else".into(), ..theirs("a").line }, ..theirs("a") };
        assert_eq!(chats.add(PLACE, vec![changed, theirs("b"), theirs("c"), theirs("c")]), 1);
        assert_eq!(chats.lines(PLACE)[0].line.text, "text of a");
        // A host's clock says nothing about order.
        let mut early = theirs("d");
        early.line.at = 1;
        chats.add(PLACE, vec![early]);
        assert_eq!(ids(&mut chats), ["a", "b", "c", "d"]);
        assert_eq!(records(&dir), 4, "added to, not written anew");
        assert!(chats.entry(PLACE).is_some(), "it's on the list from its first line");
        same_after_restart(&dir, &mut chats);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_lost_batch_that_comes_again_goes_where_it_belongs() {
        let dir = temp("lost");
        let mut chats = ServerChats::open(&dir);
        chats.add(PLACE, vec![theirs("a"), theirs("e")]);
        assert_eq!(chats.add(PLACE, vec![theirs("b"), theirs("c"), theirs("e"), theirs("f")]), 3);
        assert_eq!(ids(&mut chats), ["a", "b", "c", "e", "f"]);
        same_after_restart(&dir, &mut chats);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ours_takes_its_place_when_it_comes_back() {
        let dir = temp("ours");
        let mut chats = ServerChats::open(&dir);
        chats.add(PLACE, vec![theirs("a"), sending("w1"), sending("w2")]);
        // Said before ours reached the host, but only told now: it goes before ours.
        assert_eq!(chats.add(PLACE, vec![theirs("b"), passed_on("h1", "alex", "w1"), theirs("c")]), 2);
        assert_eq!(ids(&mut chats), ["a", "b", "h1", "w2", "c"]);
        let ours = chats.lines(PLACE)[2].clone();
        assert_eq!((ours.mine, ours.delivery, ours.problem), (true, None, None));
        // The same line again, as a batch and as the answer to what was sent.
        assert_eq!(chats.add(PLACE, vec![passed_on("h1", "Alex", "w1")]), 0);
        // One that was thought not to have gone did after all. The host knows us by another name.
        chats.change(PLACE, "w2", |kept| kept.delivery = Some(Delivery::Failed));
        assert_eq!(chats.add(PLACE, vec![Kept { mine: true, ..passed_on("h2", "Alexandra", "w2") }]), 0);
        assert_eq!(ids(&mut chats), ["a", "b", "h1", "h2", "c"]);
        same_after_restart(&dir, &mut chats);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_was_said_before_ours_goes_above_it_even_when_told_later() {
        let dir = temp("before-ours");
        let mut chats = ServerChats::open(&dir);
        let at = |mut kept: Kept, at: i64| {
            kept.line.at = at as _;
            kept
        };
        chats.add(PLACE, vec![at(theirs("a"), 1), at(sending("w1"), 3)]);
        chats.add(PLACE, vec![at(passed_on("h1", "alex", "w1"), 5)]);
        chats.add(PLACE, vec![at(theirs("b"), 4), at(theirs("c"), 6)]);
        assert_eq!(ids(&mut chats), ["a", "b", "h1", "c"]);
        // Or told while ours was still on its way.
        chats.add(PLACE, vec![at(sending("w2"), 1)]);
        chats.add(PLACE, vec![at(theirs("d"), 7)]);
        chats.add(PLACE, vec![at(passed_on("h2", "alex", "w2"), 8), at(theirs("e"), 9)]);
        assert_eq!(ids(&mut chats), ["a", "b", "h1", "c", "d", "h2", "e"]);
        same_after_restart(&dir, &mut chats);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nobody_elses_line_takes_the_place_of_ours() {
        let dir = temp("forged");
        let mut chats = ServerChats::open(&dir);
        let typed_in_game = Kept { mine: true, ..theirs("g1") };
        chats.add(PLACE, vec![sending("w1"), typed_in_game.clone()]);
        // Someone else sent theirs under the id of ours, or gave theirs the very same id.
        assert_eq!(chats.add(PLACE, vec![passed_on("h1", "Eve", "w1"), passed_on("w1", "Eve", "x")]), 1);
        // Under the id of a line of ours that's in already.
        assert_eq!(chats.add(PLACE, vec![passed_on("h2", "Bob", "g1")]), 1);
        assert!(chats.lines(PLACE).contains(&sending("w1")) && chats.lines(PLACE).contains(&typed_in_game));
        // The real one still finds its place.
        assert_eq!(chats.add(PLACE, vec![passed_on("h3", "Alex", "w1")]), 0);
        assert!(!ids(&mut chats).contains(&"w1".to_string()));
        assert_eq!(chats.lines(PLACE).iter().filter(|kept| kept.mine).count(), 2);
        same_after_restart(&dir, &mut chats);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unread_counts_what_others_said_since() {
        let dir = temp("unread");
        let mut chats = ServerChats::open(&dir);
        assert!(!chats.mark_read(PLACE) && chats.entries().is_empty());
        chats.add(PLACE, vec![theirs("a"), theirs("b"), sending("w1")]);
        assert_eq!(chats.unread(PLACE), 2);
        assert!(chats.mark_read(PLACE) && !chats.mark_read(PLACE));
        // Ours, read to here, coming back under the host's id for it.
        assert_eq!(chats.entry(PLACE).unwrap().read_to.as_deref(), Some("w1"));
        chats.add(PLACE, vec![passed_on("h1", "Alex", "w1"), theirs("c")]);
        assert_eq!(chats.unread(PLACE), 1);
        // The last line read is deleted: the one before it was read too.
        assert!(chats.delete(PLACE, "h1") && !chats.delete(PLACE, "h1"));
        assert_eq!(chats.unread(PLACE), 1);
        same_after_restart(&dir, &mut chats);
        chats.mark_read(PLACE);
        // So much was said that the last line read is gone: all that's kept is unread.
        chats.add(PLACE, (0..KEPT + 20).map(|n| theirs(&format!("n{n}"))).collect());
        assert_eq!(chats.unread(PLACE), KEPT);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_so_many_lines_are_kept_and_the_file_is_written_anew_now_and_then() {
        let dir = temp("many");
        let mut chats = ServerChats::open(&dir);
        let mut most = 0;
        for n in 0..3 * KEPT {
            chats.add(PLACE, vec![theirs(&format!("n{n}"))]);
            most = most.max(records(&dir));
        }
        assert_eq!(chats.lines(PLACE).len(), KEPT);
        assert_eq!(chats.lines(PLACE)[0].line.id, format!("n{}", 2 * KEPT));
        assert_eq!(most, 2 * KEPT);
        same_after_restart(&dir, &mut chats);
        // More than are kept at once.
        chats.add(PLACE, (0..KEPT * 3).map(|n| theirs(&format!("m{n}"))).collect());
        assert_eq!((chats.lines(PLACE).len(), records(&dir)), (KEPT, KEPT));
        same_after_restart(&dir, &mut chats);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_was_on_its_way_when_wisp_closed_counts_as_failed() {
        let dir = temp("closed");
        let mut chats = ServerChats::open(&dir);
        chats.add(PLACE, vec![sending("w1"), sending("w2")]);
        assert!(chats.change(PLACE, "w2", |kept| {
            kept.delivery = Some(Delivery::Failed);
            kept.problem = Some("The server isn't running.".into());
        }));
        assert!(!chats.change(PLACE, "nope", |_| {}));
        let mut again = ServerChats::open(&dir);
        let problems: Vec<_> = again.lines(PLACE).iter().map(|kept| (kept.delivery, kept.problem.as_deref().unwrap_or_default())).collect();
        assert_eq!(problems, [(Some(Delivery::Failed), "Wisp closed before the host answered, so it may not have been said."), (Some(Delivery::Failed), "The server isn't running.")]);
        // It did reach the host: it's swapped all the same.
        assert_eq!(again.add(PLACE, vec![passed_on("h1", "Alex", "w1")]), 0);
        assert_eq!(ids(&mut again), ["h1", "w2"]);
        same_after_restart(&dir, &mut again);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_half_written_line_costs_only_itself() {
        let dir = temp("torn");
        let mut chats = ServerChats::open(&dir);
        chats.add(PLACE, vec![theirs("a"), theirs("b")]);
        // At every place the last line could have been cut off.
        let whole = std::fs::read(file(&dir)).unwrap();
        let first = whole.iter().position(|byte| *byte == b'\n').unwrap() + 1;
        for cut in first..whole.len() {
            std::fs::write(file(&dir), &whole[..cut]).unwrap();
            let mut chats = ServerChats::open(&dir);
            let complete = cut == whole.len() - 1;
            assert_eq!(ids(&mut chats), if complete { vec!["a", "b"] } else { vec!["a"] }, "cut at {cut}");
            assert_eq!(chats.add(PLACE, vec![theirs("c")]), 1);
            same_after_restart(&dir, &mut chats);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn damaged_files_are_set_aside() {
        let dir = temp("damaged");
        let mut chats = ServerChats::open(&dir);
        chats.add(PLACE, vec![theirs("a")]);
        chats.edit("server:own:build", |entry| entry.name = "Build".into());
        // One entry that makes no sense leaves the other as it was.
        let text = std::fs::read_to_string(dir.join(ENTRIES)).unwrap();
        std::fs::write(dir.join(ENTRIES), text.replacen("\"muted\": false", "\"muted\": 12", 1)).unwrap();
        let chats = ServerChats::open(&dir);
        assert_eq!(chats.entries().len(), 1);
        assert!(dir.join(format!("{ENTRIES}.damaged")).is_file());
        assert_eq!(ServerChats::open(&dir).entries(), chats.entries());
        std::fs::write(dir.join(ENTRIES), b"\0\0\0").unwrap();
        std::fs::write(file(&dir), b"\0\0\0\0").unwrap();
        let mut chats = ServerChats::open(&dir);
        assert!(chats.entries().is_empty() && chats.lines(PLACE).is_empty());
        assert_eq!(chats.add(PLACE, vec![theirs("b")]), 1);
        same_after_restart(&dir, &mut chats);
        chats.forget(PLACE);
        assert_eq!(std::fs::read_dir(dir.join(LINES_DIR)).unwrap().count(), 0, "forgetting takes the damaged one too");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn entries_are_saved_and_forgetting_deletes_everything() {
        let dir = temp("entries");
        let mut chats = ServerChats::open(&dir);
        assert_eq!(chats.edit(PLACE, |entry| std::mem::replace(&mut entry.muted, true)), false);
        chats.edit(PLACE, |entry| {
            entry.silenced.push("Eve".into());
            entry.players.saw("npub1alex", "Alex", false, &[], 1);
        });
        chats.add(PLACE, vec![theirs("a")]);
        assert_eq!(chats.entry(PLACE).unwrap().shared, None, "nobody decided yet");
        same_after_restart(&dir, &mut chats);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for path in [dir.join(ENTRIES), file(&dir)] {
                assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600, "{path:?}");
            }
        }
        // An entry from before something was added to it.
        std::fs::write(dir.join(ENTRIES), format!(r#"{{"{PLACE}":{{"name":"Isles"}}}}"#)).unwrap();
        let mut chats = ServerChats::open(&dir);
        assert_eq!(chats.entry(PLACE), Some(&Entry { name: "Isles".into(), ..Entry::default() }));
        chats.forget(PLACE);
        assert!(chats.entries().is_empty() && chats.lines(PLACE).is_empty() && !file(&dir).exists());
        assert!(ServerChats::open(&dir).entries().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn something_said_from_wisp_is_found_by_its_sender_and_their_id() {
        let dir = temp("said");
        let mut chats = ServerChats::open(&dir);
        chats.add("server:own:build", vec![passed_on("h1", "Alex", "w1"), theirs("b")]);
        assert_eq!(chats.said("server:own:build", "alex", "w1").map(|kept| kept.line.id.as_str()), Some("h1"));
        assert_eq!(chats.said("server:own:build", "Eve", "w1"), None);
        assert_eq!(chats.said("server:own:build", "Alex", "h1"), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn file_names_are_safe_everywhere_and_never_shared() {
        let keys = ["server:own:build", "server:own:Build", "server:address:play.example.net", "server:address:PLAY.example.net", "server:address:../../etc/passwd", "server:address:[::1]:25565", "server:address:con", "server:friend:npub1a:b", "else"];
        let names: std::collections::HashSet<String> = keys.iter().map(|key| file_name(key).to_lowercase()).collect();
        assert_eq!(names.len(), keys.len());
        for name in names {
            assert!(name.len() < 64 && name.strip_suffix(".jsonl").is_some_and(|name| name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')), "{name}");
        }
        assert_eq!(file_name("server:own:build"), "own-ae5d5203483b3d8e9f9155e9a144c640.jsonl", "a changed name would lose what's kept");
    }

    #[test]
    fn mentions_are_whole_words() {
        for (text, player, expected) in [
            ("alex, over here", "Alex", true),
            ("hey @Alex", "Alex", true),
            ("ALEX!", "alex", true),
            ("is that alex's house?", "Alex", true),
            ("Always", "Al", false),
            ("Al is always late", "Al", true),
            ("Alexander", "Alex", false),
            ("Alex_2 is here", "Alex", false),
            ("x_Alex", "Alex", false),
            ("ask Build_Er_9.", "build_er_9", true),
            ("alexalex alex", "Alex", true),
            ("éAlex", "Alex", false),
            ("Алекс", "Alex", false),
            ("", "Alex", false),
            ("anything", "", false),
            ("a b", " ", false),
        ] {
            assert_eq!(mentions(text, player), expected, "{text:?} naming {player:?}");
        }
    }
}

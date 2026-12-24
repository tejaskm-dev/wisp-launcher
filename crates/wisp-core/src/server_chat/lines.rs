//! Reads what players say off log lines: a server's own output (and a plugin server's log file),
//! and the game's log for servers hosted elsewhere.
//!
//! What a line is, is told from its start: the time, the thread and the logger, which only the
//! game writes, and then the shape of the message. What a player typed comes last in every shape,
//! so nothing in it can make the line look like another. A line that could be something else than
//! public chat (a private message, a plugin's notice) is left out.

use std::net::{IpAddr, SocketAddr};

use super::Spoken;
use super::say::{is_name, visible};

// ── A log line ──

/// A log line taken apart: `[14:06:39] [Server thread/INFO]: message`.
struct Line<'a> {
    /// None on Paper's console, which leaves it out: `[14:06:39 INFO]: message`.
    thread: Option<&'a str>,
    level: &'a str,
    message: &'a str,
}

impl<'a> Line<'a> {
    /// None for a line another program or a mod's own logger wrote, and for the rest of a message
    /// that had a line break in it.
    fn read(line: &'a str) -> Option<Self> {
        let (stamp, rest) = line.strip_prefix('[')?.split_once(']')?;
        if let Some(message) = rest.strip_prefix(": ") {
            let (time, level) = stamp.rsplit_once(' ')?;
            return is_time(time).then_some(Self { thread: None, level, message });
        }
        let (source, rest) = rest.strip_prefix(" [")?.split_once(']')?;
        let (thread, level) = source.rsplit_once('/')?;
        let message = match rest.strip_prefix(": ") {
            Some(message) => message,
            // Forge and NeoForge name the logger: `[net.minecraft.server.MinecraftServer/]`, or
            // `[minecraft/MinecraftServer]` on the console.
            None => {
                let (logger, message) = rest.strip_prefix(" [")?.split_once("]: ")?;
                if !logger.starts_with("minecraft/") && !logger.starts_with("net.minecraft.") {
                    return None;
                }
                message
            }
        };
        is_time(stamp).then_some(Self { thread: Some(thread), level, message })
    }
}

/// `14:06:39`, `15:38:53.454`, or with a date before it (`14Dec2026 15:38:53.454`; the month is
/// written in the computer's language).
fn is_time(stamp: &str) -> bool {
    let clock = stamp.rsplit(' ').next().unwrap_or(stamp);
    let (clock, fraction) = clock.split_once(['.', ',']).unwrap_or((clock, "0"));
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    stamp.len() <= 40 && digits(fraction) && clock.split(':').count() == 3 && clock.split(':').all(|part| part.len() == 2 && digits(part))
}

/// The line without colour codes, the terminal's or Minecraft's.
fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.trim_end().chars().peekable();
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

// ── Who's speaking ──

/// Words before a player's name that mark a channel only some can read, someone who isn't in the
/// game, or a notice. Some are ranks on some servers ("Staff"); those lines are lost.
#[rustfmt::skip]
const APART: &[&str] = &[
    "staff", "team", "teams", "teammate", "party", "clan", "clans", "guild", "guilds", "gang", "faction", "factions", "fac", "ally", "allies", "alliance", "truce",
    "town", "nation", "kingdom", "colony", "island", "isle", "plot", "claim", "land", "group", "squad", "crew", "friend", "friends", "marry", "marriage", "partner",
    "local", "near", "nearby", "range", "whisper", "whispers", "private", "priv", "dm", "pm", "msg", "tell", "reply", "mail", "inbox", "spy", "socialspy", "commandspy",
    "helpop", "report", "reports", "ticket", "tickets", "support", "tc", "nc", "pc", "fc", "ac", "sc", "mc", "hc", "gc", "cc", "oc", "bc", "dc", "lc", "ic", "ooc",
    "mods", "moderators", "admins", "smod", "smods", "officer", "officers", "council", "leaders", "builders", "leadership", "management", "devs",
    // Other languages' words for the same.
    "gruppe", "freunde", "privat", "gilde", "grupo", "equipo", "equipe", "équipe", "privado", "gremio", "guilda", "groupe", "privé", "guilde", "klan", "gildia", "grupa",
    "drużyna", "takım", "özel", "lonca", "клан", "группа", "команда", "локальный", "лс", "личка", "гильдия", "город", "队伍", "公会", "私聊", "好友", "チーム", "팀", "길드",
    // Not in the game, or not a player.
    "discord", "irc", "telegram", "twitch", "slack", "matrix", "web", "dynmap", "server", "console", "rcon", "system", "npc", "broadcast", "announcement", "announce",
    "alert", "notice", "info", "warning", "warn", "error", "tip", "tips", "vote", "votes", "muted", "mute", "spam", "blocked", "filtered", "filter", "antispam", "antiswear",
];

/// Words that make what's before a name a sentence rather than a rank ("Muted spam from Alex: …").
#[rustfmt::skip]
const SENTENCE: &[&str] = &[
    "from", "to", "by", "of", "for", "me", "you", "message", "player", "reason", "unmuted", "denied", "cancelled", "canceled", "deleted", "kicked", "banned", "warned",
    "censored", "disconnecting", "command", "uuid", "said", "tried", "von", "an", "de", "para", "à", "do", "от", "для",
];

/// Channels everyone reads.
const PUBLIC_CHATS: &[&str] = &["chat", "globalchat", "generalchat", "publicchat", "allchat", "mainchat"];

/// What can stand between a name and what they say, besides a colon.
const POINTERS: &[&str] = &["»", ">>", ">", "›", "❯", "➤", "➠", "➜", "▶", "▸", "►", "≫", "┃", "│", "|", "•", "-", "–", "—"];
/// Arrows go from one player to another, or into a party (mcMMO's `(P) Alex → hi`).
const ARROWS: &[&str] = &["->", "→", "⇒", "=>", "⟶", "➔", "➡", "<-", "←", "⇄", "↔"];
/// What parts a rank from the name: `Member | Alex: hi`.
const DIVIDERS: &[&str] = &["|", "┃", "│", "•", "·"];

/// How one line may be read.
struct Hearing<'a> {
    known: &'a [String],
    /// The server's plugins ([`simplified`]).
    plugins: &'a [String],
    /// Whatever this line says, a player said it (it came off the chat's own thread, or the game
    /// marked it as a player's): only who and to whom are open.
    speech: bool,
    /// Channels can be marked inside `<…>` too. Not without plugins, where it only holds the name
    /// with its team's prefix.
    marks: bool,
    /// It's a server's own log. Private messages never get into that the way the game words them,
    /// so a plain word or a `[tag]` before the name is a rank. In the game's log those can be
    /// "You whisper to Alex: hi" and `[Red] <Alex> hi`, for the red team only.
    server: bool,
}

struct Found {
    player: String,
    text: String,
    /// The player is one we know (false: a nickname, or someone new).
    known: bool,
    /// The rank before the name, and what came after the name ("[Admin] :"). Empty without a rank.
    shape: String,
}

impl Found {
    fn new(player: &str, text: &str, known: bool, mut shape: String, mark: &str) -> Option<Self> {
        let (player, text) = (if known { player.to_string() } else { visible(player) }, visible(text));
        if !shape.is_empty() {
            shape.push_str(mark);
        }
        (!player.is_empty() && !text.is_empty()).then_some(Self { player, text, known, shape })
    }

    fn spoken(self) -> Spoken {
        Spoken { player: self.player, text: self.text, action: false }
    }
}

impl Hearing<'_> {
    /// The known player the text starts with, when what follows the name fits.
    fn known_at(&self, text: &str, fits: impl Fn(&str) -> bool) -> Option<&String> {
        self.known.iter().filter(|name| text.strip_prefix(name.as_str()).is_some_and(&fits)).max_by_key(|name| name.len())
    }

    /// Which known player a shown name belongs to: `Alex`, `[Red] Alex`, `Alex [AFK]`.
    fn known_in(&self, shown: &str) -> Option<&String> {
        if let Some(name) = self.known.iter().find(|name| *name == shown) {
            return Some(name);
        }
        // The name itself stands outside brackets, unless there's nothing else.
        for text in [outside_brackets(shown).as_str(), shown] {
            // Names can hold any character on servers that don't check them, so those only count
            // between spaces.
            if let Some(name) = text.split(' ').rev().find_map(|word| self.known.iter().find(|name| *name == word)) {
                return Some(name);
            }
            let within = |name: &&String| {
                is_name(name)
                    && text.match_indices(name.as_str()).any(|(at, _)| {
                        // `~Alex` is somebody's nickname, and `.Alex` another player.
                        !text[..at].chars().next_back().is_some_and(|c| is_name_char(c) || matches!(c, '~' | '.' | '*' | '+'))
                            && !text[at + name.len()..].chars().next().is_some_and(|c| is_name_char(c) || c == '\'')
                    })
            };
            if let Some(name) = self.known.iter().filter(within).max_by_key(|name| name.len()) {
                return Some(name);
            }
        }
        None
    }

    /// Whether what stands before a name says the line isn't public chat.
    fn is_apart(&self, mark: &str) -> bool {
        if ARROWS.iter().any(|arrow| mark.contains(arrow)) {
            return true;
        }
        let whole = simplified(mark);
        // One letter is a channel more often than a rank: "(P)" party, "[L]" local, "[A]" admins.
        if whole.chars().count() == 1 && whole != "g" && whole.chars().all(char::is_alphabetic) {
            return true;
        }
        if whole.contains("staff") || mark.trim_start().starts_with('#') {
            return true;
        }
        if whole.ends_with("chat") && !PUBLIC_CHATS.contains(&whole.as_str()) {
            return true;
        }
        APART.contains(&whole.as_str()) || self.is_plugin(&whole) || mark.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|word| APART.contains(&word))
    }

    /// Whether it's the name of one of the server's plugins (simplified), give or take what jars
    /// add to it ("Essentials" for "EssentialsX-2.21").
    fn is_plugin(&self, name: &str) -> bool {
        !name.is_empty()
            && self.plugins.iter().filter_map(|plugin| plugin.strip_prefix(name)).any(|rest| {
                let more = ["x", "chat", "pro", "plus", "reloaded", "free", "premium", "core", "bukkit", "spigot", "paper", "plugin"];
                let rest = more.iter().find_map(|more| rest.strip_prefix(more)).unwrap_or(rest);
                rest.is_empty() || rest.starts_with(|c: char| c.is_ascii_digit())
            })
    }

    /// `<Alex> hi`: up to the first `> ` it's the shown name (names hold no spaces).
    fn angle(&self, message: &str) -> Option<Found> {
        let (shown, text) = message.strip_prefix('<')?.split_once("> ")?;
        if shown.is_empty() || shown.chars().count() > 64 {
            return None;
        }
        if let Some(name) = self.known_in(shown) {
            let apart = self.marks && shown != name && self.is_apart(&shown.replacen(name.as_str(), " ", 1));
            return if apart { None } else { Found::new(name, text, true, String::new(), "") };
        }
        if self.marks && (self.is_apart(shown) || self.names_someone(text)) {
            return None;
        }
        Found::new(without_ranks(shown), text, false, String::new(), "")
    }

    /// `[world] [VIP] <Alex> hi`, only for a player we know.
    fn angle_after_ranks(&self, message: &str) -> Option<Found> {
        let mut rest = message;
        while !rest.starts_with('<') {
            rest = self.past_rank(rest)?;
        }
        self.angle(rest).filter(|found| found.known)
    }

    /// `* Alex waves`. Nothing ends the name here, so it has to be one we know.
    fn emote(&self, message: &str) -> Option<Spoken> {
        let mut rest = message.strip_prefix("* ")?;
        loop {
            if let Some(name) = self.known_at(rest, |after| after.starts_with(' ')) {
                let text = visible(&rest[name.len()..]);
                return (!text.is_empty() && !is_the_console(name)).then(|| Spoken { player: name.clone(), text, action: true });
            }
            rest = self.past_rank(rest)?;
        }
    }

    /// `[Alex] hi`, from `/say`: only when the brackets hold a player and nothing else, as
    /// `[Alex: Set own game mode…]` and `[Server] hi` look much the same.
    fn announcement(&self, message: &str) -> Option<Spoken> {
        let mut rest = message.strip_prefix('[')?;
        loop {
            if let Some(name) = self.known_at(rest, |after| after.starts_with("] ")) {
                if is_the_console(name) || self.is_plugin(&simplified(name)) {
                    return None;
                }
                return Found::new(name, &rest[name.len() + 2..], true, String::new(), "").map(Found::spoken);
            }
            rest = self.past_rank(rest)?;
        }
    }

    /// Skips a rank before a name: brackets, or a symbol.
    fn past_rank<'t>(&self, text: &'t str) -> Option<&'t str> {
        if let Some((rank, after)) = brackets(text) {
            return (!self.marks || !self.is_apart(rank)).then(|| after.trim_start());
        }
        let (word, after) = text.split_once(' ')?;
        (!word.is_empty() && !word.chars().any(char::is_alphanumeric) && !ARROWS.contains(&word)).then(|| after.trim_start())
    }

    /// Chat the way plugins word it: ranks, the name, maybe a title, and what they said.
    /// `[Admin] Alex: hi`, `Alex » hi`, `Member | Alex: hi`, `[Owner] ~Al > hi`.
    fn styled(&self, message: &str) -> Option<Found> {
        let mut rest = message.trim_start();
        let mut shape = String::new();
        // Words since the last divider: a rank, unless this is a sentence.
        let mut words = 0;
        let words_fit = self.speech && self.server;
        // More pieces than this isn't a rank anymore.
        for _ in 0..8 {
            if let Some(name) = self.known_at(rest, |after| !after.starts_with(is_name_char))
                && let Some((mark, text)) = self.after_name(&rest[name.len()..])
            {
                return if words == 0 || words_fit { Found::new(name, text, true, shape, mark) } else { None };
            }
            // "Alex > Steve: hi" is from one player to another, not Alex as someone's rank.
            if let Some(name) = self.known_at(rest, |after| !after.starts_with(is_name_char)) {
                let after = rest[name.len()..].trim_start();
                let points = |marks: &[&str]| marks.iter().any(|mark| !DIVIDERS.contains(mark) && after.strip_prefix(mark).is_some_and(|text| self.names_someone(text)));
                if points(POINTERS) || points(ARROWS) {
                    return None;
                }
            }
            if rest.starts_with('<')
                && let Some(found) = self.angle(rest).filter(|found| found.known)
            {
                return (self.server && (words == 0 || words_fit)).then_some(found);
            }
            if let Some((rank, after)) = brackets(rest) {
                if self.is_apart(rank) {
                    return None;
                }
                shape.push_str(&rest[..rest.len() - after.len()]);
                shape.push(' ');
                rest = after.trim_start();
                continue;
            }
            let end = rest.find(|c: char| c.is_whitespace() || matches!(c, ':' | '>' | '»')).unwrap_or(rest.len());
            let (word, after) = rest.split_at(end);
            if word.chars().any(char::is_alphanumeric) {
                if self.is_apart(word) || SENTENCE.contains(&word.to_lowercase().as_str()) {
                    return None;
                }
                // A nickname, or someone we haven't met. On a server everyone is known, so without
                // a rank before it or the usual `~` it's more likely a plugin talking.
                if self.speech
                    && (words == 0 || words_fit)
                    && (!self.server || word.starts_with('~') || !shape.is_empty())
                    && let Some((mark, text)) = self.after_name(after).filter(|(mark, _)| !DIVIDERS.contains(mark))
                {
                    return if self.names_someone(text) || word.chars().count() > 32 { None } else { Found::new(word, text, false, shape, mark) };
                }
                words += 1;
                // "GriefPrevention: Muted …" isn't a rank, nor is a whole sentence.
                if after.starts_with(':') || words > 3 {
                    return None;
                }
                // "~Mal » Bob: hi" is Mal putting words in Bob's mouth, not Bob under a rank.
                let next = after.trim_start().split(char::is_whitespace).next().unwrap_or_default();
                if POINTERS.contains(&next) && !DIVIDERS.contains(&next) {
                    return None;
                }
                shape.push_str(word);
                shape.push(' ');
                rest = after.trim_start();
                continue;
            }
            let symbol = rest.chars().next()?;
            let word = rest.split(char::is_whitespace).next()?;
            if ARROWS.iter().any(|arrow| word.contains(arrow)) {
                return None;
            }
            if DIVIDERS.contains(&word) || (words_fit && POINTERS.contains(&word)) {
                shape.push_str(word);
                shape.push(' ');
                words = 0;
                rest = rest[word.len()..].trim_start();
            } else if is_ornament(symbol) {
                rest = rest[symbol.len_utf8()..].trim_start();
            } else {
                return None;
            }
        }
        None
    }

    /// What follows a name when it's speaking: maybe a title, then a colon or a pointer. Gives
    /// that, and what was said.
    fn after_name<'t>(&self, after: &'t str) -> Option<(&'t str, &'t str)> {
        let mut rest = after;
        for _ in 0..3 {
            let title = rest.trim_start();
            if let Some((inside, after)) = brackets(title) {
                // Not an address: "Disconnecting Alex (/127.0.0.1:50415): …".
                if self.is_apart(inside) || inside.contains('/') {
                    return None;
                }
                rest = after;
            } else if let Some(symbol) = title.chars().next().filter(|c| is_ornament(*c)) {
                rest = &title[symbol.len_utf8()..];
            } else {
                break;
            }
        }
        let spaced = rest.starts_with(' ');
        let rest = rest.trim_start();
        let (mark, text) = std::iter::once(":").chain(POINTERS.iter().copied()).find_map(|mark| {
            let text = rest.strip_prefix(mark)?;
            // A dash or a bar needs a space before it: "Alex-" is something else.
            let fits = text.starts_with(' ') && (spaced || matches!(mark, ":" | "»" | ">>" | ">" | "›" | "❯"));
            fits.then(|| (&rest[..mark.len()], text.trim_start()))
        })?;
        // Nobody can say a command: it's a plugin listing the ones players use, private messages
        // among them. And "Alex > Steve: hi" is for Steve.
        (!text.is_empty() && !text.starts_with('/') && (mark == ":" || !self.names_someone(text))).then_some((mark, text))
    }

    /// Whether the text itself starts like a player speaking ("Steve: hi", "you » hi").
    fn names_someone(&self, text: &str) -> bool {
        let mut rest = text.trim_start();
        while let Some((_, after)) = brackets(rest) {
            rest = after.trim_start();
        }
        let you = |word: &str| rest.get(..word.len()).is_some_and(|start| start.eq_ignore_ascii_case(word)).then_some(word.len());
        let Some(end) = self.known_at(rest, |after| !after.starts_with(is_name_char)).map(|name| name.len()).or_else(|| you("you")).or_else(|| you("me")) else {
            return false;
        };
        let after = rest[end..].trim_start();
        after.starts_with([':', ']']) || POINTERS.iter().chain(ARROWS).any(|mark| after.starts_with(mark))
    }
}

/// The names the console and a remote console speak under. A player can have them too, but then
/// nothing tells the two apart.
fn is_the_console(name: &str) -> bool {
    matches!(name, "Server" | "Rcon")
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A symbol servers dress names up with: `✦`, `★`, `♛`. Not one that means something here.
fn is_ornament(c: char) -> bool {
    !c.is_ascii() && !c.is_alphanumeric() && !c.is_whitespace() && closing(c).is_none() && !POINTERS.iter().chain(ARROWS).chain(DIVIDERS).any(|mark| mark.starts_with(c))
}

fn closing(open: char) -> Option<char> {
    Some(match open {
        '[' => ']',
        '(' => ')',
        '{' => '}',
        '<' => '>',
        '【' => '】',
        '「' => '」',
        '«' => '»',
        '⟨' => '⟩',
        _ => return None,
    })
}

/// What the brackets the text starts with hold, and what follows them.
fn brackets(text: &str) -> Option<(&str, &str)> {
    let open = text.chars().next()?;
    let close = closing(open)?;
    let mut depth = 0;
    for (at, c) in text.char_indices().take(64) {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some((&text[open.len_utf8()..at], &text[at + c.len_utf8()..]));
            }
        }
    }
    None
}

fn outside_brackets(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some((_, after)) = brackets(rest) {
            out.push(' ');
            rest = after;
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out.trim().to_string()
}

/// A shown name without the ranks before it: `[Owner] ~Al` is `~Al`.
fn without_ranks(shown: &str) -> &str {
    let mut rest = shown.trim();
    while let Some((_, after)) = brackets(rest).filter(|(_, after)| !after.trim().is_empty()) {
        rest = after.trim();
    }
    rest
}

/// Letters and digits only, in lower case.
fn simplified(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

// ── A server's own log ──

/// What a server's log line says that matters to chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// A player said something everyone on the server could read.
    Chat(Spoken),
    /// A player got in, and from where: `Alex[/127.0.0.1:50709] logged in with entity id …`.
    /// The server only writes this itself, after its own checks, so it says who a connection is.
    ///
    /// Nothing a player says can imitate it. A line break in an item's or a mob's name can, though,
    /// and players in creative mode can make those: so count only the first one for a connection,
    /// and only while that connection is open. (The ear refuses a second name for an address.)
    LoggedIn { name: String, from: Option<SocketAddr> },
    Left { name: String },
}

/// Listens to one run of a server.
#[derive(Debug, Default)]
pub struct ServerEar {
    online: Vec<String>,
    plugins: Option<Vec<String>>,
    /// Who each address is, for as long as they're on.
    came_from: Vec<(SocketAddr, String)>,
    /// Players the server checked and hasn't let in yet. None until it says so for the first time
    /// (vanilla only does with Mojang checks on).
    signed_in: Option<Vec<String>>,
}

/// Which of the server's threads a line came from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    /// Where the game runs. Players' chat is read here too, except on plugin servers.
    Main,
    /// Plugin servers' own thread for chat.
    Chat,
    /// Where names are checked. Nothing players say comes through here.
    SignIn,
    /// Paper's console doesn't say.
    Unknown,
}

impl Source {
    fn of(thread: Option<&str>) -> Option<Self> {
        let Some(thread) = thread else {
            return Some(Self::Unknown);
        };
        // Folia runs the world on several threads.
        if thread == "Server thread" || thread.contains("Region Scheduler Thread #") {
            Some(Self::Main)
        } else if thread.starts_with("Async Chat Thread") {
            Some(Self::Chat)
        } else if thread.starts_with("User Authenticator #") {
            Some(Self::SignIn)
        } else {
            None
        }
    }
}

impl ServerEar {
    /// `plugins`: the server runs plugins (Paper and the like), which can reword chat; their names
    /// as installed, to tell a plugin's own lines from chat.
    pub fn new(plugins: Option<Vec<String>>) -> Self {
        Self { plugins: plugins.map(|names| names.iter().map(|name| simplified(name)).collect()), ..Self::default() }
    }

    /// Who's on, as this ear heard it.
    pub fn online(&self) -> &[String] {
        &self.online
    }

    /// One line of the server's output or log file, without colour codes.
    ///
    /// Logins are only told from lines that name their thread, so on plugin servers from the log
    /// file: on Paper's console a chat plugin's line could be made to look the same.
    pub fn hear(&mut self, line: &str) -> Option<Heard> {
        let line = plain(line);
        let line = Line::read(&line).filter(|line| line.level == "INFO")?;
        let source = Source::of(line.thread)?;
        if source == Source::SignIn {
            let (name, _) = line.message.strip_prefix("UUID of player ")?.split_once(" is ")?;
            let signed_in = self.signed_in.get_or_insert_default();
            signed_in.push(name.to_string());
            // Many never get in (bots, people not on the whitelist).
            if signed_in.len() > 200 {
                signed_in.remove(0);
            }
            return None;
        }
        // Since 26.3 the game puts this before everything it tells everyone itself: joins, deaths,
        // advancements, what commands did. Never before what a player said.
        if let Some(notice) = line.message.strip_prefix("System chat: ") {
            return if source == Source::Chat { None } else { self.leave(notice.strip_suffix(" left the game")?) };
        }
        // Chat goes first: `/say` puts a name in brackets, and an odd name could make that look
        // like a login.
        if let Some(spoken) = self.chat(source, line.message) {
            return Some(Heard::Chat(spoken));
        }
        if source == Source::Chat {
            return None;
        }
        if let Some((name, from)) = logged_in(line.message) {
            return self.arrive(name, from, source);
        }
        self.leave(line.message.split_once(" lost connection: ").map(|(name, _)| name).or_else(|| line.message.strip_suffix(" left the game"))?)
    }

    fn chat(&self, source: Source, message: &str) -> Option<Spoken> {
        // The game puts this before what players say when it isn't signed, and before nothing else.
        let unsigned = message.strip_prefix("[Not Secure] ");
        let message = unsigned.unwrap_or(message);
        let plugins = self.plugins.is_some();
        let speech = unsigned.is_some() || source == Source::Chat;
        let hearing = Hearing { known: &self.online, plugins: self.plugins.as_deref().unwrap_or_default(), speech, marks: plugins, server: true };
        // Plugins tell the console all sorts of things on the main thread too.
        let sure = !plugins || speech || source == Source::Unknown;
        if let Some(found) = hearing.angle(message).filter(|found| found.known || sure) {
            return Some(found.spoken());
        }
        if let Some(spoken) = hearing.emote(message).or_else(|| hearing.announcement(message)) {
            return Some(spoken);
        }
        if speech || (plugins && source == Source::Unknown) {
            return hearing.styled(message).map(Found::spoken);
        }
        if plugins { hearing.angle_after_ranks(message).map(Found::spoken) } else { None }
    }

    fn arrive(&mut self, name: &str, from: Option<SocketAddr>, source: Source) -> Option<Heard> {
        if let Some(from) = from {
            match self.came_from.iter().find(|(address, _)| *address == from) {
                // Somebody passes this address off as another player's.
                Some((_, who)) if who != name => return None,
                Some(_) => {}
                None => self.came_from.push((from, name.to_string())),
            }
        }
        if !self.online.iter().any(|online| online == name) {
            self.online.push(name.to_string());
        }
        // Plugin servers say who they checked, on a thread no chat comes through. A login without
        // that is counted (Bedrock players may come in so), but proves nothing.
        let vouched = match &mut self.signed_in {
            Some(signed_in) if self.plugins.is_some() => signed_in.iter().position(|signed_in| signed_in == name).map(|at| signed_in.remove(at)).is_some(),
            _ => true,
        };
        (source == Source::Main && vouched).then(|| Heard::LoggedIn { name: name.to_string(), from })
    }

    fn leave(&mut self, name: &str) -> Option<Heard> {
        let at = self.online.iter().position(|online| online == name)?;
        // Their connection is over, and its address may be someone else's next.
        self.came_from.retain(|(_, who)| who != name);
        Some(Heard::Left { name: self.online.remove(at) })
    }
}

/// `Alex[/127.0.0.1:50709] logged in with entity id 25 at (-138.5, 65.0, 80.5)`, the whole message
/// and nothing but. Plugin servers put the world before the place: `at ([world]12.5, 64.0, …)`.
fn logged_in(message: &str) -> Option<(&str, Option<SocketAddr>)> {
    let (who, rest) = message.split_once(" logged in with entity id ")?;
    let (id, place) = rest.split_once(" at (")?;
    let place = place.strip_suffix(')')?;
    let place = if place.starts_with('[') { place.rsplit_once(']')?.1 } else { place };
    if id.parse::<i64>().is_err() || place.split(", ").count() != 3 || !place.split(", ").all(|number| number.parse::<f64>().is_ok()) {
        return None;
    }
    // A name can hold brackets and slashes too, so the address is the last thing in brackets.
    let (name, from) = match who.strip_suffix("[IP hidden]") {
        Some(name) => (name, None),
        None => {
            let who = who.strip_suffix(']')?;
            let at = who.rfind("[/").or_else(|| who.rfind('['))?;
            (&who[..at], socket_address(&who[at + 1..]))
        }
    };
    // No name has a space in it.
    (!name.is_empty() && !name.contains(char::is_whitespace)).then_some((name, from))
}

/// An address as Java writes it: `/127.0.0.1:50709`, `/[0:0:0:0:0:0:0:1]:50709` (older ones
/// without brackets), `localhost/127.0.0.1:50709`.
fn socket_address(text: &str) -> Option<SocketAddr> {
    let (ip, port) = text.split_once('/')?.1.rsplit_once(':')?;
    let ip = ip.trim_start_matches('[').trim_end_matches(']');
    // `%en0`: which network a local IPv6 address is on.
    let ip: IpAddr = ip.split('%').next()?.parse().ok()?;
    Some(SocketAddr::new(ip, port.parse().ok()?))
}

// ── The game's log ──

/// Listens to one run of the game, for servers hosted elsewhere.
#[derive(Debug, Default)]
pub struct GameEar {
    server: Option<String>,
    /// Players met on this server, ourselves first.
    known: Vec<String>,
    me: String,
    /// Ranks known players spoke with here ([`Found::shape`]).
    shapes: Vec<String>,
    /// This game marks its chat lines ("[System]", "[Not Secure]"), as it does since 1.19.1.
    marks: bool,
}

/// What the game's log line says that matters to chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InGame {
    /// Joined a server (its address, as `servers::connecting_to` gives it).
    Joined { address: String },
    /// Not on a server anymore (a world of one's own opened, the game is closing).
    Left,
    /// Someone said something in public on the server.
    Chat { address: String, spoken: Spoken },
}

/// How many players and ranks are remembered on one server.
const REMEMBERED: usize = 500;

fn remember(list: &mut Vec<String>, item: &str) {
    if !list.iter().any(|kept| kept == item) {
        if list.len() == REMEMBERED {
            list.remove(1);
        }
        list.push(item.to_string());
    }
}

impl GameEar {
    /// `me`: the name the player plays as.
    pub fn new(me: &str) -> Self {
        Self { me: me.to_string(), ..Self::default() }
    }

    /// The server the game is on, if any.
    pub fn server(&self) -> Option<&str> {
        self.server.as_deref()
    }

    pub fn hear(&mut self, line: &str) -> Option<InGame> {
        let line = plain(line);
        let line = Line::read(&line)?;
        if line.message.starts_with("Connecting to ")
            && let Some(address) = crate::servers::connecting_to(line.message)
        {
            self.server = Some(address.clone());
            self.known = vec![self.me.clone()];
            self.shapes.clear();
            return Some(InGame::Joined { address });
        }
        // Leaving for the title screen writes nothing; whatever is opened next does.
        if line.message.starts_with("Starting integrated minecraft server") || line.message.starts_with("Client disconnected with reason: ") || line.message == "Stopping!" {
            return self.server.take().map(|_| InGame::Left);
        }
        let (tag, content) = match line.message.strip_prefix("[CHAT] ") {
            Some(content) => (None, content),
            None => {
                let (tag, content) = line.message.strip_prefix('[')?.split_once("] [CHAT] ").filter(|(tag, _)| !tag.contains(']'))?;
                self.marks = true;
                (Some(tag), content)
            }
        };
        let address = self.server.clone()?;
        let spoken = self.chat(tag, content)?;
        Some(InGame::Chat { address, spoken })
    }

    /// `[System]` is what servers send as a notice. Plugin servers send all their chat that way,
    /// and so does the game with what isn't signed: whispers, team messages, `/me`.
    fn chat(&mut self, tag: Option<&str>, content: &str) -> Option<Spoken> {
        let content = without_clock(content);
        // What Wisp says for a player ([`super::say::command`]).
        if let Some((name, text)) = content.strip_prefix("[Wisp] <").and_then(|rest| rest.split_once("> ")).filter(|(name, _)| is_name(name)) {
            return Found::new(name, text, true, String::new(), "").map(Found::spoken);
        }
        // These two are only ever put before what a player said.
        let speech = matches!(tag, Some("Not Secure" | "Modified"));
        let hearing = Hearing { known: &self.known, plugins: &[], speech, marks: !speech && (tag.is_some() || !self.marks), server: false };
        if content.starts_with('<') {
            let found = hearing.angle(content)?;
            if is_name(&found.player) {
                remember(&mut self.known, &found.player);
            } else if tag == Some("System") && !found.known {
                return None;
            }
            return Some(found.spoken());
        }
        if let Some(spoken) = hearing.emote(content).or_else(|| hearing.announcement(content)) {
            return Some(spoken);
        }
        if let Some(name) = came_or_went(content) {
            remember(&mut self.known, name);
            return None;
        }
        let found = Hearing { speech: true, marks: true, ..hearing }.styled(content)?;
        if found.known {
            if !found.shape.is_empty() {
                remember(&mut self.shapes, &found.shape);
            }
            return Some(found.spoken());
        }
        // Someone new, under a rank that a player we know spoke with: that's how chat looks here.
        // Without a rank, "Price: 5" would look the same.
        (is_name(&found.player) && (speech || self.shapes.contains(&found.shape))).then(|| found.spoken())
    }
}

/// `[14:06] <Alex> hi`: some mods put the time before chat, in the log too.
fn without_clock(content: &str) -> &str {
    match brackets(content) {
        Some((time, after)) if content.starts_with('[') && time.contains(':') && time.chars().all(|c| c.is_ascii_digit() || matches!(c, ':' | ' ' | 'A' | 'P' | 'M' | 'a' | 'p' | 'm')) => after.trim_start(),
        _ => content,
    }
}

/// Who a notice of the game's own names (in English; other languages word it their own way):
/// someone joined, left, or made an advancement.
fn came_or_went(content: &str) -> Option<&str> {
    let name = [" joined the game", " left the game"].iter().find_map(|end| content.strip_suffix(end)).or_else(|| {
        [" has made the advancement [", " has completed the challenge [", " has reached the goal ["].iter().find_map(|middle| content.split_once(middle)).map(|(name, _)| name)
    })?;
    Some(without_ranks(name)).filter(|name| is_name(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(player: &str, text: &str) -> Option<Heard> {
        Some(Heard::Chat(Spoken { player: player.into(), text: text.into(), action: false }))
    }

    fn did(player: &str, text: &str) -> Option<Heard> {
        Some(Heard::Chat(Spoken { player: player.into(), text: text.into(), action: true }))
    }

    fn main(ear: &mut ServerEar, message: &str) -> Option<Heard> {
        ear.hear(&format!("[14:35:06] [Server thread/INFO]: {message}"))
    }

    /// A server with Alex and Steve on it.
    fn with_two(plugins: Option<&[&str]>) -> ServerEar {
        let mut ear = ServerEar::new(plugins.map(|names| names.iter().map(|name| name.to_string()).collect()));
        for (name, port) in [("Alex", 55987), ("Steve", 55842)] {
            ear.hear(&format!("[14:35:04] [User Authenticator #1/INFO]: UUID of player {name} is f3d28cb0-7225-3cb1-baeb-2dadd2be89ae"));
            let heard = main(&mut ear, &format!("{name}[/127.0.0.1:{port}] logged in with entity id 23 at (-4.5, -60.0, 8.5)"));
            assert_eq!(heard, Some(Heard::LoggedIn { name: name.into(), from: format!("127.0.0.1:{port}").parse().ok() }));
        }
        assert_eq!(ear.online(), ["Alex", "Steve"]);
        ear
    }

    #[test]
    fn hears_players_on_phones() {
        for plugins in [None, Some(&["Geyser-Spigot", "floodgate"][..])] {
            let mut ear = with_two(plugins);
            main(&mut ear, ".Mr_Fox1234[/127.0.0.1:0] logged in with entity id 40 at (0.5, -60.0, 0.5)");
            main(&mut ear, ".Mr_Fox1234 joined the game");
            assert_eq!(main(&mut ear, "[Not Secure] <.Mr_Fox1234> 4821"), said(".Mr_Fox1234", "4821"));
            assert_eq!(main(&mut ear, "<.Mr_Fox1234> hi there"), said(".Mr_Fox1234", "hi there"));
        }
    }

    // The lines in the next three tests are from real servers (26.4.1 and 26.3 with Fabric), under other names.
    #[test]
    fn hears_what_players_say_on_vanilla_and_fabric() {
        let mut ear = with_two(None);
        for (message, heard) in [
            ("[Not Secure] <Alex> hi", said("Alex", "hi")),
            ("<Alex> hi, signed", said("Alex", "hi, signed")),
            ("[Not Secure] * Alex waves", did("Alex", "waves")),
            ("[Not Secure] <Alex> \u{e9} \u{4f60}\u{597d} \u{1f600}", said("Alex", "\u{e9} \u{4f60}\u{597d} \u{1f600}")),
            // From /say, and with a team's prefix.
            ("[Not Secure] [Alex] hello all", said("Alex", "hello all")),
            ("[Not Secure] [[Red] Alex] said in a team", said("Alex", "said in a team")),
            ("[Not Secure] <[Red] Alex> prefixed now", said("Alex", "prefixed now")),
            ("[Not Secure] * [Red] Alex waves in a team", did("Alex", "waves in a team")),
        ] {
            assert_eq!(main(&mut ear, message), heard, "{message}");
        }
        // Forge and NeoForge name the logger, and older ones date the line.
        assert_eq!(ear.hear("[14Dec2026 15:38:53.454] [Server thread/INFO] [net.minecraft.server.MinecraftServer/]: <Alex> hi"), said("Alex", "hi"));
        assert_eq!(ear.hear("[15:38:53] [Server thread/INFO] [minecraft/MinecraftServer]: <Alex> hi"), said("Alex", "hi"));
    }

    #[test]
    fn leaves_out_everything_that_isnt_a_player_talking() {
        let mut ear = with_two(None);
        for message in [
            "System chat: Alex has made the advancement [Stone Age]",
            "Alex has made the advancement [Stone Age]",
            "System chat: Alex was slain by Zombie",
            "Alex fell from a high place",
            "System chat: Alex joined the game",
            "System chat: [Alex: Set own game mode to Survival Mode]",
            "[Alex: Gave 1 [Diamond] to Steve]",
            "System chat: <Steve> put there by a command",
            "[Not Secure] [Server] from the console",
            "[Not Secure] * Server console waves",
            "System chat: [LP] A user for Alex could not be found.",
            "[voicechat] Disconnecting client Alex",
            "Alex issued server command: /msg Steve secret",
            "Alex whispers to Steve: secret",
            "Named entity Villager['Bob'/12, l='ServerLevel[world]'] died: Bob was slain by Alex",
            "Can't keep up! Is the server overloaded? Running 2034ms or 40 ticks behind",
            "Saving the game (this may take a moment!)",
            "There are 2 of a max of 20 players online: Alex, Steve",
        ] {
            assert_eq!(main(&mut ear, message), None, "{message}");
        }
        // Another thread, another level, a mod's own logger, and the rest of a line that was broken.
        for line in [
            "[14:35:06] [Worker-Main-1/INFO]: <Alex> hi",
            "[14:35:06] [Server thread/WARN]: <Alex> hi",
            "[14:35:06] [Server thread/INFO] [somemod/]: <Alex> hi",
            "<Alex> hi",
            "",
        ] {
            assert_eq!(ear.hear(line), None, "{line}");
        }
    }

    #[test]
    fn what_someone_types_stays_what_they_said() {
        let mut ear = with_two(None);
        for typed in [
            "x]: Steve joined the game",
            "x]: Stopping server",
            "Steve[/127.0.0.1:1234] logged in with entity id 5 at (0.0, 64.0, 0.0)",
            "<Steve> not me",
            "> <Steve> not me",
            "[Not Secure] <Steve> not me",
            "Steve left the game",
            "Steve lost connection: Disconnected",
            "[14:35:06] [Server thread/INFO]: <Steve> not me",
        ] {
            assert_eq!(main(&mut ear, &format!("[Not Secure] <Alex> {typed}")), said("Alex", typed), "{typed}");
            assert_eq!(main(&mut ear, &format!("[Not Secure] * Alex {typed}")), did("Alex", typed), "{typed}");
        }
        assert_eq!(ear.online(), ["Alex", "Steve"]);
    }

    #[test]
    fn a_login_says_who_a_connection_is_once() {
        let mut ear = with_two(None);
        // Alex names an item with a line break in it: the server prints what looks like a login.
        assert_eq!(main(&mut ear, "Host[/127.0.0.1:55987] logged in with entity id 9 at (0.0, 64.0, 0.0)"), None);
        assert_eq!(ear.online(), ["Alex", "Steve"]);
        // Alex leaves, and the next player gets the same port.
        assert_eq!(main(&mut ear, "Alex lost connection: Disconnected"), Some(Heard::Left { name: "Alex".into() }));
        assert_eq!(main(&mut ear, "System chat: Alex left the game"), None);
        assert_eq!(main(&mut ear, "Cleo[/127.0.0.1:55987] logged in with entity id 9 at (0.0, 64.0, 0.0)"), Some(Heard::LoggedIn { name: "Cleo".into(), from: "127.0.0.1:55987".parse().ok() }));
        // Addresses hidden, IPv6, and Paper's world before the place.
        assert_eq!(main(&mut ear, "Dana[IP hidden] logged in with entity id 9 at (0.0, 64.0, 0.0)"), Some(Heard::LoggedIn { name: "Dana".into(), from: None }));
        assert_eq!(main(&mut ear, "Eli[/[0:0:0:0:0:0:0:1]:4000] logged in with entity id 9 at ([world]0.0, 64.0, 0.0)"), Some(Heard::LoggedIn { name: "Eli".into(), from: "[::1]:4000".parse().ok() }));
    }

    #[test]
    fn hears_chat_that_plugins_reword() {
        let mut ear = with_two(Some(&["EssentialsX-2.21.0", "LuckPerms", "GriefPrevention"]));
        let mut chat = |message: &str| ear.hear(&format!("[16:15:19] [Async Chat Thread - #0/INFO]: {message}"));
        for (message, heard) in [
            ("<Alex> plain", said("Alex", "plain")),
            ("[Not Secure] <Alex> plain", said("Alex", "plain")),
            ("[Admin] Alex: hi", said("Alex", "hi")),
            ("[Admin] Alex \u{bb} hi", said("Alex", "hi")),
            ("Member | Alex: hi there: you", said("Alex", "hi there: you")),
            ("[world] [VIP] <Alex> hi", said("Alex", "hi")),
            ("[Owner] ~Al: hi", said("~Al", "hi")),
            ("Alex > hi", said("Alex", "hi")),
            ("[VIP] ~Mal > <Alex> not Alex", said("~Mal", "<Alex> not Alex")),
        ] {
            assert_eq!(chat(message), heard, "{message}");
        }
        // Not for everyone, or not a player.
        for message in ["[Staff] Alex: secret", "[Party] Alex: secret", "(P) Alex -> secret", "[Alex -> Steve] secret", "Alex -> Steve: secret", "[me -> Steve] secret", "Alex > Steve: secret", "[VIP] Alex \u{bb} Steve: secret", "Alex - Steve: secret", "[Discord] Alex: hi", "StaffChat Alex: secret", "[Mods] Alex: secret", "#mods Alex: secret", "[HighStaff] Alex: secret", "~Mal \u{bb} Alex: forged", "Mal \u{bb} Alex: forged", "[VIP] Mal \u{bb} Alex: forged", "Mal - Alex: forged", "~Mal \u{bb} [Admin] Alex: forged", "Mal \u{bb} <Alex> forged"] {
            assert_eq!(chat(message), None, "{message}");
        }
        // What plugins tell the log themselves, on the main thread.
        for message in ["Alex issued server command: /msg Steve secret", "[Essentials] Alex: teleported", "[SocialSpy] Alex: /msg Steve secret", "GriefPrevention: Muted spam from Alex: buy gold", "[Alex -> Steve] secret", "Disconnecting Alex (/127.0.0.1:50415): Kicked"] {
            assert_eq!(main(&mut ear, message), None, "{message}");
        }
        // Paper's console leaves the thread out.
        assert_eq!(ear.hear("[16:15:19 INFO]: <Alex> hi"), said("Alex", "hi"));
        assert_eq!(ear.hear("[16:15:19 INFO]: [Admin] Alex: hi"), said("Alex", "hi"));
        assert_eq!(ear.hear("[16:15:19 INFO]: Alex issued server command: /tell Steve secret"), None);
    }

    #[test]
    fn on_plugin_servers_a_login_counts_only_once_the_server_checked_the_name() {
        let mut ear = with_two(Some(&["LuckPerms"]));
        // Nothing on the sign-in thread about Host: counted as on, but it proves nothing.
        assert_eq!(main(&mut ear, "Host[/127.0.0.1:6000] logged in with entity id 9 at ([world]0.0, 64.0, 0.0)"), None);
        assert_eq!(ear.hear("[16:15:19 INFO]: Eve[/127.0.0.1:6001] logged in with entity id 9 at ([world]0.0, 64.0, 0.0)"), None);
    }

    // ── The game's log ──

    fn in_game(ear: &mut GameEar, tag: &str, content: &str) -> Option<(String, String, bool)> {
        match ear.hear(&format!("[14:06:39] [Render thread/INFO]: {tag}[CHAT] {content}")) {
            Some(InGame::Chat { address, spoken }) => {
                assert_eq!(address, "play.example.net");
                Some((spoken.player, spoken.text, spoken.action))
            }
            None => None,
            other => panic!("{other:?}"),
        }
    }

    fn playing() -> GameEar {
        let mut ear = GameEar::new("Alex");
        assert_eq!(ear.hear("[14:06:30] [Render thread/INFO]: Connecting to play.example.net, 25565"), Some(InGame::Joined { address: ear_address(&ear) }));
        ear
    }

    fn ear_address(_: &GameEar) -> String {
        crate::servers::connecting_to("Connecting to play.example.net, 25565").unwrap()
    }

    #[test]
    fn hears_public_chat_in_the_games_own_log() {
        let mut ear = playing();
        let said = |player: &str, text: &str| Some((player.to_string(), text.to_string(), false));
        assert_eq!(in_game(&mut ear, "", "<Steve> hi"), said("Steve", "hi"));
        assert_eq!(in_game(&mut ear, "[Not Secure] ", "<Steve> hi"), said("Steve", "hi"));
        assert_eq!(in_game(&mut ear, "[System] ", "[Wisp] <Cleo> from Wisp"), said("Cleo", "from Wisp"));
        assert_eq!(in_game(&mut ear, "[Not Secure] ", "* Steve waves"), Some(("Steve".into(), "waves".into(), true)));
        // Ranks, once someone known has used one.
        assert_eq!(in_game(&mut ear, "[System] ", "[VIP] Steve: hi"), said("Steve", "hi"));
        assert_eq!(in_game(&mut ear, "[System] ", "[VIP] Dana: hi"), said("Dana", "hi"));
    }

    #[test]
    fn never_takes_private_or_server_messages_from_the_games_log() {
        let mut ear = playing();
        in_game(&mut ear, "", "<Steve> hi");
        for content in [
            "You whisper to Steve: secret",
            "Steve whispers to you: secret",
            "[Steve -> me] secret",
            "[me -> Steve] secret",
            "Steve -> you: secret",
            "From Steve: secret",
            "To Steve: secret",
            "-> [Red] <Alex> secret",
            "[Red] <Steve> secret",
            "[Party] Steve: secret",
            "[Staff] Steve: secret",
            "Steve joined the game",
            "Steve has made the advancement [Stone Age]",
            "Steve was slain by Zombie",
            "Price: 5",
            "Welcome to the server!",
            "[Server] restarting soon",
        ] {
            assert_eq!(in_game(&mut ear, "[System] ", content), None, "{content}");
        }
        // In a world of one's own, or on the title screen, there's no server to list it under.
        assert_eq!(ear.hear("[14:09:00] [Server thread/INFO]: Starting integrated minecraft server version 26.4.1"), Some(InGame::Left));
        assert_eq!(ear.server(), None);
        assert_eq!(ear.hear("[14:09:39] [Render thread/INFO]: [CHAT] <Steve> hi"), None);
    }
}

//! Following the chat of a server a friend hosts: when to ask their Wisp for it, what its answers
//! mean, and what's shown. The computer's Wisp does this, and so does a phone with an account of
//! its own.

use serde::Serialize;

use super::batch::RENEW_EVERY_MS;
use super::{ChatLine, Kept, ServerChats, say};
use crate::social::Delivery;

/// How long the host's Wisp has to answer before Wisp says it isn't.
pub const ANSWER_WITHIN_MS: i64 = 20_000;
/// How long a message waits for the host's word on it.
pub const SAID_WITHIN: std::time::Duration = std::time::Duration::from_secs(25);
/// How often a host that said no is asked again, with the chat on screen.
const STOPPED_EVERY_MS: i64 = 45 * 1000;
/// How often friends' servers are looked over (asks are renewed far less often).
pub const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(10);
/// Starts the ids of lines read off the game on a friend's server, for want of the host's. The host
/// doesn't know those ids, and brings the same lines with its own once it answers.
pub const OFF_THE_GAME: &str = "game-";
/// How far apart the host's and the game's word on one line can be.
const SAME_LINE_MS: i64 = 2 * 60 * 1000;

/// What a friend's Wisp said about following a server of theirs.
#[derive(Default, Clone, Debug)]
pub struct Following {
    asked_at: Option<i64>,
    answered_at: Option<i64>,
    /// Asked as open on screen.
    open: bool,
    /// The server was up when last looked at.
    up: bool,
    /// Who the host knows us as there.
    pub player: Option<String>,
    /// Why we can't read it, and why we can't write (in the host's words).
    pub refused: Option<String>,
    pub quiet: Option<String>,
    /// What to say in the game to show who we are there, playing on a phone.
    pub proof: Option<String>,
}

/// A host's answer, apart from the lines.
#[derive(Default, Clone, Debug)]
pub struct Answer {
    pub player: Option<String>,
    pub refused: Option<String>,
    pub quiet: Option<String>,
    pub proof: Option<String>,
}

/// The friend's server as far as it's known, for saying why nothing can be sent there.
pub struct Server<'a> {
    pub name: &'a str,
    pub host: &'a str,
    pub host_on: bool,
    /// "running", "starting" or "stopped".
    pub state: &'a str,
}

impl Following {
    /// Asked, and nothing came back.
    pub fn silent(&self, now: i64) -> bool {
        self.asked_at.is_some_and(|asked| self.answered_at.is_none_or(|answered| answered < asked) && now - asked > ANSWER_WITHIN_MS)
    }

    /// Whether to ask the host now (noted as asked), and whether it has just turned out not to
    /// answer. `quietly`: only what's opened may tell the host we're here.
    pub fn look(&mut self, up: bool, open: bool, quietly: bool, now: i64) -> (bool, bool) {
        let since = self.asked_at.map_or(i64::MAX, |at| now - at);
        // Came up, opened or closed: at once. Otherwise when the last ask is running out. One
        // that isn't up is asked only when it's opened, for what was said before.
        let ask = if up {
            // Told we cannot write or read, the host is asked more often: a mute ends by itself.
            let stopped = open && (self.quiet.is_some() || self.refused.is_some());
            !self.up || open != self.open || since > if stopped { STOPPED_EVERY_MS } else { RENEW_EVERY_MS }
        } else {
            open && (!self.open || since > RENEW_EVERY_MS)
        };
        let ask = ask && (open || !quietly);
        let newly_silent = self.silent(now) && since < ANSWER_WITHIN_MS + 2 * LOOK_EVERY.as_millis() as i64;
        self.up = up;
        if ask || !open {
            self.open = open;
        }
        if ask {
            self.asked_at = Some(now);
        }
        (ask, newly_silent)
    }

    /// The host answered. None when it was never asked: a friend can't put servers on our list.
    /// Otherwise whether anything but the lines is different now.
    pub fn answered(&mut self, answer: Answer, now: i64) -> Option<bool> {
        self.asked_at?;
        let answer = Answer { refused: answer.refused.map(|why| hosts_words(&why)), quiet: answer.quiet.map(|why| hosts_words(&why)), ..answer };
        let changed = self.answered_at.is_none() || self.silent(now) || self.player != answer.player || self.refused != answer.refused || self.quiet != answer.quiet || self.proof != answer.proof;
        self.answered_at = Some(now);
        Answer { player: self.player, refused: self.refused, quiet: self.quiet, proof: self.proof } = answer;
        Some(changed)
    }

    /// Why nothing can be sent there now, if nothing can.
    pub fn why(&self, server: &Server, now: i64) -> Option<String> {
        let Server { name, host, .. } = server;
        if !server.host_on {
            Some(format!("{host} is offline, and messages to {name} go through their Wisp."))
        } else if self.silent(now) {
            Some(format!("{host}'s Wisp isn't answering, so nothing can be sent right now. It may need an update."))
        } else if let Some(refused) = &self.refused {
            Some(match &self.proof {
                Some(number) => format!("{refused} If you play there on a phone, say {number} in the game's chat once instead."),
                None => refused.clone(),
            })
        } else if server.state == "starting" {
            Some(format!("{name} is starting. You can write once it's up."))
        } else if server.state == "stopped" {
            Some(format!("{name} isn't running right now."))
        } else {
            self.quiet.clone()
        }
    }
}

/// Why the host's Wisp won't, as it's shown here. It's another computer's text where Wisp's own
/// would be: short, plain, and never sending anyone to a website.
pub fn hosts_words(why: &str) -> String {
    let words: String = say::visible(why).chars().take(200).collect();
    let lower = words.to_lowercase();
    if words.is_empty() || ["://", "www.", ".com", ".gg", ".net"].iter().any(|link| lower.contains(link)) { "The host's Wisp said no, without a reason Wisp can show.".into() } else { words }
}

/// The last line that came from the host, which is where it goes on from.
pub fn last_from_host(lines: &[Kept]) -> Option<String> {
    lines.iter().rev().find(|kept| kept.delivery.is_none() && !kept.line.id.starts_with(OFF_THE_GAME)).map(|kept| kept.line.id.clone())
}

/// Lines read off the game that the host has now brought too, one for each of its own.
pub fn brought_again(kept: &[Kept], arrived: &[ChatLine]) -> Vec<String> {
    let mut again: Vec<String> = Vec::new();
    for line in arrived {
        let same = kept.iter().find(|kept| {
            kept.line.id.starts_with(OFF_THE_GAME)
                && kept.line.player.eq_ignore_ascii_case(&line.player)
                && kept.line.text == line.text
                && (kept.line.at - line.at).abs() < SAME_LINE_MS
                && !again.contains(&kept.line.id)
        });
        again.extend(same.map(|kept| kept.line.id.clone()));
    }
    again
}

/// The host's lines as they're kept here. `player` is who we are there.
pub fn kept(lines: Vec<ChatLine>, player: Option<&str>, now: i64) -> Vec<Kept> {
    lines
        .into_iter()
        .map(|line| {
            let mine = player.is_some_and(|player| player.eq_ignore_ascii_case(&line.player));
            // Only our own lines can take the place of what we're waiting to hear about.
            Kept { line: ChatLine { sent_as: line.sent_as.clone().filter(|_| mine), at: line.at.min(now), ..line }, mine, delivery: None, problem: None }
        })
        .collect()
}

/// The host's word on something we said: said, or why not. False when it wasn't ours.
pub fn settle(chats: &mut ServerChats, conversation: &str, id: &str, line: Option<ChatLine>, error: Option<String>) -> bool {
    // Only about something we said: anything else would fill up memory.
    if chats.entry(conversation).is_none() || !chats.lines(conversation).iter().any(|kept| kept.mine && kept.line.id == id) {
        return false;
    }
    match line {
        // Its own id says which of ours it is, whatever the host put in it.
        Some(line) => {
            let line = ChatLine { sent_as: Some(id.to_string()), wisp: true, ..line };
            chats.add(conversation, vec![Kept { line, mine: true, delivery: None, problem: None }]);
        }
        None => {
            let problem = error.map(|why| hosts_words(&why)).unwrap_or_else(|| "The host's Wisp didn't say why.".into());
            failed(chats, conversation, id, &problem);
        }
    }
    true
}

/// One of ours didn't go, and why. One that got through meanwhile stays as it is (false).
pub fn failed(chats: &mut ServerChats, conversation: &str, id: &str, problem: &str) -> bool {
    let waiting = chats.lines(conversation).iter().any(|kept| kept.line.id == id && kept.delivery == Some(Delivery::Sending));
    if waiting {
        chats.change(conversation, id, |kept| {
            kept.delivery = Some(Delivery::Failed);
            kept.problem = Some(problem.to_string());
        });
    }
    waiting
}

/// Something of ours on its way: kept as sending. Gives back its id.
pub fn sending(chats: &mut ServerChats, conversation: &str, player: String, text: &str, now: i64) -> String {
    let id = crate::journal::new_id(now);
    let line = ChatLine { id: id.clone(), player, text: text.to_string(), at: now, action: false, wisp: true, sent_as: None };
    chats.add(conversation, vec![Kept { line, mine: true, delivery: Some(Delivery::Sending), problem: None }]);
    chats.mark_read(conversation);
    id
}

/// One of ours that didn't go is sent again: its text. It keeps its id, so if the host said it
/// already and only its answer got lost, it isn't said twice.
pub fn again(chats: &mut ServerChats, conversation: &str, id: &str) -> Option<String> {
    let text = chats.lines(conversation).iter().find(|kept| kept.mine && kept.line.id == id && kept.delivery == Some(Delivery::Failed)).map(|kept| kept.line.text.clone())?;
    chats.change(conversation, id, |kept| {
        kept.delivery = Some(Delivery::Sending);
        kept.problem = None;
    });
    Some(text)
}

/// A line as the chat view shows it (the shape of social's ChatMessage, and a little more).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerMessage {
    id: String,
    /// "me", or "mc:<player>".
    from: String,
    text: String,
    at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    delivery: Option<Delivery>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    action: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    via_wisp: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<String>,
}

pub fn shown(kept: &Kept) -> ServerMessage {
    ServerMessage {
        id: kept.line.id.clone(),
        from: if kept.mine { "me".into() } else { format!("mc:{}", kept.line.player) },
        text: kept.line.text.clone(),
        at: kept.line.at,
        delivery: kept.delivery,
        action: kept.line.action,
        via_wisp: kept.line.wisp,
        problem: kept.problem.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: &str, player: &str, text: &str, at: i64) -> ChatLine {
        ChatLine { id: id.into(), player: player.into(), text: text.into(), at, action: false, wisp: false, sent_as: None }
    }

    fn kept(line: ChatLine, delivery: Option<Delivery>) -> Kept {
        Kept { line, mine: delivery.is_some(), delivery, problem: None }
    }

    #[test]
    fn a_host_is_silent_only_after_a_while_without_a_word() {
        let mut follow = Following::default();
        assert!(!follow.silent(1_000_000), "never asked");
        follow.asked_at = Some(1_000_000);
        assert!(!follow.silent(1_000_000 + ANSWER_WITHIN_MS), "still has time");
        assert!(follow.silent(1_000_001 + ANSWER_WITHIN_MS));
        follow.answered_at = Some(1_000_500);
        assert!(!follow.silent(1_000_000 + 10 * ANSWER_WITHIN_MS), "it answered");
        // An answer from before the last ask doesn't speak for it.
        follow.asked_at = Some(2_000_000);
        assert!(follow.silent(2_000_001 + ANSWER_WITHIN_MS));
    }

    #[test]
    fn a_host_is_asked_when_it_matters() {
        let mut follow = Following::default();
        let start = 1_000_000;
        assert_eq!(follow.answered(Answer::default(), start), None, "nobody asked it");
        assert!(!follow.look(false, false, false, start).0, "it isn't up");
        assert!(!follow.look(true, false, true, start).0, "not while we appear offline");
        assert!(follow.look(true, false, false, start).0, "never asked yet");
        assert!(!follow.look(true, false, false, start + 1000).0, "just asked");
        assert!(follow.look(true, true, true, start).0, "opened");
        assert_eq!(follow.answered(Answer { refused: Some("Join once.".into()), proof: Some("4821".into()), ..Answer::default() }, start + 100), Some(true));
        assert!(!follow.look(true, true, false, start + 1000).0);
        assert!(follow.look(true, true, false, start + 1 + STOPPED_EVERY_MS).0, "a no may turn into a yes");
        let server = Server { name: "Isles", host: "Fox", host_on: true, state: "running" };
        assert!(follow.why(&server, start + 200).is_some_and(|why| why.contains("4821")));
        assert_eq!(follow.answered(Answer { player: Some(".Bee".into()), ..Answer::default() }, start + 2 + STOPPED_EVERY_MS), Some(true));
        assert_eq!(follow.why(&server, start + 3 + STOPPED_EVERY_MS), None);
        assert!(!follow.look(true, true, false, start + 2 * STOPPED_EVERY_MS + 10).0);
        assert!(follow.look(true, true, false, start + STOPPED_EVERY_MS + RENEW_EVERY_MS + 10).0, "asks run out");
    }

    #[test]
    fn asks_go_on_from_the_hosts_own_last_line() {
        let lines = [
            kept(line("a", "Bob", "hi", 1), None),
            kept(line("game-b", "Bob", "read off the game", 2), None),
            kept(line("c", "Alex", "not there yet", 3), Some(Delivery::Sending)),
        ];
        assert_eq!(last_from_host(&lines).as_deref(), Some("a"));
        assert_eq!(last_from_host(&lines[1..]), None);
    }

    #[test]
    fn what_the_game_already_showed_isnt_shown_twice() {
        let lines = [
            kept(line("game-1", "Bob", "gg", 10_000), None),
            kept(line("game-2", "Bob", "gg", 11_000), None),
            kept(line("game-3", "Cleo", "gg", 11_000), None),
            kept(line("host-0", "Bob", "gg", 9_000), None),
            kept(line("game-4", "Bob", "gg", 11_000 + SAME_LINE_MS), None),
        ];
        // One for one, by who and what, and near in time.
        assert_eq!(brought_again(&lines, &[line("h1", "bob", "gg", 10_100)]), ["game-1"]);
        assert_eq!(brought_again(&lines, &[line("h1", "Bob", "gg", 10_100), line("h2", "Bob", "gg", 10_900)]), ["game-1", "game-2"]);
        assert!(brought_again(&lines, &[line("h1", "Bob", "gg!", 10_100)]).is_empty());
    }
}

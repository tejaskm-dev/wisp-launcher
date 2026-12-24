//! Friends reading a server's chat from their own Wisp: who's watching, and which lines go to
//! each of them when. Relays are shared and free, so lines go in batches.

use super::ChatLine;

/// How long a watch lasts without being renewed, and how often a Wisp renews it.
pub const WATCH_FOR_MS: i64 = 6 * 60 * 1000;
pub const RENEW_EVERY_MS: i64 = 4 * 60 * 1000;
/// The least time between two batches to one friend: with the chat on their screen, and without.
const OPEN_EVERY_MS: i64 = 2_000;
const BACKGROUND_EVERY_MS: i64 = 30_000;
/// All of a server's open chats together get about one batch in this long: the more friends watch,
/// the longer each waits, and the more each batch holds.
const SERVER_EVERY_MS: i64 = 1_000;
/// A batch sent this recently may still be on its way, so a friend who asks again without having
/// it isn't missing it yet.
const ON_ITS_WAY_MS: i64 = 15_000;
/// The most one message carries. The size is what the lines take inside the message's own
/// wrapping, where quotes are escaped once more: encrypting it twice then makes the whole thing two
/// to two and a half times as big, and many relays take nothing over 64 KB.
const LINES_AT_ONCE: usize = 100;
const BYTES_AT_ONCE: usize = 16 * 1024;

/// One friend watching one server's chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watcher {
    pub friend: String,
    pub until: i64,
    /// They have the chat on screen: lines go within a couple of seconds, instead of in the
    /// background's half a minute or so.
    pub open: bool,
    /// The last line they have.
    pub after: Option<String>,
    pub sent_at: i64,
    /// Where they said they are when they last asked, when that isn't `after`.
    asked: Option<Asked>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Asked {
    after: Option<String>,
    /// Nothing was on its way to them, so what they say they have is all they have.
    sure: bool,
}

impl Watcher {
    /// The last line they have: what was last sent, unless they said otherwise and can be right.
    fn position(&self, lines: &[ChatLine]) -> Option<&str> {
        let Some(asked) = &self.asked else {
            return self.after.as_deref();
        };
        let find = |id: Option<&str>| id.and_then(|id| lines.iter().rposition(|line| line.id == id));
        let (sent, theirs) = (find(self.after.as_deref()), find(asked.after.as_deref()));
        let believed = match (sent, theirs) {
            // Further on than what was sent, or a batch that never arrived: from there.
            (Some(sent), Some(theirs)) => theirs > sent || asked.sure,
            (None, _) => true,
            // Nothing at all, though something was sent a while ago: they start over. A line that
            // isn't here says nothing, and mustn't bring everything again at each renewal.
            (Some(_), None) => asked.sure && asked.after.is_none(),
        };
        if believed { asked.after.as_deref() } else { self.after.as_deref() }
    }

    /// The lines they don't have yet.
    fn missing(&self, lines: &[ChatLine]) -> Vec<ChatLine> {
        since(lines, self.position(lines))
    }
}

/// The friends watching one server.
#[derive(Debug, Clone, Default)]
pub struct Watchers(pub Vec<Watcher>);

impl Watchers {
    /// A friend asks (again) for the chat after the line `after`.
    pub fn watch(&mut self, friend: &str, after: Option<String>, open: bool, now: i64) {
        let until = now + WATCH_FOR_MS;
        let Some(watcher) = self.0.iter_mut().find(|watcher| watcher.friend == friend) else {
            self.0.push(Watcher { friend: friend.to_string(), until, open, after, sent_at: 0, asked: None });
            return;
        };
        watcher.until = until;
        watcher.open = open;
        let sure = !(0..ON_ITS_WAY_MS).contains(&(now - watcher.sent_at));
        watcher.asked = (watcher.after != after).then_some(Asked { after, sure });
    }

    pub fn stop(&mut self, friend: &str) {
        self.0.retain(|watcher| watcher.friend != friend);
    }

    /// Whose lines are due now, dropping watches that ran out: each friend, with the lines to
    /// send. Counts them as sent.
    pub fn due(&mut self, lines: &[ChatLine], now: i64) -> Vec<(String, Vec<ChatLine>)> {
        for watcher in &mut self.0 {
            // The clock was set back: a watch still ends when it should.
            watcher.until = watcher.until.min(now + WATCH_FOR_MS);
        }
        self.0.retain(|watcher| now < watcher.until);
        let open_every = self.open_every();
        let mut due = Vec::new();
        for watcher in &mut self.0 {
            if ready_at(watcher, open_every, now) > now {
                continue;
            }
            let missing = watcher.missing(lines);
            if let Some(last) = missing.last() {
                watcher.after = Some(last.id.clone());
                watcher.asked = None;
                watcher.sent_at = now;
                due.push((watcher.friend.clone(), missing));
            }
        }
        due
    }

    /// When to look again (None: nobody's waiting for anything).
    pub fn next(&self, lines: &[ChatLine], now: i64) -> Option<i64> {
        let open_every = self.open_every();
        let waits = |watcher: &&Watcher| now < watcher.until && lines.last().is_some_and(|last| watcher.position(lines) != Some(last.id.as_str()));
        self.0.iter().filter(waits).map(|watcher| (ready_at(watcher, open_every, now), watcher.until)).filter(|(at, until)| at < until).map(|(at, _)| at).min()
    }

    fn open_every(&self) -> i64 {
        let open = self.0.iter().filter(|watcher| watcher.open).count() as i64;
        OPEN_EVERY_MS.max(open * SERVER_EVERY_MS)
    }
}

/// When a watcher may get their next batch: now, or once enough time has passed.
fn ready_at(watcher: &Watcher, open_every: i64, now: i64) -> i64 {
    let every = if watcher.open { open_every } else { BACKGROUND_EVERY_MS.max(open_every) };
    // Sent in the future: the clock was set back since.
    if watcher.sent_at > now { now } else { (watcher.sent_at + every).max(now) }
}

/// The lines after `after` (the most recent ones when it isn't known), oldest first, at most as
/// many as fit in one message between Wisps.
pub fn since(lines: &[ChatLine], after: Option<&str>) -> Vec<ChatLine> {
    let from = after.and_then(|after| lines.iter().rposition(|line| line.id == after)).map_or(0, |index| index + 1);
    let mut size = 0;
    let fits = lines[from..]
        .iter()
        .rev()
        .take(LINES_AT_ONCE)
        .enumerate()
        .take_while(|(index, line)| {
            size += size_of(line);
            // One line always goes, or they'd wait for it forever.
            *index == 0 || size <= BYTES_AT_ONCE
        })
        .count();
    lines[lines.len() - fits..].to_vec()
}

/// What a line takes inside a message, which is itself a piece of text in a larger one.
fn size_of(line: &ChatLine) -> usize {
    let text = serde_json::to_string(line).unwrap_or_default();
    // The comma after it, and an escape for each quote and backslash.
    text.len() + 1 + text.bytes().filter(|byte| matches!(byte, b'"' | b'\\')).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_790_000_000_000;

    fn line(id: usize) -> ChatLine {
        ChatLine { id: format!("line-{id}"), player: "Alex".into(), text: format!("message {id}"), at: NOW, action: false, wisp: false, sent_as: None }
    }

    fn lines(count: usize) -> Vec<ChatLine> {
        (1..=count).map(line).collect()
    }

    fn after(id: usize) -> Option<String> {
        Some(format!("line-{id}"))
    }

    /// The numbers of the lines each friend gets.
    fn got(due: Vec<(String, Vec<ChatLine>)>) -> Vec<(String, Vec<usize>)> {
        due.into_iter().map(|(friend, lines)| (friend, lines.iter().map(|line| line.id[5..].parse().unwrap()).collect())).collect()
    }

    #[test]
    fn with_the_chat_open_a_first_line_goes_at_once_and_the_rest_wait_two_seconds() {
        let mut watchers = Watchers::default();
        watchers.watch("alex", after(1), true, NOW);
        assert_eq!((watchers.due(&lines(1), NOW), watchers.next(&lines(1), NOW)), (vec![], None), "nothing new");
        assert_eq!(watchers.next(&lines(2), NOW), Some(NOW));
        assert_eq!(got(watchers.due(&lines(2), NOW)), [("alex".to_string(), vec![2])]);
        // Three more within the two seconds go together.
        assert_eq!(watchers.due(&lines(3), NOW + 500), vec![]);
        assert_eq!(watchers.next(&lines(3), NOW + 500), Some(NOW + 2000));
        assert_eq!(watchers.due(&lines(5), NOW + 1999), vec![]);
        assert_eq!(got(watchers.due(&lines(5), NOW + 2000)), [("alex".to_string(), vec![3, 4, 5])]);
        assert_eq!(watchers.next(&lines(5), NOW + 2000), None);
        // Quiet for a while: the next one goes at once again.
        assert_eq!(got(watchers.due(&lines(6), NOW + 9000)), [("alex".to_string(), vec![6])]);
    }

    #[test]
    fn in_the_background_lines_go_every_half_a_minute_until_the_chat_is_opened() {
        let mut watchers = Watchers::default();
        watchers.watch("alex", None, false, NOW);
        assert_eq!(got(watchers.due(&lines(2), NOW)), [("alex".to_string(), vec![1, 2])]);
        assert_eq!(watchers.next(&lines(3), NOW + 1), Some(NOW + 30_000));
        assert_eq!(watchers.due(&lines(3), NOW + 29_999), vec![]);
        watchers.watch("alex", after(2), true, NOW + 10_000);
        assert_eq!(watchers.next(&lines(3), NOW + 10_000), Some(NOW + 10_000));
        assert_eq!(got(watchers.due(&lines(3), NOW + 10_000)), [("alex".to_string(), vec![3])]);
    }

    #[test]
    fn a_watch_runs_out_unless_its_renewed() {
        let mut watchers = Watchers::default();
        watchers.watch("alex", after(1), true, NOW);
        watchers.watch("bob", after(1), true, NOW);
        watchers.watch("alex", after(1), true, NOW + RENEW_EVERY_MS);
        assert_eq!(got(watchers.due(&lines(2), NOW + WATCH_FOR_MS)), [("alex".to_string(), vec![2])]);
        assert_eq!(watchers.0.len(), 1);
        assert_eq!(watchers.next(&lines(3), NOW + RENEW_EVERY_MS + WATCH_FOR_MS), None, "too late for it");
        // A batch that would come after the end isn't waited for.
        watchers.watch("alex", after(2), false, NOW + WATCH_FOR_MS);
        watchers.0[0].until = NOW + WATCH_FOR_MS + 10_000;
        assert_eq!(watchers.next(&lines(3), NOW + WATCH_FOR_MS + 1), None);
        watchers.stop("alex");
        assert!(watchers.0.is_empty());
    }

    #[test]
    fn asking_again_neither_skips_lines_nor_brings_them_all_back() {
        // How long after lines 1 to 5 were sent they ask again, what they say they have, and what
        // they get once line 6 is said.
        let table = [
            ("they have what was sent", 60_000, after(5), vec![6]),
            ("it crossed with the batch", 1_000, after(3), vec![6]),
            ("the first batch hasn't reached them", 1_000, None, vec![6]),
            ("the batch got lost", 60_000, after(3), vec![4, 5, 6]),
            ("they have none of it", 60_000, None, vec![1, 2, 3, 4, 5, 6]),
            ("a line nobody here knows", 60_000, Some("else".into()), vec![6]),
            ("a line nobody here knows, right after", 1_000, Some("else".into()), vec![6]),
        ];
        for (which, later, said, expected) in table {
            let mut watchers = Watchers::default();
            watchers.watch("alex", None, true, NOW);
            assert_eq!(got(watchers.due(&lines(5), NOW))[0].1, [1, 2, 3, 4, 5]);
            watchers.watch("alex", said, true, NOW + later);
            assert_eq!(got(watchers.due(&lines(6), NOW + later + 2000)), [("alex".to_string(), expected)], "{which}");
            assert_eq!(watchers.due(&lines(6), NOW + later + 9000), vec![], "{which}: only once");
        }
        // Further on than what was sent (their own message came back to them with its answer).
        let mut watchers = Watchers::default();
        watchers.watch("alex", None, true, NOW);
        watchers.due(&lines(5), NOW);
        watchers.watch("alex", after(6), true, NOW + 500);
        assert_eq!(watchers.next(&lines(6), NOW + 500), None);
        assert_eq!(got(watchers.due(&lines(7), NOW + 2000)), [("alex".to_string(), vec![7])]);
    }

    #[test]
    fn a_batch_that_got_lost_is_sent_again_without_waiting_for_a_new_line() {
        let mut watchers = Watchers::default();
        watchers.watch("alex", None, true, NOW);
        watchers.due(&lines(5), NOW);
        watchers.watch("alex", after(3), true, NOW + 60_000);
        assert_eq!(watchers.next(&lines(5), NOW + 60_000), Some(NOW + 60_000));
        assert_eq!(got(watchers.due(&lines(5), NOW + 60_000)), [("alex".to_string(), vec![4, 5])]);
    }

    #[test]
    fn a_busy_server_with_many_watching_sends_bigger_batches_not_more() {
        // Ten friends with the chat open, five more in the background, ten lines a second for two
        // minutes.
        let mut watchers = Watchers::default();
        for friend in 0..15 {
            watchers.watch(&format!("friend-{friend}"), after(1), friend < 10, NOW);
        }
        let all = lines(1201);
        let (mut sent, mut received) = (0, vec![1; 15]);
        for tenth in 0..1200_usize {
            for (friend, lines) in watchers.due(&all[..tenth + 2], NOW + tenth as i64 * 100) {
                let friend: usize = friend[7..].parse().unwrap();
                sent += 1;
                if friend < 10 {
                    assert_eq!(lines[0].id, format!("line-{}", received[friend] + 1), "nothing skipped");
                }
                received[friend] = lines.last().unwrap().id[5..].parse().unwrap();
            }
        }
        // 12 rounds of the ten, and 4 of the five; one friend alone would get 60.
        assert_eq!(sent, 12 * 10 + 4 * 5);
        let mut alone = Watchers::default();
        alone.watch("alex", after(1), true, NOW);
        assert_eq!((0..1200_usize).filter(|tenth| !alone.due(&all[..tenth + 2], NOW + *tenth as i64 * 100).is_empty()).count(), 60);
    }

    #[test]
    fn a_clock_set_back_stops_nothing_and_keeps_nobody_watching_for_longer() {
        let mut watchers = Watchers::default();
        watchers.watch("alex", after(1), true, NOW);
        watchers.due(&lines(2), NOW);
        let earlier = NOW - 3_600_000;
        assert_eq!(watchers.next(&lines(3), earlier), Some(earlier));
        assert_eq!(got(watchers.due(&lines(3), earlier)), [("alex".to_string(), vec![3])]);
        assert_eq!(watchers.due(&lines(4), earlier + WATCH_FOR_MS), vec![]);
        assert!(watchers.0.is_empty());
    }

    #[test]
    fn since_gives_what_comes_after_and_the_newest_when_it_cant_tell() {
        let ids = |lines: Vec<ChatLine>| lines.iter().map(|line| line.id[5..].parse::<usize>().unwrap()).collect::<Vec<_>>();
        assert_eq!(ids(since(&lines(5), Some("line-3"))), [4, 5]);
        assert_eq!(ids(since(&lines(5), Some("line-5"))), Vec::<usize>::new());
        assert_eq!(ids(since(&[], None)), Vec::<usize>::new());
        assert_eq!(ids(since(&lines(5), None)), [1, 2, 3, 4, 5]);
        for unsure in [None, Some("gone")] {
            assert_eq!(ids(since(&lines(500), unsure)), (401..=500).collect::<Vec<_>>());
        }
        assert_eq!(ids(since(&lines(500), Some("line-2"))), (401..=500).collect::<Vec<_>>(), "too many: the newest");
    }

    #[test]
    fn a_full_message_still_fits_through_the_relays() {
        use nostr::prelude::{Keys, PublicKey};
        let (host, friend) = (Keys::generate(), Keys::generate());
        let to: PublicKey = friend.public_key();
        // Long messages of plain letters, of quotes (escaped over and over), and of four-byte letters.
        for text in ["a".repeat(256), "\"\\".repeat(128), "\u{1F600}".repeat(256), "hi".into()] {
            let lines: Vec<ChatLine> = (0..500).map(|id| ChatLine { text: text.clone(), wisp: true, sent_as: Some(format!("01JFQ{id:021}")), ..line(id) }).collect();
            let batch = since(&lines, None);
            assert!(batch.len() >= 10 && batch.last() == lines.last(), "{} of {text:.4}", batch.len());
            let message = crate::social::Message::ServerChatLines { server_id: "s".repeat(64), lines: batch, player: Some("A".repeat(16)), refused: None, quiet: Some("\"".repeat(200)), proof: Some("4821".into()) };
            let wrapped = crate::social::wrap(&host, &to, &message).unwrap();
            assert!(serde_json::to_string(&wrapped).unwrap().len() < 64 * 1024, "{text:.4}");
            assert_eq!(crate::social::unwrap(&friend, &wrapped).unwrap().message, message);
        }
        // One line too long for any message goes alone.
        let huge = [line(1), ChatLine { text: "a".repeat(20_000), ..line(2) }];
        assert_eq!(since(&huge, None).len(), 1);
    }
}

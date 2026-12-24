//! Who may read a server's chat from their own Wisp, and who may speak: decided on the host's
//! computer, never on the word of whoever asks.

use serde::{Deserialize, Serialize};

use super::mutes::Mute;

/// Which Minecraft player a friend is on a server, and how the host's Wisp knows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bound {
    /// The friend's code.
    pub friend: String,
    pub player: String,
    /// Mojang vouched for the name when they logged in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checked: bool,
    pub at: i64,
}

/// The friends whose players the host's Wisp has seen log in over their own link.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Players(pub Vec<Bound>);

impl Players {
    /// A friend logged in as `player` over their own link. False when the name is someone else's:
    /// `taken` (the host's own names, and names roles tie to another friend), or another friend's
    /// already (unless Mojang vouched for this login and not for theirs).
    pub fn saw(&mut self, friend: &str, player: &str, checked: bool, taken: &[String], now: i64) -> bool {
        // The server only writes names it let in, but this one goes into a console command later.
        if player.len() > 16 || !super::say::is_name(player) {
            return false;
        }
        let same = |name: &str| name.eq_ignore_ascii_case(player);
        if taken.iter().any(|name| same(name)) {
            // Someone else's now, even if it was this friend's before.
            self.0.retain(|bound| !(bound.friend == friend && same(&bound.player)));
            return false;
        }
        if self.0.iter().any(|bound| bound.friend != friend && same(&bound.player) && (bound.checked || !checked)) {
            return false;
        }
        // Once vouched for, a name stays so for as long as they keep it.
        let checked = checked || self.0.iter().any(|bound| bound.friend == friend && same(&bound.player) && bound.checked);
        // They were here from the first time on.
        let now = self.0.iter().find(|bound| bound.friend == friend && same(&bound.player)).map_or(now, |bound| bound.at);
        self.0.retain(|bound| bound.friend != friend && !same(&bound.player));
        self.0.push(Bound { friend: friend.to_string(), player: player.to_string(), checked, at: now });
        true
    }

    /// The player this friend is, if the server ever let them in.
    pub fn of(&self, friend: &str) -> Option<&str> {
        self.0.iter().find(|bound| bound.friend == friend).map(|bound| bound.player.as_str())
    }

    pub fn bound(&self, friend: &str) -> Option<&Bound> {
        self.0.iter().find(|bound| bound.friend == friend)
    }

    pub fn forget(&mut self, friend: &str) {
        self.0.retain(|bound| bound.friend != friend);
    }
}

/// How long a number to say in the game is good for.
const PROOF_FOR_MS: i64 = 30 * 60 * 1000;

/// Friends who come on a phone don't come over their own link, so nothing says which player they
/// are. Their Wisp shows them a number to say once in the server's chat: whoever says it is them.
/// Only phone players count (a name with Floodgate's dot): everyone else has the link.
#[derive(Debug, Default)]
pub struct Proofs(Vec<(String, String, i64)>);

impl Proofs {
    /// The number a friend has to say: the same one for as long as it's good.
    pub fn ask(&mut self, friend: &str, now: i64) -> String {
        self.0.retain(|(.., at)| now - at < PROOF_FOR_MS);
        if let Some((_, number, _)) = self.0.iter().find(|(known, ..)| known == friend) {
            return number.clone();
        }
        let number = loop {
            let number = (1000 + rand_core::RngCore::next_u32(&mut rand_core::OsRng) % 9000).to_string();
            if !self.0.iter().any(|(_, known, _)| *known == number) {
                break number;
            }
        };
        self.0.push((friend.to_string(), number.clone(), now));
        number
    }

    /// Someone said something: the friend it shows them to be, if it was a number we gave out.
    pub fn heard(&mut self, player: &str, text: &str, now: i64) -> Option<String> {
        if !player.starts_with('.') {
            return None;
        }
        let at = self.0.iter().position(|(_, number, at)| number == text.trim() && now - at < PROOF_FOR_MS)?;
        Some(self.0.remove(at).0)
    }

    pub fn forget(&mut self, friend: &str) {
        self.0.retain(|(known, ..)| known != friend);
    }
}

/// Everything the host's Wisp knows about a friend asking for a server's chat.
#[derive(Debug, Clone, Default)]
pub struct Standing {
    /// The host shares this server's chat with friends.
    pub shared: bool,
    /// The server is open to them (friends join, invited, or a role on it).
    pub invited: bool,
    pub running: bool,
    /// Their player here, once known.
    pub player: Option<String>,
    /// The name they play under when it's someone else's here.
    pub clash: Option<String>,
    pub banned: bool,
    pub whitelist_on: bool,
    /// On the whitelist, or an operator (whom the whitelist lets by).
    pub whitelisted: bool,
    /// The host doesn't let this player speak from Wisp.
    pub silenced: bool,
    pub mute: Mute,
}

/// Why not. `Display` is what the friend reads.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("This server isn't open to you. Ask whoever hosts it to invite you.")]
    NotInvited,
    #[error("The host keeps this server's chat in the game, so you can't follow it from Wisp.")]
    NotShared,
    #[error("Join the server once from Wisp's Friends page, so the host's Wisp knows which player you are.")]
    NotSeenYet,
    #[error("The name {0} is already someone else's here. Ask the host to give you a role, which says who you are.")]
    NameTaken(String),
    #[error("{0} keeps this server's bans in a way Wisp can't check, so you can only follow the chat in the game.")]
    CantTellBans(String),
    #[error("You're banned from this server.")]
    Banned,
    #[error("You're not on this server's whitelist. Ask the host to add you.")]
    NotWhitelisted,
    #[error("The host turned off writing from Wisp for you here. You can still write in the game.")]
    Silenced,
    /// Until then (Unix milliseconds, by the host's clock), or for good.
    #[error("You're muted on this server{}.", if .until.is_some() { " for now" } else { "" })]
    Muted { until: Option<i64> },
    #[error("{by} can mute players on this server in a way Wisp can't check, so you can only write in the game.")]
    CantTell { by: String },
    #[error("The server isn't running, so nobody would see it. You can write once it's up.")]
    NotRunning,
}

/// Whether they may read the chat, and as which player.
pub fn may_read(standing: &Standing) -> Result<String, Refusal> {
    // Someone it isn't open to hears just that, and nothing about the server.
    if !standing.invited {
        return Err(Refusal::NotInvited);
    }
    if !standing.shared {
        return Err(Refusal::NotShared);
    }
    let player = standing.player.clone().filter(|player| !player.is_empty()).ok_or_else(|| standing.clash.clone().map_or(Refusal::NotSeenYet, Refusal::NameTaken))?;
    if standing.banned {
        return Err(Refusal::Banned);
    }
    // LiteBans, AdvancedBan and the like keep bans to themselves, as they do mutes.
    if let Mute::CantTell { by } = &standing.mute
        && (by.to_ascii_lowercase().contains("ban") || by.to_ascii_lowercase().contains("punish"))
    {
        return Err(Refusal::CantTellBans(by.clone()));
    }
    if standing.whitelist_on && !standing.whitelisted {
        return Err(Refusal::NotWhitelisted);
    }
    Ok(player)
}

/// Whether they may speak, and as which player.
pub fn may_speak(standing: &Standing) -> Result<String, Refusal> {
    let player = may_read(standing)?;
    // What lasts comes first: waiting for the server to start wouldn't help someone muted.
    if standing.silenced {
        return Err(Refusal::Silenced);
    }
    match &standing.mute {
        Mute::None => {}
        Mute::Muted { until } => return Err(Refusal::Muted { until: *until }),
        Mute::CantTell { by } => return Err(Refusal::CantTell { by: by.clone() }),
    }
    if !standing.running {
        return Err(Refusal::NotRunning);
    }
    Ok(player)
}

/// How many messages can go at once, and how long each takes to earn back.
const BURST: i64 = 8;
const MESSAGE_MS: i64 = 1000;

/// How fast one friend may send: a burst, then about a message a second.
#[derive(Debug, Clone, Default)]
pub struct Pace {
    /// Time still to be earned back.
    owed: i64,
    at: i64,
}

impl Pace {
    /// Takes one message's worth. False: too fast.
    pub fn take(&mut self, now: i64) -> bool {
        // A clock set back earns nothing, and doesn't lock anyone out until it catches up.
        self.owed = (self.owed - now.saturating_sub(self.at).max(0)).max(0);
        self.at = now;
        if self.owed + MESSAGE_MS > BURST * MESSAGE_MS {
            return false;
        }
        self.owed += MESSAGE_MS;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_number_said_in_the_game_shows_who_a_phone_player_is() {
        let mut proofs = Proofs::default();
        let number = proofs.ask("npub1fox", 0);
        assert_eq!(number.len(), 4);
        assert_eq!(proofs.ask("npub1fox", 1000), number, "the same one while it's good");
        let other = proofs.ask("npub1bee", 1000);
        assert_ne!(other, number);
        // Nobody with a computer needs it, so their saying it means nothing.
        assert_eq!(proofs.heard("Fox", &number, 2000), None);
        assert_eq!(proofs.heard(".Mr_Fox", "hello", 2000), None);
        assert_eq!(proofs.heard(".Mr_Fox", &format!(" {number} "), 2000).as_deref(), Some("npub1fox"));
        assert_eq!(proofs.heard(".Mr_Bee", &number, 2000), None, "only once");
        assert_eq!(proofs.heard(".Mr_Bee", &other, 1000 + PROOF_FOR_MS), None, "not forever");

        let mut players = Players::default();
        assert!(players.saw("npub1fox", ".Mr_Fox", false, &[], 1));
        assert!(!players.saw("npub1bee", ".mr_fox", false, &[], 2));
        assert!(!players.saw("npub1bee", "..x", false, &[], 2) && !players.saw("npub1bee", ".", false, &[], 2));
    }

    #[test]
    fn the_first_friend_to_hold_a_name_keeps_it() {
        let mut players = Players::default();
        assert_eq!(players.of("npub1alex"), None);
        assert!(players.saw("npub1alex", "Alex", false, &[], 1));
        assert_eq!(players.of("npub1alex"), Some("Alex"));
        // Nobody checks names on this server, so anyone can type Alex's.
        for name in ["Alex", "alex", "ALEX"] {
            assert!(!players.saw("npub1eve", name, false, &[], 2), "{name}");
        }
        assert_eq!((players.of("npub1alex"), players.of("npub1eve")), (Some("Alex"), None));
        // Alex's own next login changes nothing but how it's written.
        assert!(players.saw("npub1alex", "alex", false, &[], 3));
        assert_eq!(players.0, vec![Bound { friend: "npub1alex".into(), player: "alex".into(), checked: false, at: 1 }]);
    }

    #[test]
    fn a_friend_is_one_player_at_a_time_the_latest() {
        let mut players = Players::default();
        assert!(players.saw("npub1alex", "Alex", false, &[], 1));
        assert!(players.saw("npub1alex", "Alexandra", false, &[], 2));
        assert_eq!((players.of("npub1alex"), players.0.len()), (Some("Alexandra"), 1));
        // The name they left is free again.
        assert!(players.saw("npub1bob", "Alex", false, &[], 3));
        assert!(!players.saw("npub1alex", "Alex", false, &[], 4));
        assert_eq!((players.of("npub1alex"), players.of("npub1bob")), (Some("Alexandra"), Some("Alex")));
        players.forget("npub1bob");
        assert_eq!(players.of("npub1bob"), None);
    }

    #[test]
    fn mojangs_word_beats_a_name_nobody_checked() {
        let mut players = Players::default();
        assert!(players.saw("npub1eve", "Alex", false, &[], 1));
        assert!(players.saw("npub1alex", "Alex", true, &[], 2));
        assert_eq!((players.of("npub1eve"), players.of("npub1alex")), (None, Some("Alex")));
        // It doesn't go the other way, nor to a second friend vouched for.
        assert!(!players.saw("npub1eve", "Alex", false, &[], 3));
        assert!(!players.saw("npub1bob", "Alex", true, &[], 4));
        // Alex logging in unchecked later doesn't make the name weaker.
        assert!(players.saw("npub1alex", "Alex", false, &[], 5));
        assert!(players.0[0].checked);
        assert!(!players.saw("npub1bob", "Alex", true, &[], 6));
        // Another name starts over.
        assert!(players.saw("npub1alex", "Lex", false, &[], 7));
        assert!(!players.0[0].checked);
    }

    #[test]
    fn the_hosts_names_and_the_ones_roles_tie_are_never_given() {
        let mut players = Players::default();
        let taken = names(&["Host", "Juniper"]);
        for checked in [false, true] {
            assert!(!players.saw("npub1eve", "host", checked, &taken, 1));
            assert!(!players.saw("npub1eve", "Juniper", checked, &taken, 1));
        }
        assert!(players.0.is_empty());
        // Trying one doesn't cost them their own.
        assert!(players.saw("npub1eve", "Eve", false, &taken, 2));
        assert!(!players.saw("npub1eve", "Host", false, &taken, 3));
        assert_eq!(players.of("npub1eve"), Some("Eve"));
        // But one that turned into somebody else's goes.
        assert!(!players.saw("npub1eve", "Eve", false, &names(&["eve"]), 4));
        assert_eq!(players.of("npub1eve"), None);
        for odd in ["", "a name", "Alex\n/op", "seventeen_letters", "Aléx", "@a"] {
            assert!(!players.saw("npub1bob", odd, true, &[], 5), "{odd:?}");
        }
    }

    #[test]
    fn players_are_kept_as_a_plain_list() {
        let mut players = Players::default();
        players.saw("npub1alex", "Alex", false, &[], 1);
        let text = serde_json::to_string(&players).unwrap();
        assert_eq!(text, r#"[{"friend":"npub1alex","player":"Alex","at":1}]"#);
        assert_eq!(serde_json::from_str::<Players>(&text).unwrap(), players);
    }

    fn welcome() -> Standing {
        Standing { shared: true, invited: true, running: true, player: Some("Alex".into()), ..Standing::default() }
    }

    #[test]
    fn reading_and_speaking_need_what_they_should() {
        let muted = |until| Mute::Muted { until };
        let cant_tell = || Mute::CantTell { by: "LiteBans".into() };
        let alex = || Ok("Alex".to_string());
        // What's different from someone welcome, whether they may read, and whether they may speak.
        let table: Vec<(&str, Standing, Result<String, Refusal>, Result<String, Refusal>)> = vec![
            ("welcome", welcome(), alex(), alex()),
            ("nothing known", Standing::default(), Err(Refusal::NotInvited), Err(Refusal::NotInvited)),
            ("not invited", Standing { invited: false, ..welcome() }, Err(Refusal::NotInvited), Err(Refusal::NotInvited)),
            ("not shared", Standing { shared: false, ..welcome() }, Err(Refusal::NotShared), Err(Refusal::NotShared)),
            ("not seen yet", Standing { player: None, ..welcome() }, Err(Refusal::NotSeenYet), Err(Refusal::NotSeenYet)),
            ("a name with nothing in it", Standing { player: Some(String::new()), ..welcome() }, Err(Refusal::NotSeenYet), Err(Refusal::NotSeenYet)),
            ("banned", Standing { banned: true, ..welcome() }, Err(Refusal::Banned), Err(Refusal::Banned)),
            ("banned and whitelisted", Standing { banned: true, whitelist_on: true, whitelisted: true, ..welcome() }, Err(Refusal::Banned), Err(Refusal::Banned)),
            ("not on the whitelist", Standing { whitelist_on: true, ..welcome() }, Err(Refusal::NotWhitelisted), Err(Refusal::NotWhitelisted)),
            ("on the whitelist", Standing { whitelist_on: true, whitelisted: true, ..welcome() }, alex(), alex()),
            ("stopped", Standing { running: false, ..welcome() }, alex(), Err(Refusal::NotRunning)),
            ("silenced", Standing { silenced: true, ..welcome() }, alex(), Err(Refusal::Silenced)),
            ("muted", Standing { mute: muted(None), ..welcome() }, alex(), Err(Refusal::Muted { until: None })),
            ("muted for a while", Standing { mute: muted(Some(9)), ..welcome() }, alex(), Err(Refusal::Muted { until: Some(9) })),
            ("a mute nobody can read", Standing { mute: Mute::CantTell { by: "SomeMutes".into() }, ..welcome() }, alex(), Err(Refusal::CantTell { by: "SomeMutes".into() })),
            ("bans nobody can read", Standing { mute: cant_tell(), ..welcome() }, Err(Refusal::CantTellBans("LiteBans".into())), Err(Refusal::CantTellBans("LiteBans".into()))),
            ("a name that's someone else's", Standing { player: None, clash: Some("Bob".into()), ..welcome() }, Err(Refusal::NameTaken("Bob".into())), Err(Refusal::NameTaken("Bob".into()))),
            ("silenced on a stopped server", Standing { silenced: true, running: false, ..welcome() }, alex(), Err(Refusal::Silenced)),
            // Someone it isn't open to doesn't hear about bans, whitelists or sharing.
            ("a stranger who's banned", Standing { invited: false, shared: false, banned: true, whitelist_on: true, player: None, ..welcome() }, Err(Refusal::NotInvited), Err(Refusal::NotInvited)),
        ];
        for (which, standing, read, speak) in table {
            assert_eq!(may_read(&standing), read, "reading: {which}");
            assert_eq!(may_speak(&standing), speak, "speaking: {which}");
        }
    }

    #[test]
    fn refusals_are_full_plain_sentences() {
        let all = [
            Refusal::NotInvited,
            Refusal::NotShared,
            Refusal::NotSeenYet,
            Refusal::Banned,
            Refusal::NotWhitelisted,
            Refusal::Silenced,
            Refusal::Muted { until: None },
            Refusal::Muted { until: Some(1) },
            Refusal::CantTell { by: "A".repeat(48) },
            Refusal::NotRunning,
        ];
        for refusal in all {
            let text = refusal.to_string();
            assert!(text.ends_with('.') && text.is_ascii() && text.chars().next().is_some_and(char::is_uppercase), "{text}");
            assert!(text.chars().count() <= 200, "the friend's Wisp cuts it off: {text}");
        }
        assert_eq!(Refusal::Muted { until: Some(1) }.to_string(), "You're muted on this server for now.");
    }

    #[test]
    fn a_burst_goes_then_about_one_a_second() {
        let mut pace = Pace::default();
        let start = 1_790_000_000_000;
        assert_eq!((0..20).filter(|_| pace.take(start)).count(), 8);
        assert!(!pace.take(start + 999));
        assert!(pace.take(start + 1000) && !pace.take(start + 1000));
        // Trying too fast costs nothing: one a second still gets through.
        assert_eq!((1..=100).filter(|tenth| pace.take(start + 1000 + tenth * 100)).count(), 10);
        // A rest brings the whole burst back, and no more than that.
        assert_eq!((0..20).filter(|_| pace.take(start + 3_600_000)).count(), 8);
    }

    #[test]
    fn a_clock_set_back_neither_locks_anyone_out_nor_lets_them_flood() {
        let mut pace = Pace::default();
        let start = 1_790_000_000_000;
        assert_eq!((0..8).filter(|_| pace.take(start)).count(), 8);
        let earlier = start - 3_600_000;
        assert!(!pace.take(earlier));
        assert!(!pace.take(earlier + 500));
        assert!(pace.take(earlier + 1000));
        // Jumping back and forth: back earns nothing.
        assert!(!pace.take(earlier) && !pace.take(earlier - 1000));
        assert!(!Pace { owed: 8000, at: i64::MAX }.take(i64::MIN));
    }
}

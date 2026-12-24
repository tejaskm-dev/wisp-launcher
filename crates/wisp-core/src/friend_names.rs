//! Finding friends by their Minecraft name.
//!
//! A player who lets themselves be found files a small card on the relays under a hash of their
//! Minecraft name (lower case): their friends key, the name as they spell it, their Wisp name and
//! face, encrypted to a key made from the name. The relays see neither the name nor who's behind
//! the hash; anyone who types the name finds every Wisp that filed under it.
//!
//! A name isn't proof: offline accounts can call themselves anything, and two Wisps can file under
//! one name. So a search can come back with more than one player, each with their friend code to
//! check with the friend; nothing happens until the one asked accepts.

use std::time::Duration;

use nostr::nips::nip44;
use nostr::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::Digest as _;

/// NIP-78's kind for application data: replaceable, one per player and name.
const KIND: u16 = 30078;
/// How long a card lasts on the relays without being filed again.
const LASTS: Duration = Duration::from_secs(45 * 24 * 60 * 60);
/// A withdrawn card goes from the relays this soon (relays that ignore expiry keep it empty).
const WITHDRAWN_LASTS: Duration = Duration::from_secs(24 * 60 * 60);
const LOOKUP_WITHIN: Duration = Duration::from_secs(8);
/// The most players one name brings back.
pub const MOST: usize = 8;

/// What a Minecraft name leads to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NameCard {
    /// Their friends key, as an `npub1…` code.
    pub key: String,
    /// Their Minecraft name, spelled the way they do.
    pub minecraft: String,
    /// What they call themselves in Wisp.
    pub name: String,
    #[serde(default)]
    pub face: Option<String>,
    /// Unix milliseconds, when they filed it.
    pub at: i64,
}

/// The longest name there is: a gamertag with its number.
const LONGEST: usize = 20;

/// A Minecraft name as typed, if it could be one: letters, digits or underscores. A gamertag is
/// the same name with spaces, with the `#` before its number, or the way servers write it
/// (`.Mr_Fox`).
pub fn tidy(typed: &str) -> Option<String> {
    let name = typed.trim().trim_start_matches(['@', '.']);
    let name = name.replace('#', "").split_whitespace().collect::<Vec<_>>().join("_");
    (!name.is_empty() && name.len() <= LONGEST && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')).then_some(name)
}

/// Where a name's cards are filed: a hash of it, so the relays never see it.
fn lookup(name: &str) -> String {
    crate::launch::hex(&sha2::Sha256::digest(format!("wisp-name-lookup:{}", name.to_ascii_lowercase()).as_bytes())[..20])
}

/// The key a name's cards are encrypted to: made from the name, so only those who type it read them.
fn reader(name: &str) -> Keys {
    let mut seed = sha2::Sha256::digest(format!("wisp-name-reader:{}", name.to_ascii_lowercase()).as_bytes()).to_vec();
    loop {
        if let Ok(secret) = SecretKey::from_slice(&seed) {
            return Keys::new(secret);
        }
        seed = sha2::Sha256::digest(&seed).to_vec();
    }
}

/// The card a player files so others find them by their Minecraft name.
pub fn card_event(keys: &Keys, minecraft: &str, profile: &crate::social::Profile, now_ms: i64) -> Result<Event, String> {
    let minecraft = tidy(minecraft).ok_or("That isn't a Minecraft name.")?;
    let card = NameCard { key: crate::social::code_of(&keys.public_key()), minecraft: minecraft.clone(), name: profile.name.clone(), face: profile.face.clone(), at: now_ms };
    let text = serde_json::to_string(&card).map_err(|error| error.to_string())?;
    let content = nip44::encrypt(keys.secret_key(), &reader(&minecraft).public_key(), text, nip44::Version::V2).map_err(|error| error.to_string())?;
    let expires = Timestamp::from_secs(Timestamp::now().as_secs() + LASTS.as_secs());
    EventBuilder::new(Kind::Custom(KIND), content).tags([Tag::identifier(lookup(&minecraft)), Tag::expiration(expires)]).finalize(keys).map_err(|error| error.to_string())
}

/// Takes a player's card for a name back: an empty card in its place, gone from the relays soon.
pub fn withdraw_event(keys: &Keys, minecraft: &str) -> Result<Event, String> {
    let minecraft = tidy(minecraft).ok_or("That isn't a Minecraft name.")?;
    let expires = Timestamp::from_secs(Timestamp::now().as_secs() + WITHDRAWN_LASTS.as_secs());
    EventBuilder::new(Kind::Custom(KIND), "").tags([Tag::identifier(lookup(&minecraft)), Tag::expiration(expires)]).finalize(keys).map_err(|error| error.to_string())
}

/// What an event says, if it's a card filed under this name by the key it names.
pub fn read_card(minecraft: &str, event: &Event) -> Option<NameCard> {
    let minecraft = minecraft.trim().trim_start_matches('@');
    if event.kind != Kind::Custom(KIND) || event.content.is_empty() || event.tags.identifier().map(|id| id.to_string()) != Some(lookup(minecraft)) || event.verify().is_err() {
        return None;
    }
    let text = nip44::decrypt(reader(minecraft).secret_key(), &event.pubkey, &event.content).ok()?;
    let card: NameCard = serde_json::from_str(&text).ok()?;
    // The card names the key it came from, and the name it's filed under.
    if crate::social::parse_code(&card.key).ok()? != event.pubkey || !card.minecraft.eq_ignore_ascii_case(minecraft) {
        return None;
    }
    let profile = crate::social::clean_profile(crate::social::Profile { name: card.name, face: card.face });
    Some(NameCard { name: profile.name, face: profile.face, ..card })
}

/// The filter that finds a name's cards.
pub fn filter(minecraft: &str) -> Filter {
    Filter::new().kind(Kind::Custom(KIND)).identifier(lookup(minecraft))
}

/// Each player's newest card among these, newest first, at most [`MOST`].
pub fn settle(minecraft: &str, events: impl IntoIterator<Item = Event>) -> Vec<NameCard> {
    // Withdrawn: a player's newest event under the name is empty.
    let mut newest: std::collections::HashMap<PublicKey, Event> = std::collections::HashMap::new();
    for event in events {
        if newest.get(&event.pubkey).is_none_or(|held| held.created_at < event.created_at) {
            newest.insert(event.pubkey, event);
        }
    }
    let mut cards: Vec<NameCard> = newest.values().filter_map(|event| read_card(minecraft, event)).collect();
    cards.sort_by(|a, b| b.at.cmp(&a.at));
    cards.truncate(MOST);
    cards
}

/// Looks a Minecraft name up on a connected client's relays.
pub async fn resolve(client: &nostr_sdk::prelude::Client, minecraft: &str) -> Result<Vec<NameCard>, String> {
    let minecraft = tidy(minecraft).ok_or("That isn't a Minecraft name.")?;
    let events = crate::social::ask_relays(client, &filter(&minecraft), LOOKUP_WITHIN).await?;
    Ok(settle(&minecraft, events))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::social::Profile;

    fn profile(name: &str) -> Profile {
        Profile { name: name.into(), face: None }
    }

    #[test]
    fn a_name_is_letters_digits_and_underscores_up_to_sixteen() {
        assert_eq!(tidy(" @Tess_01 ").as_deref(), Some("Tess_01"));
        assert_eq!(tidy("Notch").as_deref(), Some("Notch"));
        assert_eq!(tidy(""), None);
        assert_eq!(tidy("a_name_much_too_long_"), None);
        // A gamertag, however it's written, is one name.
        for tag in ["Mr Fox#1234", " mr fox1234", ".Mr_Fox1234"] {
            assert_eq!(tidy(tag).map(|name| lookup(&name)), Some(lookup("Mr_Fox1234")), "{tag}");
        }
        assert_eq!(tidy("K7M2-9QXA"), None, "a friend code isn't a name");
    }

    #[test]
    fn a_card_is_found_by_its_name_however_its_typed_and_hides_it_from_relays() {
        let keys = Keys::generate();
        let event = card_event(&keys, "Tess_01", &profile("Tess"), 7).unwrap();
        assert!(!event.content.contains("Tess") && !event.tags.iter().any(|tag| tag.as_slice().iter().any(|part| part.to_lowercase().contains("tess"))));
        let card = read_card("tess_01", &event).unwrap();
        assert_eq!((card.minecraft.as_str(), card.name.as_str(), card.at), ("Tess_01", "Tess", 7));
        assert_eq!(crate::social::parse_code(&card.key).unwrap(), keys.public_key());
        assert_eq!(read_card("@TESS_01", &event).map(|card| card.at), Some(7));
        assert_eq!(read_card("Tess_02", &event), None, "another name doesn't read it");
    }

    #[test]
    fn a_card_can_only_speak_for_the_key_that_filed_it() {
        let victim = Keys::generate();
        let impostor = Keys::generate();
        let text = serde_json::to_string(&NameCard { key: crate::social::code_of(&victim.public_key()), minecraft: "Tess".into(), name: "Tess".into(), face: None, at: 9 }).unwrap();
        let content = nip44::encrypt(impostor.secret_key(), &reader("Tess").public_key(), text, nip44::Version::V2).unwrap();
        let forged = EventBuilder::new(Kind::Custom(KIND), content).tags([Tag::identifier(lookup("Tess"))]).finalize(&impostor).unwrap();
        assert_eq!(read_card("Tess", &forged), None);
    }

    #[test]
    fn several_players_can_share_a_name_and_a_withdrawn_card_is_gone() {
        let first = Keys::generate();
        let second = Keys::generate();
        let older = EventBuilder::new(Kind::Custom(KIND), "").tags([Tag::identifier(lookup("Steve"))]).custom_created_at(Timestamp::from_secs(1)).finalize(&first).unwrap();
        let mut events = vec![older, card_event(&first, "Steve", &profile("Steve A"), 10).unwrap(), card_event(&second, "steve", &profile("Steve B"), 20).unwrap()];
        let found = settle("Steve", events.clone());
        assert_eq!(found.iter().map(|card| card.name.as_str()).collect::<Vec<_>>(), ["Steve B", "Steve A"], "newest first, one each");

        // The second takes theirs back: only the first is left.
        let mut withdrawn = withdraw_event(&second, "Steve").unwrap();
        if withdrawn.created_at <= events[2].created_at {
            withdrawn = EventBuilder::new(Kind::Custom(KIND), "").tags([Tag::identifier(lookup("Steve"))]).custom_created_at(events[2].created_at + 1).finalize(&second).unwrap();
        }
        events.push(withdrawn);
        assert_eq!(settle("Steve", events).iter().map(|card| card.name.as_str()).collect::<Vec<_>>(), ["Steve A"]);
    }
}

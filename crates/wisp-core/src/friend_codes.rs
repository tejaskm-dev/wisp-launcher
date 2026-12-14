//! Short friend codes: `K7M2-9QXA-4F2P` instead of a 63-letter `npub1…` key.
//!
//! A code is 60 bits of a hash of the player's friends key, so only that key can answer for it
//! (making another key with the same code takes about 2^60 tries). The player's Wisp files a small
//! card on the relays under a hash of the code: their key, name and face, encrypted to a key made
//! from the code, so the relays see neither the code nor who it belongs to, and only someone who
//! has the code can read it. Adding someone by code looks the card up, checks the key it came from
//! hashes to the code, and sends the request to that key.
//!
//! Server join codes (`WISP-…`, see `codes`) work the same way under different hashes; the two
//! never read as each other.

use std::time::Duration;

use nostr::nips::nip44;
use nostr::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::Digest as _;

use crate::social::Profile;

/// NIP-78's kind for application data: replaceable, one per player.
const KIND: u16 = 30078;
/// Crockford's base 32: no I, L, O or U to misread.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// How long a card lasts on the relays without being filed again.
const LASTS: Duration = Duration::from_secs(45 * 24 * 60 * 60);
/// How often a running Wisp files its card again.
pub const REFILE_EVERY: Duration = Duration::from_secs(12 * 60 * 60);
const LOOKUP_WITHIN: Duration = Duration::from_secs(8);

/// What a friend code leads to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendCard {
    /// Their friends key, as an `npub1…` code.
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub face: Option<String>,
    /// Unix milliseconds, when they filed it.
    pub at: i64,
}

/// What a typed code is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    /// A short friend code, tidied up.
    Short(String),
    /// A full friends key (npub or hex), as an npub.
    Key(String),
    /// A server's join code: wrong box.
    ServerCode,
    Nothing,
}

/// The short code for a friends key: 60 bits of its hash, as `XXXX-XXXX-XXXX`.
pub fn code_of(public: &PublicKey) -> String {
    let digest = sha2::Sha256::digest([b"wisp-friend:".as_slice(), &public.to_bytes()].concat());
    let bits = digest.iter().take(8).fold(0u64, |bits, byte| (bits << 8) | u64::from(*byte));
    let letters: String = (0..12).map(|index| ALPHABET[((bits >> (59 - 5 * index)) & 31) as usize] as char).collect();
    format!("{}-{}-{}", &letters[0..4], &letters[4..8], &letters[8..12])
}

/// Reads what someone typed into "Add a friend": a short code (any case, dashes or spaces, O for
/// 0, I or L for 1), a full key, or a server's join code by mistake.
pub fn read(text: &str) -> Typed {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Typed::Nothing;
    }
    if let Ok(key) = crate::social::parse_code(trimmed) {
        return Typed::Key(crate::social::code_of(&key));
    }
    let typed: String = trimmed.to_ascii_uppercase().chars().filter(char::is_ascii_alphanumeric).collect();
    if typed.starts_with("WISP") && typed.len() == 16 {
        return Typed::ServerCode;
    }
    let letters: String = typed
        .chars()
        .map(|c| match c {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect();
    if letters.len() != 12 || !letters.bytes().all(|byte| ALPHABET.contains(&byte)) {
        return Typed::Nothing;
    }
    Typed::Short(format!("{}-{}-{}", &letters[0..4], &letters[4..8], &letters[8..12]))
}

/// Where a code's card is filed: a hash of the code, so the relays never see it.
fn lookup(code: &str) -> String {
    crate::launch::hex(&sha2::Sha256::digest(format!("wisp-friend-lookup:{code}").as_bytes())[..20])
}

/// The key a code's card is encrypted to: made from the code, so only its holders read it.
fn reader(code: &str) -> Keys {
    let mut seed = sha2::Sha256::digest(format!("wisp-friend-reader:{code}").as_bytes()).to_vec();
    loop {
        if let Ok(secret) = SecretKey::from_slice(&seed) {
            return Keys::new(secret);
        }
        seed = sha2::Sha256::digest(&seed).to_vec();
    }
}

/// The card a player files for their code.
pub fn card_event(keys: &Keys, profile: &Profile, now_ms: i64) -> Result<Event, String> {
    let code = code_of(&keys.public_key());
    let card = FriendCard { key: crate::social::code_of(&keys.public_key()), name: profile.name.clone(), face: profile.face.clone(), at: now_ms };
    let text = serde_json::to_string(&card).map_err(|error| error.to_string())?;
    let content = nip44::encrypt(keys.secret_key(), &reader(&code).public_key(), text, nip44::Version::V2).map_err(|error| error.to_string())?;
    let expires = Timestamp::from_secs(Timestamp::now().as_secs() + LASTS.as_secs());
    EventBuilder::new(Kind::Custom(KIND), content).tags([Tag::identifier(lookup(&code)), Tag::expiration(expires)]).finalize(keys).map_err(|error| error.to_string())
}

/// What an event says, if it's the card of the player whose code this is.
pub fn read_card(code: &str, event: &Event) -> Option<FriendCard> {
    if event.kind != Kind::Custom(KIND) || code_of(&event.pubkey) != code || event.verify().is_err() {
        return None;
    }
    let text = nip44::decrypt(reader(code).secret_key(), &event.pubkey, &event.content).ok()?;
    let card: FriendCard = serde_json::from_str(&text).ok()?;
    // The card names the key it came from, and nothing else.
    if crate::social::parse_code(&card.key).ok()? != event.pubkey {
        return None;
    }
    let profile = Profile { name: card.name, face: card.face };
    let profile = crate::social::clean_profile(profile);
    Some(FriendCard { name: profile.name, face: profile.face, ..card })
}

/// The filter that finds a code's card.
pub fn filter(code: &str) -> Filter {
    Filter::new().kind(Kind::Custom(KIND)).identifier(lookup(code))
}

/// Looks a code up on a connected client's relays: the newest card its player filed.
pub async fn resolve(client: &nostr_sdk::prelude::Client, code: &str) -> Result<Option<FriendCard>, String> {
    let events = client.fetch_events(filter(code)).timeout(LOOKUP_WITHIN).await.map_err(|error| error.to_string())?;
    Ok(events.into_iter().filter_map(|event| read_card(code, &event)).max_by_key(|card| card.at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Profile {
        Profile { name: "Alice".into(), face: None }
    }

    #[test]
    fn codes_are_short_stable_and_read_back_however_typed() {
        let keys = Keys::generate();
        let code = code_of(&keys.public_key());
        assert_eq!(code.len(), 14);
        assert_eq!(code, code_of(&keys.public_key()));
        assert_ne!(code.replace('-', ""), crate::codes::code_of(&keys.public_key()).trim_start_matches("WISP-").replace('-', ""), "a friend code isn't the same key's server code");
        assert_eq!(read(&code.to_lowercase().replace('-', " ")), Typed::Short(code.clone()));
        assert_eq!(read(&code.replace('0', "O").replace('1', "l")), Typed::Short(code.clone()));
        let npub = crate::social::code_of(&keys.public_key());
        assert_eq!(read(&format!(" nostr:{npub} ")), Typed::Key(npub.clone()));
        assert_eq!(read(&keys.public_key().to_hex()), Typed::Key(npub));
        assert_eq!(read("WISP-7K2M-9QXA-4F2P"), Typed::ServerCode);
        assert_eq!(read("ABCD-EFGH"), Typed::Nothing);
        assert_eq!(read("UUUU-UUUU-UUUU"), Typed::Nothing, "U isn't in the alphabet");
        assert_eq!(read("   "), Typed::Nothing);
    }

    #[test]
    fn only_the_codes_own_key_can_answer_for_it() {
        let keys = Keys::generate();
        let code = code_of(&keys.public_key());
        let event = card_event(&keys, &Profile { name: " Alice\u{7} ".into(), face: Some("data:image/png;base64,AAAA".into()) }, 7).unwrap();
        // The relays see neither the code nor the name.
        assert!(!event.content.contains("Alice") && !event.tags.iter().any(|tag| tag.as_slice().iter().any(|part| part.contains(&code))));
        let card = read_card(&code, &event).unwrap();
        assert_eq!((card.name.as_str(), card.at), ("Alice", 7));
        assert_eq!(crate::social::parse_code(&card.key).unwrap(), keys.public_key());
        // Another key filing under the same lookup isn't taken for them.
        let impostor = Keys::generate();
        let text = serde_json::to_string(&FriendCard { key: crate::social::code_of(&impostor.public_key()), name: "Alice".into(), face: None, at: 9 }).unwrap();
        let content = nip44::encrypt(impostor.secret_key(), &reader(&code).public_key(), text, nip44::Version::V2).unwrap();
        let forged = EventBuilder::new(Kind::Custom(KIND), content).tags([Tag::identifier(lookup(&code))]).finalize(&impostor).unwrap();
        assert_eq!(read_card(&code, &forged), None);
        // Nor does another code read their card.
        assert_eq!(read_card(&code_of(&impostor.public_key()), &event), None);
        // A server's card under the server lookup isn't a friend card.
        assert!(read_card(&code, &card_event(&keys, &profile(), 1).unwrap()).is_some());
    }
}

//! Wisp on a phone, linked to Wisp on a computer.
//!
//! The computer shows a code; the phone scans it once. From then on each knows the other by its own
//! key (made on each device, not the player's friends key), and the phone asks the computer to do
//! what its buttons do: everything goes through one `call` (a name and its values, the same ones
//! the computer's own window uses) and the computer's app decides what a phone may ask for.
//!
//! What's said takes the quickest way there is: straight between the two (QUIC, as friends' links
//! do, see `tunnel`), else through the same relays friends' messages take, in pieces, wrapped so a
//! relay sees neither what's said nor who says it. Unlinking a phone on the computer stops both at
//! once.

mod desk;
mod phone;

pub use desk::{Desk, Device, Handler, LinkCode, Seat};
pub use phone::{Computer, Phone, Way};

use std::collections::{HashMap, VecDeque};
use std::io::{Read as _, Write as _};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tunnel::Offer;

/// The kind of the (never published) inner event these messages travel in.
const KIND: u16 = 4511;
/// Relays the two meet on. Fewer than friends use: they only have to find each other.
const RELAYS: [&str; 3] = ["wss://nos.lol", "wss://relay.primal.net", "wss://nostr.mom"];
/// How long relays keep these: only useful to someone waiting.
const LASTS: Duration = Duration::from_secs(3 * 60);
/// Anything written longer ago than this isn't acted on.
const FRESH_MS: i64 = 3 * 60 * 1000;
/// How long a code to scan works.
const CODE_LASTS: Duration = Duration::from_secs(10 * 60);
/// How much of an answer one relay message carries (it grows by two thirds when it's wrapped).
const PART: usize = 20 * 1024;
const MAX_PARTS: u32 = 400;
/// The largest ask and answer on a direct link.
const MAX_CALL: usize = 48 * 1024 * 1024;
/// Streams on the direct link: an ask with its answer, and what happens on the computer.
const CALL: u8 = 0x20;
const EVENTS: u8 = 0x21;

const LINK_PREFIX: &str = "wisp://link/";

/// What the two say to each other through the relays.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
enum Wire {
    /// The phone is here: how to reach it, and the code's secret the first time.
    Hello(Hello),
    /// The computer's answer to one hello: how to reach it, or that it doesn't know this phone.
    /// Relays keep these for a while, so the phone has to be able to tell an old answer apart.
    Welcome {
        id: String,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        offer: Option<Offer>,
        #[serde(default)]
        unknown: bool,
    },
    Call { id: String, part: u32, parts: u32, data: String },
    Reply { id: String, part: u32, parts: u32, data: String },
    /// What happened on the computer, while a phone without a direct link is watching.
    Events { data: String },
    /// Either side unlinked the other.
    Unlinked {},
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Hello {
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    secret: Option<String>,
    name: String,
    model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    offer: Option<Offer>,
    fingerprint: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Ask {
    m: String,
    #[serde(default)]
    p: Value,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Answer {
    Ok(Value),
    Error(String),
}

/// Something that happened on the computer: the name its own window hears it by, and what it says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Happened {
    pub name: String,
    pub payload: Value,
}

#[derive(Debug, thiserror::Error)]
pub enum CompanionError {
    #[error("{0}")]
    Told(String),
    #[error("Your computer isn't answering. Check it's on and Wisp is open.")]
    Off,
    #[error("The connection to your computer dropped. Try again.")]
    Dropped,
    #[error("That code doesn't work. Show a new one in Wisp on your computer.")]
    BadCode,
    #[error("{0}")]
    Other(String),
}

impl CompanionError {
    fn other(error: impl std::fmt::Display) -> Self {
        Self::Other(error.to_string())
    }
}

fn pack(bytes: &[u8]) -> String {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = encoder.write_all(bytes);
    STANDARD.encode(encoder.finish().unwrap_or_default())
}

fn unpack(text: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(text).ok()?;
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes.as_slice()).take(MAX_CALL as u64).read_to_end(&mut out).ok()?;
    Some(out)
}

/// Packed text cut into pieces a relay takes.
fn pieces(packed: &str) -> Vec<String> {
    packed.as_bytes().chunks(PART).map(|piece| String::from_utf8_lossy(piece).into_owned()).collect()
}

/// Pieces of what's still arriving, by who sends it and its id.
#[derive(Default)]
struct Gathering {
    waiting: HashMap<(String, String), Vec<Option<String>>>,
    order: VecDeque<(String, String)>,
}

impl Gathering {
    /// Takes a piece; gives back the whole once the last one is there.
    fn take(&mut self, from: &str, id: &str, part: u32, parts: u32, data: String) -> Option<Vec<u8>> {
        if parts == 0 || parts > MAX_PARTS || part >= parts {
            return None;
        }
        let key = (from.to_string(), id.to_string());
        if !self.waiting.contains_key(&key) {
            self.order.push_back(key.clone());
            if self.order.len() > 32 {
                if let Some(old) = self.order.pop_front() {
                    self.waiting.remove(&old);
                }
            }
        }
        let slots = self.waiting.entry(key.clone()).or_insert_with(|| vec![None; parts as usize]);
        if slots.len() != parts as usize {
            return None;
        }
        slots[part as usize] = Some(data);
        if slots.iter().any(Option::is_none) {
            return None;
        }
        let whole: String = self.waiting.remove(&key)?.into_iter().flatten().collect();
        self.order.retain(|known| *known != key);
        unpack(&whole)
    }
}

/// Ids already handled: the same wrap comes from several relays.
#[derive(Default)]
struct Seen(VecDeque<String>);

impl Seen {
    fn new_here(&mut self, id: &str) -> bool {
        if self.0.iter().any(|known| known == id) {
            return false;
        }
        self.0.push_back(id.to_string());
        if self.0.len() > 1500 {
            self.0.pop_front();
        }
        true
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64)
}

fn secret_text() -> String {
    use rand_core::RngCore as _;
    let mut bytes = [0u8; 16];
    rand_core::OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn short(text: &str, most: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(most).collect::<String>().trim().to_string()
}

/// Saves something as JSON, atomically, readable only by this user (it holds keys).
fn save_private<T: Serialize>(path: &std::path::Path, data: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, serde_json::to_vec_pretty(data).map_err(std::io::Error::other)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_answer_comes_back_whole_from_pieces_in_any_order() {
        use rand_core::RngCore as _;
        let mut bytes = vec![0u8; 90_000];
        rand_core::OsRng.fill_bytes(&mut bytes);
        let pieces = pieces(&pack(&bytes));
        assert!(pieces.len() > 3);
        let parts = pieces.len() as u32;
        let mut gathering = Gathering::default();
        for (part, piece) in pieces.iter().enumerate().skip(1).rev() {
            assert!(gathering.take("a", "1", part as u32, parts, piece.clone()).is_none());
        }
        // Another sender's piece with the same id doesn't count.
        assert!(gathering.take("b", "1", 0, parts, pieces[0].clone()).is_none());
        assert_eq!(gathering.take("a", "1", 0, parts, pieces[0].clone()).unwrap(), bytes);
        assert!(gathering.take("a", "2", 3, 2, String::new()).is_none());
    }
}

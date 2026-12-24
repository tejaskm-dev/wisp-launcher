//! Server chat: what players say on Minecraft servers, as the Friends section shows it, and what
//! is said back from Wisp.
//!
//! Three kinds of server, told apart by the conversation's key ([`Place`]):
//! - one this Wisp hosts: chat is read off the server's own output, and goes in through its console;
//! - one a friend's Wisp hosts: their Wisp passes it both ways over the friend channel, and decides
//!   who may read and speak ([`rules`]);
//! - any other: read off the game's log while playing there. Nothing can be sent back.
//!
//! Only what players say in public counts. Joins, deaths, advancements, command output, private
//! messages and server notices are left out ([`lines`]).

pub mod batch;
pub mod follow;
pub mod lines;
pub mod mutes;
pub mod rules;
pub mod say;
pub mod store;

use serde::{Deserialize, Serialize};

pub use store::{Entry, ServerChats};

/// The longest message a player can type in the game, and so the longest sent from Wisp.
pub const TEXT_LIMIT: usize = 256;

/// Whose chat a conversation holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Place {
    /// A server this Wisp hosts (its id): `server:own:<id>`.
    Own(String),
    /// A server a friend hosts: `server:friend:<friend code>:<server id>`.
    Friend { code: String, server_id: String },
    /// Any other server, by its address as the game connected to it: `server:address:<host:port>`.
    Address(String),
}

impl Place {
    /// Reads a conversation's key (None for a friend's or a party's chat).
    pub fn parse(conversation: &str) -> Option<Self> {
        let rest = conversation.strip_prefix("server:")?;
        let (kind, rest) = rest.split_once(':')?;
        if rest.is_empty() {
            return None;
        }
        match kind {
            "own" => Some(Self::Own(rest.to_string())),
            "friend" => {
                let (code, server_id) = rest.split_once(':')?;
                (!code.is_empty() && !server_id.is_empty()).then(|| Self::Friend { code: code.to_string(), server_id: server_id.to_string() })
            }
            "address" => Some(Self::Address(rest.to_string())),
            _ => None,
        }
    }

    pub fn key(&self) -> String {
        match self {
            Self::Own(id) => format!("server:own:{id}"),
            Self::Friend { code, server_id } => format!("server:friend:{code}:{server_id}"),
            Self::Address(address) => format!("server:address:{address}"),
        }
    }
}

/// Something a player said, as read off a log line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spoken {
    /// Their Minecraft name, or what the chat showed when no player's name could be told.
    pub player: String,
    pub text: String,
    /// `/me waves`: "Alex waves" rather than words.
    pub action: bool,
}

/// One line of a server's chat, as it travels between Wisps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatLine {
    /// The host's id for it (or this Wisp's, for other servers).
    pub id: String,
    pub player: String,
    pub text: String,
    pub at: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub action: bool,
    /// Said from Wisp rather than in the game.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wisp: bool,
    /// The sender's own id for it, when said from Wisp: their Wisp ties it to what they typed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_as: Option<String>,
}

/// A line as kept on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    #[serde(flatten)]
    pub line: ChatLine,
    /// We said it (in the game or from Wisp).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mine: bool,
    /// How far one said from this Wisp has got (None once the host took it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery: Option<crate::social::Delivery>,
    /// Why it didn't go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_both_ways() {
        for place in [
            Place::Own("fabric-26-3-server".into()),
            Place::Friend { code: "npub1abc".into(), server_id: "cozy-isles".into() },
            Place::Address("play.example.net:25565".into()),
            Place::Address("[::1]:25565".into()),
        ] {
            assert_eq!(Place::parse(&place.key()), Some(place));
        }
        for other in ["friend:npub1abc", "party:1", "server:", "server:own:", "server:friend:npub1abc", "server:friend::x", "server:else:x"] {
            assert_eq!(Place::parse(other), None, "{other}");
        }
    }
}

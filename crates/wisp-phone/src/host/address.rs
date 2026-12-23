//! A public address for a server on this phone, through playit.gg, kept right by itself as on a
//! computer: asked for again when it doesn't come, pointed back when it changed, made anew when it's
//! gone. Builds without playit's agent take an address of the player's own.

use serde_json::{Value, json};

use super::Host;

/// What a server's address is up to.
#[derive(Default, Clone)]
pub struct Now {
    /// How many are asking for it right now.
    pub asking: usize,
    pub problem: Option<Problem>,
    /// When it's asked for again.
    pub retry_at: Option<i64>,
}

/// Why it hasn't come.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(not(feature = "playit"), allow(dead_code))]
pub struct Problem {
    pub message: String,
    /// The account has no room: the player makes some, and it comes by itself after that.
    pub full: bool,
    /// Only linking again fixes it.
    pub unlinked: bool,
}

#[cfg(not(feature = "playit"))]
impl Host {
    pub(super) async fn address_call(&self, method: &str, params: &Value) -> Result<Value, String> {
        match method {
            "get_playit" => Ok(json!({ "builtIn": false, "linked": false, "running": false, "connected": false })),
            "check_server_address" => self.check_address(params).await,
            other => Err(format!("A phone can't do {other}.")),
        }
    }

    pub(super) async fn keep_address_while_live(&self, _id: &str) {}
    pub(super) async fn servers_stopped(&self) {}
    pub(super) fn drop_tunnels(&self, _tunnel: Option<String>) {}
}

impl Host {
    /// Asks the server's address the way a game would, from the internet.
    pub(super) async fn check_address(&self, params: &Value) -> Result<Value, String> {
        let id: String = crate::value(params, "id")?;
        let address = self.record(&id)?.0.address.ok_or("Give the server an address first.")?;
        if !self.is_up(&id) {
            return Ok(json!({ "reachable": false, "hint": "Start the server, then check again: the address only answers while it runs." }));
        }
        let online = wisp_core::servers::status(&address).await.online;
        if !online {
            // Whatever is wrong with it is put right by the next look, which is now.
            self.0.wake.notify_waiters();
        }
        self.answer(json!({ "reachable": online, "hint": (!online).then_some("It didn't answer. Wisp is looking at it again now; if it has just come up, give it a minute.") }))
    }
}

//! What the whole playit account holds, not only this computer: what takes its room for
//! addresses, and what this computer's agent is called there.
//!
//! Read as plain JSON: playit adds kinds of tunnels its published client doesn't know, and one of
//! those would make the whole list unreadable.

use playit_api_client::api::{ApiError, ApiResult, PlayitHttpClient, ReqAgentsRename};

use super::*;

/// The account, as playit.gg has it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Account {
    /// How many Minecraft addresses the account may have, all its computers together.
    pub allowed: u32,
    /// How many of them it has. Counted, not playit's own tally: that one still has tunnels
    /// that were deleted a moment ago.
    pub used: u32,
    pub tunnels: Vec<OnAccount>,
}

/// A tunnel on the account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OnAccount {
    pub id: String,
    pub name: String,
    /// What players type (none while it waits for one).
    pub address: Option<String>,
    pub kind: Kind,
    /// The agent (computer) that carries it, by its id and its name on playit.gg.
    pub agent: Option<String>,
    pub agent_name: Option<String>,
    /// When it was made, in milliseconds.
    pub made: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Minecraft,
    Phones,
    /// A UDP port of its own: voice chat, mostly.
    Voice,
    #[default]
    Other,
}

impl Account {
    /// Whether another Minecraft address fits.
    pub fn has_room(&self) -> bool {
        self.used < self.allowed
    }

    pub(super) fn from_list(data: &serde_json::Value) -> Account {
        let tunnels: Vec<OnAccount> = data["tunnels"].as_array().into_iter().flatten().filter_map(OnAccount::from_list).collect();
        let used = data["tunnels"].as_array().into_iter().flatten().filter(|tunnel| tunnel["alloc"]["status"] == "allocated" && tunnel["port_type"] != "udp");
        let used = used.map(|tunnel| tunnel["port_count"].as_u64().unwrap_or(1) as u32).sum();
        Account { allowed: data["tcp_alloc"]["allowed"].as_u64().unwrap_or(0) as u32, used, tunnels }
    }
}

impl OnAccount {
    fn from_list(tunnel: &serde_json::Value) -> Option<OnAccount> {
        let text = |value: &serde_json::Value| value.as_str().map(str::to_string).filter(|text| !text.is_empty());
        let given = &tunnel["alloc"]["data"];
        let port = given["port_start"].as_u64();
        let kind = match (tunnel["tunnel_type"].as_str(), tunnel["port_type"].as_str()) {
            (Some("minecraft-java"), _) => Kind::Minecraft,
            (Some("nethernet" | "minecraft-bedrock"), _) => Kind::Phones,
            (None, Some("udp")) => Kind::Voice,
            _ => Kind::Other,
        };
        let address = (tunnel["alloc"]["status"] == "allocated").then(|| text(&given["assigned_domain"])).flatten().map(|domain| match port {
            // The game finds a Minecraft tunnel's port by itself; anything else needs it said.
            Some(port) if kind != Kind::Minecraft => format!("{domain}:{port}"),
            _ => domain,
        });
        Some(OnAccount {
            id: text(&tunnel["id"])?,
            name: text(&tunnel["name"]).unwrap_or_default(),
            address,
            kind,
            agent: text(&tunnel["origin"]["data"]["agent_id"]),
            agent_name: text(&tunnel["origin"]["data"]["agent_name"]),
            made: tunnel["created_at"].as_str().and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok()).map_or(0, |at| at.timestamp_millis()),
        })
    }
}

/// Everything on the account this computer is linked to.
pub async fn account(secret: &str) -> Result<Account, PlayitError> {
    let client = playit_api_client::http_client::HttpClient::new(api_url(), Some(format!("Agent-Key {}", secret.trim())));
    let everything = serde_json::json!({ "tunnel_id": null, "agent_id": null });
    let answer: ApiResult<serde_json::Value, serde_json::Value> =
        within(client.call(std::panic::Location::caller(), "/tunnels/list", everything)).await?.map_err(|error| PlayitError::silent(format!("{error:?}")))?;
    match answer {
        ApiResult::Success(list) => Ok(Account::from_list(&list)),
        ApiResult::Fail(why) => Err(PlayitError::Changed(format!("it wouldn't list the account's tunnels: {why}"))),
        ApiResult::Error(answer) => Err(turned_down(&answer)),
    }
}

/// This computer's agent on the account.
pub async fn agent_id(secret: &str) -> Result<String, PlayitError> {
    Ok(run_data(&PlayitApi::create(api_url(), Some(secret.to_string()))).await?.agent_id.to_string())
}

/// What this computer is called on playit.gg: "Wisp Mac a1b2". playit names a new link after
/// its key ("from-key-0a1b"), which nobody could tell from an old one, so the wrong one got
/// deleted there. Never the computer's own name: that often has its owner's in it.
pub fn agent_name(agent: &str) -> String {
    let kind = if cfg!(target_os = "macos") {
        "Mac"
    } else if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "android") {
        "phone"
    } else {
        "Linux"
    };
    format!("Wisp {kind} {}", agent.chars().filter(char::is_ascii_alphanumeric).take(4).collect::<String>())
}

/// Gives this computer's agent the name Wisp shows for it, and says what that is.
pub async fn name_agent(secret: &str) -> Result<String, PlayitError> {
    let api = PlayitApi::create(api_url(), Some(secret.to_string()));
    let agent = run_data(&api).await?.agent_id;
    let name = agent_name(&agent.to_string());
    match within(api.agents_rename(ReqAgentsRename { agent_id: agent, name: name.clone() })).await? {
        Ok(()) => Ok(name),
        Err(ApiError::Fail(why)) => Err(PlayitError::Changed(format!("it wouldn't take the name: {why:?}"))),
        Err(ApiError::ApiError(answer)) => Err(turned_down(&answer)),
        Err(ApiError::ClientError(error)) => Err(PlayitError::silent(format!("{error:?}"))),
    }
}

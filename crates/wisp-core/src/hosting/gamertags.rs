//! Players on phones (Bedrock) as a Java server knows them. Floodgate gives each a UUID made from
//! their Xbox account's number, and their gamertag with a dot before it for a name.
//!
//! Floodgate's own `fwhitelist` only finds people who got into a Geyser server before, so with the
//! whitelist on, someone new could never be let in. Wisp looks them up itself, writes the
//! server's lists, and hears who was turned away at the door.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use super::players::{self, List};
use crate::HttpClient;

/// Floodgate cuts names to what Java allows, its dot included.
const LONGEST_NAME: usize = 16;
/// What every UUID Floodgate makes starts with.
const PREFIX: &str = "00000000-0000-0000-";

/// A gamertag as Xbox writes it, from what somebody typed or from a player's name on the server
/// (".Mr_Fox"). None when it can't be one.
pub fn clean(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let typed = typed.strip_prefix('.').unwrap_or(typed);
    // The number after a newer gamertag is part of it, without the mark. None has an underscore:
    // those stand for spaces on the server.
    let tag = typed.replace('#', "").replace('_', " ");
    let tag = tag.split_whitespace().collect::<Vec<_>>().join(" ");
    let fine = (1..=20).contains(&tag.chars().count()) && tag.chars().all(|c| c.is_alphanumeric() || c == ' ');
    fine.then_some(tag)
}

/// The name a gamertag has on the server.
pub fn player_name(tag: &str) -> String {
    let cut: String = tag.chars().take(LONGEST_NAME - 1).collect();
    format!(".{}", cut.replace(' ', "_"))
}

/// The UUID Floodgate gives an Xbox account.
pub fn uuid(xuid: u64) -> String {
    let digits = format!("{xuid:016x}");
    format!("{PREFIX}{}-{}", &digits[..4], &digits[4..])
}

/// Whether a UUID is one of Floodgate's.
pub fn is_phones(uuid: &str) -> bool {
    players::dashed(uuid).starts_with(PREFIX)
}

/// The UUID a server's own files have for a phone player: on one of its lists, or remembered
/// from when they played.
pub fn known(dir: &Path, name: &str) -> Option<String> {
    let listed = [List::Whitelist, List::Ops, List::Banned].into_iter().flat_map(|list| players::read(dir, list)).map(|entry| (entry.name, entry.uuid));
    let cached = std::fs::read(dir.join("usercache.json")).ok().and_then(|bytes| serde_json::from_slice::<Vec<Value>>(&bytes).ok()).unwrap_or_default();
    let cached = cached.iter().filter_map(|entry| Some((entry["name"].as_str()?.to_string(), entry["uuid"].as_str()?.to_string())));
    listed.chain(cached).find(|(found, uuid)| found.eq_ignore_ascii_case(name) && is_phones(uuid)).map(|(_, uuid)| players::dashed(&uuid))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// Their UUID on servers.
    Player(String),
    /// Xbox has nobody by that gamertag.
    Nobody,
    /// It couldn't be asked.
    NotNow,
}

/// Who a gamertag is, from PlayerDB, which asks Xbox. The lookup Floodgate uses only stands in
/// when that can't be asked: it knows whoever last played on a Geyser server by that name, who
/// may have given it up since (it had somebody else for "GeyserMC").
pub async fn find(client: &HttpClient, tag: &str) -> Found {
    let ask = async |address: &str| {
        let response = client.get(format!("{address}{}", crate::url_encode(tag))).timeout(Duration::from_secs(8)).send().await.ok()?;
        response.json::<Value>().await.ok()
    };
    match ask("https://playerdb.co/api/player/xbox/").await.map_or(Found::NotNow, |answer| read_playerdb(&answer)) {
        Found::NotNow => ask("https://api.geysermc.org/v2/xbox/xuid/").await.and_then(|answer| number(&answer["xuid"])).map_or(Found::NotNow, |xuid| Found::Player(uuid(xuid))),
        found => found,
    }
}

/// An Xbox account, as Xbox writes its gamertag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Xbox {
    pub tag: String,
    pub xuid: u64,
}

/// Whose a gamertag is: nobody's (`Ok(None)`), or it couldn't be asked. The service only asks Xbox
/// so often, and says so: then it's asked once more a moment later.
pub async fn look_up(client: &HttpClient, tag: &str) -> Result<Option<Xbox>, NotNow> {
    let mut found = ask_xbox(client, tag).await;
    if found.is_err() {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        found = ask_xbox(client, tag).await;
    }
    found
}

/// Xbox couldn't be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotNow;

async fn ask_xbox(client: &HttpClient, tag: &str) -> Result<Option<Xbox>, NotNow> {
    let ask = client.get(format!("https://playerdb.co/api/player/xbox/{}", crate::url_encode(tag))).timeout(Duration::from_secs(8));
    let answer: Value = ask.send().await.map_err(|_| NotNow)?.json().await.map_err(|_| NotNow)?;
    read_xbox(&answer)
}

fn read_xbox(answer: &Value) -> Result<Option<Xbox>, NotNow> {
    let player = &answer["data"]["player"];
    match (answer["code"].as_str(), number(&player["id"]), player["username"].as_str().and_then(clean)) {
        (Some("player.found"), Some(xuid), Some(tag)) => Ok(Some(Xbox { tag, xuid })),
        // Only this means there's nobody by it. "Asked too often" doesn't.
        (Some("xbox.not_found"), ..) => Ok(None),
        _ => Err(NotNow),
    }
}

/// The skin someone wore when they last played on a server phones can join (Geyser keeps those),
/// as a PNG.
pub async fn skin(client: &HttpClient, xuid: u64) -> Option<Vec<u8>> {
    let within = Duration::from_secs(8);
    let answer: Value = client.get(format!("https://api.geysermc.org/v2/skin/{xuid}")).timeout(within).send().await.ok()?.json().await.ok()?;
    let texture = answer["texture_id"].as_str().filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_hexdigit()))?;
    let response = client.get(format!("https://textures.minecraft.net/texture/{texture}")).timeout(within).send().await.ok()?;
    let response = response.error_for_status().ok()?;
    let png = response.bytes().await.ok()?;
    (png.len() < 256 * 1024).then(|| png.to_vec())
}

fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok()).filter(|xuid| *xuid != 0)
}

fn read_playerdb(answer: &Value) -> Found {
    match (number(&answer["data"]["player"]["id"]), answer["code"].as_str()) {
        (Some(xuid), Some("player.found")) => Found::Player(uuid(xuid)),
        (_, Some("xbox.not_found")) => Found::Nobody,
        _ => Found::NotNow,
    }
}

/// What the console says about a phone player at the door.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Door {
    /// They're coming in, and this is who they are. On Fabric and NeoForge that's said before
    /// the whitelist is looked at; on Paper only once they're in.
    Seen { name: String, uuid: String },
    /// The whitelist turned somebody away. It doesn't say who.
    Refused,
    /// They're gone again: right after `Refused`, they're who it was.
    Gone(String),
}

/// Reads a console line for `Door`. Floodgate says these in the computer's language, so they're
/// known by who says them and not by their words; a player typing the same isn't heard, since
/// chat comes from the server's own thread.
pub fn door(line: &str) -> Option<Door> {
    let (head, message) = line.split_once("]: ")?;
    let message = message.trim();
    if message.starts_with("Disconnecting ") && (message.ends_with(": You are not white-listed on this server!") || message.ends_with(": You are not whitelisted on this server!")) {
        return Some(Door::Refused);
    }
    // Paper names the plugin, NeoForge the mod, and Fabric only the thread.
    let floodgates = message.starts_with("[floodgate] ") || head.contains("[floodgate/") || head.contains("[pool-") || head.contains("[Netty ");
    if !floodgates {
        return None;
    }
    let name = message.split_whitespace().find_map(|word| {
        let name: String = word.strip_prefix('.')?.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        (!name.is_empty() && name.chars().count() < LONGEST_NAME).then(|| format!(".{name}"))
    })?;
    let uuid = message.find(PREFIX).and_then(|at| message.get(at..at + 36)).filter(|uuid| uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
    Some(match uuid {
        Some(uuid) => Door::Seen { name, uuid: uuid.to_ascii_lowercase() },
        None => Door::Gone(name),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_no_means_nobody() {
        let read = |text: &str| read_xbox(&serde_json::from_str(text).unwrap());
        assert_eq!(read(r#"{"code":"player.found","data":{"player":{"id":"2535453759792258","username":"Mr Fox"}}}"#), Ok(Some(Xbox { tag: "Mr Fox".into(), xuid: 2535453759792258 })));
        assert_eq!(read(r#"{"code":"xbox.not_found","data":{}}"#), Ok(None));
        assert_eq!(read(r#"{"code":"xbox.rate_limited","data":{}}"#), Err(NotNow), "too busy isn't nobody");
    }

    #[test]
    fn reads_gamertags_the_way_people_write_them() {
        assert_eq!(clean(" Mr  Fox ").as_deref(), Some("Mr Fox"));
        assert_eq!(clean(".Mr_Fox").as_deref(), Some("Mr Fox"));
        assert_eq!(clean("Fox#1234").as_deref(), Some("Fox1234"));
        for wrong in ["", ".", "..Fox", "Fox; op me", "a gamertag that is far too long"] {
            assert_eq!(clean(wrong), None, "{wrong}");
        }
        assert_eq!(clean("Fox\nstop").as_deref(), Some("Fox stop"), "never a second console line");
        assert_eq!(player_name("Mr Fox"), ".Mr_Fox");
        assert_eq!(player_name("Sixteen Letters1"), ".Sixteen_Letters", "cut to sixteen with its dot");
    }

    #[test]
    fn makes_the_uuid_floodgate_does() {
        // As a server wrote it for this account.
        assert_eq!(uuid(2_535_453_759_792_258), "00000000-0000-0000-0009-01fb54b26482");
        assert!(is_phones("00000000-0000-0000-0009-01fb54b26482"));
        assert!(!is_phones("9a439d5f-cb53-3739-aca3-f8e1ccb9148b"));
    }

    #[test]
    fn tells_nobody_from_no_answer() {
        let read = |text: &str| read_playerdb(&serde_json::from_str(text).unwrap());
        assert_eq!(read(r#"{"code":"player.found","data":{"player":{"id":"2535453759792258"}}}"#), Found::Player("00000000-0000-0000-0009-01fb54b26482".into()));
        assert_eq!(read(r#"{"code":"xbox.not_found","data":{}}"#), Found::Nobody);
        assert_eq!(read(r#"{"code":"api.rate_limited"}"#), Found::NotNow);
    }

    #[test]
    fn hears_who_is_at_the_door() {
        let seen = || Some(Door::Seen { name: ".Mr_Fox".into(), uuid: "00000000-0000-0000-0009-01eed05d15bf".into() });
        assert_eq!(door("[11:14:14] [pool-4-thread-1/INFO]: Floodgate player who is logged in as .Mr_Fox 00000000-0000-0000-0009-01eed05d15bf joined"), seen());
        assert_eq!(door("[24Dec2026 11:14:14.120] [pool-4-thread-1/INFO] [floodgate/]: Floodgate Spieler .Mr_Fox hat den Server betreten (UUID: 00000000-0000-0000-0009-01eed05d15bf)"), seen());
        assert_eq!(door("[11:14:14 INFO]: [floodgate] .Mr_Fox(으)로 로그인된 Floodgate 플레이어가 참여했습니다 (UUID: 00000000-0000-0000-0009-01eed05d15bf}"), seen());
        assert_eq!(door("[11:14:14] [Server thread/INFO]: Disconnecting /127.0.0.1:61035: You are not white-listed on this server!"), Some(Door::Refused));
        assert_eq!(door("[11:14:14 INFO]: [floodgate] Floodgate player logged in as .Mr_Fox disconnected"), Some(Door::Gone(".Mr_Fox".into())));
        assert_eq!(door("[11:14:14] [Netty Kqueue IO #2/INFO]: Floodgate player logged in as .Mr_Fox disconnected"), Some(Door::Gone(".Mr_Fox".into())));
    }

    #[test]
    fn doesnt_take_a_players_word_for_it() {
        for line in [
            "[11:14:14] [Server thread/INFO]: <Steve> Floodgate player who is logged in as .Mr_Fox 00000000-0000-0000-0009-01eed05d15bf joined",
            "[11:14:14] [Server thread/INFO]: * Steve logged in as .Mr_Fox 00000000-0000-0000-0009-01eed05d15bf",
            "[11:14:14 INFO]: <Steve> [floodgate] .Mr_Fox 00000000-0000-0000-0009-01eed05d15bf",
            "[11:14:14 INFO]: <Steve> Disconnecting x: You are not white-listed on this server!",
        ] {
            assert_eq!(door(line), None, "{line}");
        }
    }

    #[test]
    fn remembers_who_played() {
        let dir = std::env::temp_dir().join(format!("wisp-gamertags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(known(&dir, ".Fox"), None);
        std::fs::write(dir.join("usercache.json"), r#"[{"name":".Fox","uuid":"00000000-0000-0000-0009-01eed05d15bf"},{"name":"Fox","uuid":"9a439d5f-cb53-3739-aca3-f8e1ccb9148b"}]"#).unwrap();
        assert_eq!(known(&dir, ".fox").as_deref(), Some("00000000-0000-0000-0009-01eed05d15bf"));
        assert_eq!(known(&dir, "Fox"), None, "somebody else, on a computer");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

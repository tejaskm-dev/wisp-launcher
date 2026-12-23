//! Who may join and who's in charge: the whitelist, operators and bans a server keeps as JSON
//! lists beside server.properties. While the server runs it owns these files (it rewrites them
//! from memory), so changes then go through its console; while it's stopped Wisp edits them,
//! keeping the fields the server wrote.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum List {
    Whitelist,
    Ops,
    Banned,
}

impl List {
    pub fn file(self) -> &'static str {
        match self {
            Self::Whitelist => "whitelist.json",
            Self::Ops => "ops.json",
            Self::Banned => "banned-players.json",
        }
    }

    /// The console command that adds or takes a name off the list while the server runs.
    pub fn command(self, add: bool, name: &str) -> String {
        match (self, add) {
            // Floodgate keeps the names of players on phones, by their gamertag.
            (Self::Whitelist, _) if name.starts_with('.') => format!("fwhitelist {} {}", if add { "add" } else { "remove" }, name.trim_start_matches('.')),
            (Self::Whitelist, true) => format!("whitelist add {name}"),
            (Self::Whitelist, false) => format!("whitelist remove {name}"),
            (Self::Ops, true) => format!("op {name}"),
            (Self::Ops, false) => format!("deop {name}"),
            (Self::Banned, true) => format!("ban {name}"),
            (Self::Banned, false) => format!("pardon {name}"),
        }
    }
}

/// A name a server can have a player under: a Minecraft one, or a phone player's (Floodgate puts
/// a dot before those).
pub fn valid_name(name: &str) -> bool {
    crate::accounts::valid_username(name.strip_prefix('.').unwrap_or(name))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// With dashes, the way the server writes it.
    pub uuid: String,
    pub name: String,
}

/// "9a439d5fcb533739aca3f8e1ccb9148b" → "9a439d5f-cb53-3739-aca3-f8e1ccb9148b". Already-dashed
/// UUIDs come back as they are.
pub fn dashed(uuid: &str) -> String {
    let plain: String = uuid.chars().filter(|c| *c != '-').collect::<String>().to_ascii_lowercase();
    if plain.len() != 32 || !plain.chars().all(|c| c.is_ascii_hexdigit()) {
        return uuid.to_string();
    }
    format!("{}-{}-{}-{}-{}", &plain[..8], &plain[8..12], &plain[12..16], &plain[16..20], &plain[20..])
}

fn read_values(dir: &Path, list: List) -> Vec<Value> {
    std::fs::read(dir.join(list.file()))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<Value>>(&bytes).ok())
        .unwrap_or_default()
}

fn write_values(dir: &Path, list: List, values: &[Value]) -> std::io::Result<()> {
    let temp = dir.join(format!("{}.tmp", list.file()));
    std::fs::write(&temp, serde_json::to_vec_pretty(values).map_err(std::io::Error::other)?)?;
    std::fs::rename(temp, dir.join(list.file()))
}

/// The names on a list.
pub fn read(dir: &Path, list: List) -> Vec<Entry> {
    read_values(dir, list)
        .into_iter()
        .filter_map(|value| {
            Some(Entry { uuid: value["uuid"].as_str().unwrap_or_default().to_string(), name: value["name"].as_str()?.to_string() })
        })
        .collect()
}

/// Whether a player is banned right now. A list that can't be read counts as one they're on: it's
/// never taken for nobody being banned.
pub fn is_banned(dir: &Path, name: &str, now: i64) -> bool {
    let bytes = match std::fs::read(dir.join(List::Banned.file())) {
        Ok(bytes) => bytes,
        Err(error) => return error.kind() != std::io::ErrorKind::NotFound,
    };
    let Ok(values) = serde_json::from_slice::<Vec<Value>>(&bytes) else {
        return true;
    };
    values.iter().any(|value| value["name"].as_str().is_some_and(|found| found.eq_ignore_ascii_case(name)) && value["expires"].as_str().and_then(when).is_none_or(|ends| ends > now))
}

/// `2026-12-22 19:30:38 +0530`, as the game writes a ban's dates, in Unix milliseconds. None for
/// "forever", and anything else.
fn when(text: &str) -> Option<i64> {
    let mut parts = text.split(' ');
    let (date, clock, zone) = (parts.next()?, parts.next()?, parts.next()?);
    let numbers = |text: &str, by: char| text.split(by).map(|part| part.parse::<i64>().ok()).collect::<Option<Vec<_>>>().filter(|numbers| numbers.len() == 3);
    let (date, clock) = (numbers(date, '-')?, numbers(clock, ':')?);
    let ahead = zone.parse::<i64>().ok()?;
    // Howard Hinnant's days-from-civil.
    let (year, month) = if date[1] > 2 { (date[0], date[1] - 3) } else { (date[0] - 1, date[1] + 9) };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + (153 * month + 2) / 5 + date[2] - 1 - 719_468;
    Some((((days * 24 + clock[0]) * 60 + clock[1] - (ahead / 100 * 60 + ahead % 100)) * 60 + clock[2]) * 1000)
}

/// Puts someone on a list (stopped servers only). `uuid` may be plain or dashed; `now` is Unix
/// milliseconds, for a ban's date.
pub fn add(dir: &Path, list: List, name: &str, uuid: &str, now: i64) -> std::io::Result<()> {
    let mut values = read_values(dir, list);
    values.retain(|value| !value["name"].as_str().is_some_and(|found| found.eq_ignore_ascii_case(name)));
    let uuid = dashed(uuid);
    values.push(match list {
        List::Whitelist => json!({ "uuid": uuid, "name": name }),
        List::Ops => json!({ "uuid": uuid, "name": name, "level": 4, "bypassesPlayerLimit": false }),
        List::Banned => json!({
            "uuid": uuid,
            "name": name,
            "created": java_date(now),
            "source": "Wisp",
            "expires": "forever",
            "reason": "Banned by an operator.",
        }),
    });
    write_values(dir, list, &values)
}

/// Whether a list has a player, by UUID: that's what the game goes by.
pub fn has(dir: &Path, list: List, uuid: &str) -> bool {
    let uuid = dashed(uuid);
    read(dir, list).iter().any(|entry| dashed(&entry.uuid) == uuid)
}

/// Puts a player on the whitelist unless they're on it already (stopped servers only). True when
/// they weren't. A list nobody can read (edited by hand, say) is left as it is, with an error.
pub fn let_in(dir: &Path, name: &str, uuid: &str) -> std::io::Result<bool> {
    match std::fs::read(dir.join(List::Whitelist.file())) {
        Ok(bytes) if !bytes.trim_ascii().is_empty() => drop(serde_json::from_slice::<Vec<Value>>(&bytes)?),
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    if has(dir, List::Whitelist, uuid) {
        return Ok(false);
    }
    add(dir, List::Whitelist, name, uuid, 0)?;
    Ok(true)
}

/// Makes someone an operator at a level, 1 to 4 (stopped servers only). An entry they already
/// have keeps its other fields.
pub fn set_op_level(dir: &Path, name: &str, uuid: &str, level: u8) -> std::io::Result<()> {
    let mut values = read_values(dir, List::Ops);
    let level = level.clamp(1, 4);
    match values.iter_mut().find(|value| value["name"].as_str().is_some_and(|found| found.eq_ignore_ascii_case(name))) {
        Some(entry) if entry["level"].as_u64() == Some(u64::from(level)) => return Ok(()),
        Some(entry) => entry["level"] = level.into(),
        None => values.push(json!({ "uuid": dashed(uuid), "name": name, "level": level, "bypassesPlayerLimit": false })),
    }
    write_values(dir, List::Ops, &values)
}

/// Takes someone off a list (stopped servers only). False when they weren't on it.
pub fn remove(dir: &Path, list: List, name: &str) -> std::io::Result<bool> {
    let mut values = read_values(dir, list);
    let before = values.len();
    values.retain(|value| !value["name"].as_str().is_some_and(|found| found.eq_ignore_ascii_case(name)));
    if values.len() == before {
        return Ok(false);
    }
    write_values(dir, list, &values)?;
    Ok(true)
}

/// Puts right the entries a running server wrote under a name in the wrong case. A server writes
/// a name in lower case before looking it up, and for offline players (whose UUID comes from the
/// name exactly as written) it then makes up a player who never joins: "op alex" for Alex.
/// `written` says how a name is really written, when that's known. An entry whose name it knows
/// in another case, and whose UUID is the offline one of the wrong name, gets the right name and
/// its UUID; the same player listed twice is listed once. How many entries changed.
pub fn repair(dir: &Path, list: List, written: &dyn Fn(&str) -> Option<String>) -> std::io::Result<usize> {
    let mut values = read_values(dir, list);
    let mut fixed = 0;
    for value in &mut values {
        let Some(name) = value["name"].as_str().map(str::to_string) else {
            continue;
        };
        let Some(real) = written(&name).filter(|real| *real != name && real.eq_ignore_ascii_case(&name)) else {
            continue;
        };
        let uuid = value["uuid"].as_str().map(dashed).unwrap_or_default();
        if uuid != dashed(&crate::accounts::offline_uuid(&name)) {
            // A UUID from somewhere else (Mojang's, say): the entry may well be right.
            continue;
        }
        value["name"] = real.clone().into();
        value["uuid"] = dashed(&crate::accounts::offline_uuid(&real)).into();
        fixed += 1;
    }
    let mut seen = std::collections::HashSet::new();
    let before = values.len();
    values.retain(|value| seen.insert(value["uuid"].as_str().map(dashed).unwrap_or_default().to_string() + value["name"].as_str().unwrap_or_default()));
    fixed += before - values.len();
    if fixed > 0 {
        write_values(dir, list, &values)?;
    }
    Ok(fixed)
}

/// Names (as written) of the players a server remembers seeing, from its name cache. Only names
/// with a capital letter count: the server also caches the lower-case stand-ins it made up, which
/// look exactly like a real all-lower-case name (and learning those would change nothing anyway).
pub fn cached_names(dir: &Path) -> Vec<String> {
    let Ok(bytes) = std::fs::read(dir.join("usercache.json")) else {
        return Vec::new();
    };
    let Ok(entries) = serde_json::from_slice::<Vec<Value>>(&bytes) else {
        return Vec::new();
    };
    entries.iter().filter_map(|entry| entry["name"].as_str()).filter(|name| name.chars().any(|c| c.is_ascii_uppercase())).map(str::to_string).collect()
}

/// Entries on `list` that name `player` in another case (the server made them up; see `repair`).
pub fn named_otherwise(dir: &Path, list: List, player: &str) -> bool {
    read(dir, list).iter().any(|entry| entry.name != player && entry.name.eq_ignore_ascii_case(player)) && !read(dir, list).iter().any(|entry| entry.name == player)
}

/// A player's UUID (plain hex) and name as Mojang has them, looked up by name, for servers that
/// check accounts. None when there's no such player.
pub async fn mojang_profile(client: &crate::HttpClient, name: &str) -> Result<Option<Entry>, String> {
    if !crate::accounts::valid_username(name) {
        return Ok(None);
    }
    let response = client
        .get(format!("https://api.mojang.com/users/profiles/minecraft/{}", crate::url_encode(name)))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if response.status().as_u16() == 204 || response.status().as_u16() == 404 {
        return Ok(None);
    }
    let profile: serde_json::Value = response.error_for_status().map_err(|error| error.to_string())?.json().await.map_err(|error| error.to_string())?;
    Ok(Some(Entry { uuid: profile["id"].as_str().unwrap_or_default().to_string(), name: profile["name"].as_str().unwrap_or(name).to_string() }))
}

/// A date the way the server writes ban dates: "2026-11-19 14:03:07 +0000".
fn java_date(now_ms: i64) -> String {
    let seconds = now_ms.div_euclid(1000);
    let days = seconds.div_euclid(86_400);
    let time = seconds.rem_euclid(86_400);
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} +0000", time / 3600, time % 3600 / 60, time % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ban_counts_until_it_ends_and_a_list_nobody_can_read_counts() {
        assert_eq!(when("2026-12-22 19:30:38 +0530"), Some(1_797_948_038_000));
        assert_eq!(when("1970-01-01 00:00:00 +0000"), Some(0));
        assert_eq!(when("forever"), None);
        let dir = std::env::temp_dir().join(format!("wisp-bans-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("banned-players.json");
        assert!(!is_banned(&dir, "Alex", 0));
        std::fs::write(&file, r#"[{"name":"Alex","expires":"2026-12-22 19:30:38 +0530"},{"name":"Eve","expires":"forever"}]"#).unwrap();
        assert!(is_banned(&dir, "alex", 1_797_948_037_000));
        assert!(!is_banned(&dir, "Alex", 1_797_948_039_000));
        assert!(is_banned(&dir, "Eve", i64::MAX));
        assert!(!is_banned(&dir, "Steve", 0));
        std::fs::write(&file, "[{\"na").unwrap();
        assert!(is_banned(&dir, "Steve", 0));
        std::fs::remove_dir_all(dir).unwrap();
    }


    #[test]
    fn operator_levels_change_in_place() {
        let dir = std::env::temp_dir().join(format!("wisp-op-levels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ops.json"), br#"[{"uuid":"b50ad385-829d-3141-a216-7e7d7539ba7f","name":"Notch","level":4,"bypassesPlayerLimit":true}]"#).unwrap();
        set_op_level(&dir, "notch", "ignored", 3).unwrap();
        set_op_level(&dir, "Alex", "9a439d5fcb533739aca3f8e1ccb9148b", 2).unwrap();
        let values = read_values(&dir, List::Ops);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(values[0]["level"], 3);
        assert_eq!(values[0]["bypassesPlayerLimit"], true, "the rest of the entry stays");
        assert_eq!(values[1]["level"], 2);
        assert_eq!(values[1]["uuid"], "9a439d5f-cb53-3739-aca3-f8e1ccb9148b");
    }

    #[test]
    fn lists_keep_what_the_server_wrote() {
        let dir = std::env::temp_dir().join(format!("wisp-players-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ops.json"), br#"[{"uuid":"b50ad385-829d-3141-a216-7e7d7539ba7f","name":"Notch","level":2,"bypassesPlayerLimit":true}]"#).unwrap();
        assert_eq!(read(&dir, List::Ops), vec![Entry { uuid: "b50ad385-829d-3141-a216-7e7d7539ba7f".into(), name: "Notch".into() }]);
        add(&dir, List::Ops, "Alex", "9a439d5fcb533739aca3f8e1ccb9148b", 0).unwrap();
        let values = read_values(&dir, List::Ops);
        assert_eq!(values[0]["level"], 2, "the server's own fields stay");
        assert_eq!(values[1]["uuid"], "9a439d5f-cb53-3739-aca3-f8e1ccb9148b");
        assert_eq!(values[1]["level"], 4);
        // Names aren't case-sensitive, and adding again replaces.
        add(&dir, List::Ops, "alex", "9a439d5fcb533739aca3f8e1ccb9148b", 0).unwrap();
        assert_eq!(read(&dir, List::Ops).len(), 2);
        assert!(remove(&dir, List::Ops, "NOTCH").unwrap());
        assert!(!remove(&dir, List::Ops, "Notch").unwrap());
        add(&dir, List::Banned, "Griefer", "00000000000000000000000000000001", 1_795_000_000_000).unwrap();
        assert_eq!(read_values(&dir, List::Banned)[0]["created"], "2026-11-18 11:06:40 +0000");
        assert!(read(&dir, List::Whitelist).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn someone_is_let_in_once_by_uuid_and_a_broken_list_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("wisp-let-in-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("whitelist.json");
        let owner = crate::accounts::offline_uuid("Owner");
        // A new server has no list yet, and one that has run has an empty one.
        assert!(let_in(&dir, "Owner", &owner).unwrap());
        assert_eq!(read(&dir, List::Whitelist), vec![Entry { uuid: dashed(&owner), name: "Owner".into() }]);
        std::fs::write(&file, "[]").unwrap();
        assert!(let_in(&dir, "Owner", &owner).unwrap());
        assert!(!let_in(&dir, "Owner", &dashed(&owner)).unwrap(), "once is enough, dashes or not");
        // The right name with someone else's UUID wouldn't let them in: it's replaced, and the others stay.
        let made_up = dashed(&crate::accounts::offline_uuid("owner"));
        let friend = dashed(&crate::accounts::offline_uuid("Friend"));
        std::fs::write(&file, serde_json::to_vec(&json!([{ "uuid": friend, "name": "Friend" }, { "uuid": made_up, "name": "owner" }])).unwrap()).unwrap();
        assert!(!has(&dir, List::Whitelist, &owner));
        assert!(let_in(&dir, "Owner", &owner).unwrap());
        assert_eq!(read(&dir, List::Whitelist).iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(), ["Friend", "Owner"]);
        assert!(has(&dir, List::Whitelist, &owner) && has(&dir, List::Whitelist, &friend));
        // A list with a slip in it isn't thrown away.
        let slip = r#"[{"uuid":"x","name":"Friend",}]"#;
        std::fs::write(&file, slip).unwrap();
        assert!(let_in(&dir, "Owner", &owner).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), slip);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lists_a_server_wrote_in_lower_case_are_put_right() {
        let dir = std::env::temp_dir().join(format!("wisp-players-repair-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wrong = dashed(&crate::accounts::offline_uuid("tejas"));
        let right = dashed(&crate::accounts::offline_uuid("Tejas"));
        // What "op Tejas" on a running server wrote: the lower-case name and its made-up UUID, plus
        // a Mojang player whose name it got in lower case too, and Alex listed twice.
        let mojang = "069a79f4-44e9-4726-a5be-fca90e38aaf5";
        std::fs::write(
            dir.join("ops.json"),
            serde_json::to_vec(&json!([
                { "uuid": wrong, "name": "tejas", "level": 4, "bypassesPlayerLimit": false },
                { "uuid": mojang, "name": "notch", "level": 4, "bypassesPlayerLimit": false },
                { "uuid": dashed(&crate::accounts::offline_uuid("Alex")), "name": "Alex", "level": 4, "bypassesPlayerLimit": false },
                { "uuid": dashed(&crate::accounts::offline_uuid("Alex")), "name": "Alex", "level": 4, "bypassesPlayerLimit": false },
            ]))
            .unwrap(),
        )
        .unwrap();
        assert!(named_otherwise(&dir, List::Ops, "Tejas"));
        assert!(!named_otherwise(&dir, List::Ops, "Alex"));
        let written = |name: &str| match name.to_ascii_lowercase().as_str() {
            "tejas" => Some("Tejas".to_string()),
            "notch" => Some("Notch".to_string()),
            _ => None,
        };
        assert_eq!(repair(&dir, List::Ops, &written).unwrap(), 2);
        let values = read_values(&dir, List::Ops);
        assert_eq!(values.len(), 3);
        assert_eq!((values[0]["name"].as_str(), values[0]["uuid"].as_str()), (Some("Tejas"), Some(right.as_str())));
        assert_eq!(values[0]["level"], 4, "the rest of the entry stays");
        assert_eq!(values[1]["name"], "notch", "a UUID that isn't the made-up one is left alone");
        assert!(!named_otherwise(&dir, List::Ops, "Tejas"));
        assert_eq!(repair(&dir, List::Ops, &written).unwrap(), 0, "nothing more to do");
        std::fs::write(dir.join("usercache.json"), br#"[{"name":"Tejas","uuid":"x","expiresOn":"y"},{"name":"tejas","uuid":"z","expiresOn":"y"}]"#).unwrap();
        assert_eq!(cached_names(&dir), vec!["Tejas".to_string()]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn commands_and_uuids() {
        assert_eq!(List::Whitelist.command(true, "Alex"), "whitelist add Alex");
        assert_eq!(List::Banned.command(false, "Alex"), "pardon Alex");
        assert_eq!(List::Whitelist.command(true, ".Alex"), "fwhitelist add Alex");
        assert_eq!(List::Banned.command(true, ".Alex"), "ban .Alex");
        assert!(valid_name(".Alex") && valid_name("Alex") && !valid_name("..Alex") && !valid_name(".Alex; op me"));
        assert_eq!(dashed("B50AD385829D3141A2167E7D7539BA7F"), "b50ad385-829d-3141-a216-7e7d7539ba7f");
        assert_eq!(dashed("not-a-uuid"), "not-a-uuid");
        assert_eq!(java_date(0), "1970-01-01 00:00:00 +0000");
    }
}

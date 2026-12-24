//! What a session needs to become a card in the Journal's album: what was done in it (from the
//! game's own statistics), where it ended, and, for players who want them, which pictures of their
//! worlds are still to be drawn. A world as it was after an older session is in its restore point.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::journal::{Entry, Event};
use crate::nbt::{self, Tag};
use crate::snapshots::{SnapshotError, Snapshots, Summary};
use crate::spectate::Outlook;

/// What a player did in one session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Tally {
    pub mined: u64,
    /// The block mined most, e.g. "minecraft:deepslate".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub most_mined: Option<String>,
    /// Every way of getting somewhere but falling, in metres.
    pub travelled: u64,
    pub deaths: u64,
    pub mobs: u64,
    /// Advancements made, by their names in the game.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub advancements: Vec<String>,
}

/// Somewhere in a world.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spot {
    pub dimension: String,
    pub at: [i32; 3],
}

/// What the game has counted for one player of a world, ever.
#[derive(Debug, Clone, Default)]
struct Totals {
    played: u64,
    mined: HashMap<String, u64>,
    travelled: u64,
    deaths: u64,
    mobs: u64,
    advancements: BTreeSet<String>,
}

/// Every world's totals before a session, to know afterwards what's new.
#[derive(Debug, Clone, Default)]
pub struct Before(HashMap<PathBuf, HashMap<String, Totals>>);

impl Before {
    pub fn of(worlds: impl IntoIterator<Item = PathBuf>) -> Before {
        Before(worlds.into_iter().map(|world| (world.clone(), totals(&world))).collect())
    }
}

/// The files the game keeps per player, in this version's folder or the older ones'.
fn per_player(world: &Path, new: &str, old: &str, kind: &str) -> Vec<(String, PathBuf)> {
    let folder = [world.join("players").join(new), world.join(old)].into_iter().find(|dir| dir.is_dir());
    folder
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|found| found == kind))
        .filter_map(|path| Some((path.file_stem()?.to_str()?.replace('-', "").to_lowercase(), path)))
        .collect()
}

fn json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn totals(world: &Path) -> HashMap<String, Totals> {
    let mut all: HashMap<String, Totals> = HashMap::new();
    for (player, path) in per_player(world, "stats", "stats", "json") {
        let Some(stats) = json(&path).and_then(|file| file.get("stats").cloned()) else { continue };
        let custom = |name: &str| stats["minecraft:custom"][format!("minecraft:{name}")].as_u64().unwrap_or(0);
        let ways = stats["minecraft:custom"].as_object().into_iter().flatten();
        let one = all.entry(player).or_default();
        one.played = custom("play_time").max(custom("play_one_minute"));
        one.mined = stats["minecraft:mined"].as_object().into_iter().flatten().filter_map(|(block, count)| Some((block.clone(), count.as_u64()?))).collect();
        one.travelled = ways.filter(|(name, _)| name.ends_with("_one_cm") && *name != "minecraft:fall_one_cm").filter_map(|(_, far)| far.as_u64()).sum();
        one.deaths = custom("deaths");
        one.mobs = custom("mob_kills");
    }
    for (player, path) in per_player(world, "advancements", "advancements", "json") {
        let Some(Value::Object(made)) = json(&path) else { continue };
        all.entry(player).or_default().advancements = made
            .into_iter()
            // Recipes count as advancements to the game, and each tab begins with one that's nothing.
            .filter(|(id, one)| one["done"] == true && !id.contains("recipes/") && !id.ends_with("/root"))
            .map(|(id, _)| id)
            .collect();
    }
    all
}

/// What was done in these worlds since. Whose it is: `player` where that's known (a server), else
/// whoever played most (a world of one's own, with friends on it now and then).
pub fn since(before: &Before, worlds: &[PathBuf], player: Option<&str>) -> Option<Tally> {
    let mut tally = Tally::default();
    let mut mined: HashMap<String, u64> = HashMap::new();
    let mut played = false;
    for world in worlds {
        let now = totals(world);
        let nothing = Totals::default();
        let earlier = |who: &str| before.0.get(world).and_then(|then| then.get(who)).unwrap_or(&nothing);
        let who = match player {
            Some(player) => now.get_key_value(&player.replace('-', "").to_lowercase()),
            None => now.iter().max_by_key(|(who, one)| one.played.saturating_sub(earlier(who).played)),
        };
        let Some((who, one)) = who else { continue };
        let then = earlier(who);
        if one.played <= then.played {
            continue;
        }
        played = true;
        for (block, count) in &one.mined {
            let new = count.saturating_sub(then.mined.get(block).copied().unwrap_or(0));
            if new > 0 {
                *mined.entry(block.clone()).or_default() += new;
            }
        }
        tally.travelled += one.travelled.saturating_sub(then.travelled) / 100;
        tally.deaths += one.deaths.saturating_sub(then.deaths);
        tally.mobs += one.mobs.saturating_sub(then.mobs);
        tally.advancements.extend(one.advancements.difference(&then.advancements).cloned());
    }
    tally.mined = mined.values().sum();
    tally.most_mined = mined.into_iter().max_by(|(one, a), (other, b)| a.cmp(b).then(other.cmp(one))).map(|(block, _)| block);
    played.then_some(tally)
}

/// Advancements by the names the game shows, read from the player's own copy of it. A mod's keep
/// the last word of their id.
pub fn name_advancements(ids: &mut [String], game: &Path) {
    if ids.is_empty() {
        return;
    }
    let words = std::fs::File::open(game).ok().and_then(|file| zip::ZipArchive::new(file).ok()).and_then(|mut jar| {
        let mut text = Vec::new();
        jar.by_name("assets/minecraft/lang/en_us.json").ok()?.read_to_end(&mut text).ok()?;
        serde_json::from_slice::<HashMap<String, String>>(&text).ok()
    });
    for id in ids {
        let path = id.split_once(':').map_or(id.as_str(), |(_, path)| path);
        let known = words.as_ref().and_then(|words| words.get(&format!("advancements.{}.title", path.replace('/', "."))));
        *id = known.cloned().unwrap_or_else(|| {
            let plain = path.rsplit('/').next().unwrap_or(path).replace('_', " ");
            plain[..1].to_uppercase() + &plain[1..]
        });
    }
}

/// The player whose world this is, or the one named.
fn player_data(world: &Path, player: Option<&str>) -> Option<Tag> {
    let level = nbt::read_file(&world.join("level.dat")).ok();
    let data = level.as_ref().and_then(|level| level.get("Data"));
    let files = per_player(world, "data", "playerdata", "dat");
    let read = |who: &str| files.iter().find(|(found, _)| found == who).and_then(|(_, path)| nbt::read_file(path).ok());
    if let Some(player) = player {
        return read(&player.replace('-', "").to_lowercase());
    }
    if let Some(Tag::IntArray(id)) = data.and_then(|data| data.get("singleplayer_uuid")) {
        let owner: String = id.iter().map(|part| format!("{part:08x}")).collect();
        if let Some(found) = read(&owner) {
            return Some(found);
        }
    }
    // Before 26.1 the owner is in the world's own file.
    data.and_then(|data| data.get("Player")).cloned().or_else(|| match files.as_slice() {
        [(_, only)] => nbt::read_file(only).ok(),
        _ => None,
    })
}

fn dimension(tag: Option<&Tag>) -> String {
    match tag {
        Some(Tag::String(name)) => name.clone(),
        other => match other.and_then(Tag::as_i64) {
            Some(-1) => "minecraft:the_nether",
            Some(1) => "minecraft:the_end",
            _ => "minecraft:overworld",
        }
        .into(),
    }
}

/// Where the player stood when the world was last saved.
pub fn left_at(world: &Path, player: Option<&str>) -> Option<Spot> {
    let data = player_data(world, player)?;
    let Some(Tag::List(at)) = data.get("Pos") else { return None };
    let at: Vec<i32> = at.iter().filter_map(|one| if let Tag::Double(one) = one { Some(one.floor() as i32) } else { None }).collect();
    Some(Spot { dimension: dimension(data.get("Dimension")), at: at.try_into().ok()? })
}

/// Where the player lives: their bed, or none if they've never slept.
pub fn home_of(world: &Path, player: Option<&str>) -> Option<Spot> {
    let data = player_data(world, player)?;
    if let Some(respawn) = data.get("respawn") {
        let Some(Tag::IntArray(at)) = respawn.get("pos") else { return None };
        return Some(Spot { dimension: dimension(respawn.get("dimension")), at: at.clone().try_into().ok()? });
    }
    let number = |key: &str| data.get(key).and_then(Tag::as_i64).map(|at| at as i32);
    Some(Spot { dimension: dimension(data.get("SpawnDimension")), at: [number("SpawnX")?, number("SpawnY")?, number("SpawnZ")?] })
}

/// Which files of a restore point have what's told about its players.
fn about_players(path: &str) -> bool {
    path == "level.dat" || path.starts_with("data/minecraft/world_clocks") || (path.ends_with(".dat") && (path.starts_with("players/data/") || path.starts_with("playerdata/")))
}

/// Whether a file of a world has land within so many blocks of a spot.
fn land_near(path: &str, spots: &[Spot], reach: i32) -> bool {
    let Some(name) = path.rsplit('/').next().and_then(|name| name.strip_prefix("r.")).and_then(|name| name.strip_suffix(".mca")) else { return false };
    if !path.contains("region/") {
        return false;
    }
    let Some((rx, rz)) = name.split_once('.').and_then(|(x, z)| Some((x.parse::<i32>().ok()?, z.parse::<i32>().ok()?))) else { return false };
    spots.iter().any(|spot| {
        let place = match spot.dimension.as_str() {
            "minecraft:the_nether" => path.starts_with("DIM-1/"),
            "minecraft:the_end" => path.starts_with("DIM1/"),
            _ => path.starts_with("region/"),
        } || path.contains(&format!("dimensions/{}/", spot.dimension.replace(':', "/")));
        let within = |region: i32, at: i32| (at - reach) >> 9 <= region && region <= (at + reach) >> 9;
        place && within(rx, spot.at[0]) && within(rz, spot.at[2])
    })
}

/// Takes what's needed of a world as it was at a restore point out into a folder: first who was
/// where, then the land around there and around the other spots given.
pub fn take_out(snapshots: &Snapshots, point: &str, into: &Path, others: &[Spot], reach: i32) -> Result<(), SnapshotError> {
    snapshots.take_out(point, into, &about_players)?;
    let mut spots: Vec<Spot> = others.to_vec();
    spots.extend(left_at(into, None));
    spots.extend(home_of(into, None));
    if spots.is_empty() {
        spots.push(Spot { dimension: "minecraft:overworld".into(), at: crate::spectate::beginning(into).0 });
    }
    snapshots.take_out(point, into, &|path| land_near(path, &spots, reach))
}

/// Where a picture's world is.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "id")]
pub enum Source {
    /// In its restore point, as it was then.
    Point(String),
    /// Where it always is: nobody has played in it since.
    Now,
    /// One of this computer's servers.
    Server(String),
}

/// A session whose pictures aren't drawn yet.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Due {
    pub entry: String,
    pub instance_id: String,
    pub world: String,
    pub source: Source,
    #[serde(skip)]
    pub left: Option<Spot>,
}

/// A restore point belongs to a session when it was made this soon after it.
const SOON: i64 = 15 * 60_000;

/// The sessions that can still be drawn, the newest first. `sessions` are newest first too;
/// `drawn` have their pictures, `servers` are the ones whose host wants pictures of them.
pub fn due(sessions: &[Entry], points: &[Summary], drawn: &HashSet<String>, servers: &HashSet<String>) -> Vec<Due> {
    let mut later: HashSet<(String, String)> = HashSet::new();
    let mut due = Vec::new();
    for entry in sessions {
        let (Some(instance), Event::Session { ended_at, worlds, hosted, left_at, .. }) = (&entry.instance_id, &entry.event) else { continue };
        let (world, key) = match (hosted, worlds.first()) {
            (Some(server), _) => (String::new(), (String::new(), server.clone())),
            (None, Some(world)) => (world.clone(), (instance.clone(), world.clone())),
            _ => continue,
        };
        let newest = later.insert(key);
        // It counts for "newest" even when it's drawn: the world has moved on since the ones before.
        if drawn.contains(&entry.id) {
            continue;
        }
        let source = match hosted {
            Some(server) if newest && servers.contains(server) => Source::Server(server.clone()),
            Some(_) => continue,
            None => {
                let point = points.iter().filter(|point| point.instance_id == *instance && point.world == world && (ended_at - 60_000..ended_at + SOON).contains(&point.created_at)).min_by_key(|point| (point.created_at - ended_at).abs());
                match point {
                    Some(point) => Source::Point(point.id.clone()),
                    None if newest => Source::Now,
                    None => continue,
                }
            }
        };
        due.push(Due { entry: entry.id.clone(), instance_id: instance.clone(), world, source, left: left_at.clone() });
    }
    due
}

/// The pictures drawn, in a folder of their own beside the journal. They never leave it: nothing
/// that syncs or shares looks there.
pub struct Album {
    dir: PathBuf,
}

/// Each session gets two: where it ended, and its world's home, always from the same place.
pub const KINDS: [&str; 2] = ["spot", "home"];

#[derive(Debug, Clone, Default, Serialize)]
pub struct Pictures {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spot: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<PathBuf>,
}

/// Moved this far, home is somewhere else and is looked at from somewhere else.
const MOVED: i32 = 96;

impl Album {
    pub fn new(journal: &Path) -> Album {
        Album { dir: journal.join("pictures") }
    }

    fn plain(entry: &str) -> bool {
        !entry.is_empty() && entry.len() < 80 && entry.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    }

    pub fn pictures(&self) -> HashMap<String, Pictures> {
        let mut all: HashMap<String, Pictures> = HashMap::new();
        for file in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let path = file.path();
            let Some((entry, kind)) = path.file_name().and_then(|name| name.to_str()).and_then(|name| name.strip_suffix(".jpg")).and_then(|name| name.rsplit_once('.')) else { continue };
            let one = all.entry(entry.to_string()).or_default();
            match kind {
                "spot" => one.spot = Some(path.clone()),
                "home" => one.home = Some(path.clone()),
                _ => {}
            }
        }
        all
    }

    /// Keeps a picture (a JPEG).
    pub fn keep(&self, entry: &str, kind: &str, picture: &[u8]) -> std::io::Result<()> {
        if !Self::plain(entry) || !KINDS.contains(&kind) || !picture.starts_with(&[0xff, 0xd8, 0xff]) {
            return Err(std::io::Error::other("that isn't a picture for the album"));
        }
        std::fs::create_dir_all(&self.dir)?;
        let made = self.dir.join(format!("{entry}.{kind}.new"));
        std::fs::write(&made, picture)?;
        std::fs::rename(made, self.dir.join(format!("{entry}.{kind}.jpg")))
    }

    /// Every drawn picture and what was remembered for drawing them.
    pub fn forget(&self) -> std::io::Result<()> {
        match std::fs::remove_dir_all(&self.dir) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    fn views(&self) -> HashMap<String, Kept> {
        std::fs::read(self.dir.join("views.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// Where a world's home is looked at from, if that's settled and it's still there.
    pub fn view_of(&self, world: &str, home: &Spot) -> Option<Outlook> {
        self.views().remove(world).filter(|kept| kept.home.dimension == home.dimension && (0..3).step_by(2).all(|axis| (kept.home.at[axis] - home.at[axis]).abs() <= MOVED)).map(|kept| kept.view)
    }

    pub fn settle_view(&self, world: &str, home: &Spot, view: &Outlook) -> std::io::Result<()> {
        let mut views = self.views();
        views.insert(world.to_string(), Kept { home: home.clone(), view: view.clone() });
        std::fs::create_dir_all(&self.dir)?;
        std::fs::write(self.dir.join("views.json"), serde_json::to_vec(&views)?)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept {
    home: Spot,
    view: Outlook,
}

#[cfg(test)]
mod tests;

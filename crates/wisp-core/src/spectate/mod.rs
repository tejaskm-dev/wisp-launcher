//! A server's world as somebody floating over it would see it, without joining it: the chunks
//! the server has saved, drawn by Wisp with the blocks of the player's own game.
//!
//! `World` reads and turns chunks into faces; where players are is asked from the server itself
//! (`live`).

mod chunk;
pub mod live;
mod mesh;
mod models;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use mesh::CORNER;
use mesh::Under;

use chunk::Chunk;
use models::Models;

/// How many read chunks are kept, for their neighbours' edges and the next look.
const KEPT: usize = 2048;
/// Fewer finished chunks than this and nobody has been there: Paper makes one of every place by
/// itself, while a single player has hundreds around them.
const BEEN: usize = 9;
/// Where somebody who begins looking is, from the spot they look at. src/spectate/view.ts puts
/// them there.
const BACK: [f64; 3] = [14.7, 24.0, -21.5];

/// One world being looked at.
pub struct World {
    folder: PathBuf,
    models: Models,
    chunks: HashMap<(String, i32, i32), (u32, Option<Arc<Chunk>>)>,
    /// The places somebody has been to, once that's known.
    been: HashSet<String>,
    /// The blocks that changed lately, oldest first, and how many ever did.
    changes: VecDeque<Change>,
    changed: u64,
}

/// A block that isn't what it was.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Change {
    pub number: u64,
    pub dimension: String,
    pub at: [i32; 3],
    /// Something's there now, rather than gone.
    pub placed: bool,
}

/// A chunk to draw.
pub struct Drawn {
    pub x: i32,
    pub z: i32,
    /// When the server saved it (0: it hasn't), to ask again only for what's newer.
    pub stamp: u32,
    /// None: as it was at the stamp asked with.
    pub mesh: Option<(Vec<u8>, Vec<u8>)>,
}

/// A chunk that's asked for: what the asker has already, and between which heights somebody is
/// under the ground there.
#[derive(Clone, Copy, Debug)]
pub struct Wanted {
    pub x: i32,
    pub z: i32,
    pub stamp: u32,
    pub under: Option<(i32, i32)>,
}

impl World {
    /// `game` is the player's own Minecraft of the server's version; `mods` the server's.
    pub fn open(folder: &Path, game: &Path, mods: &[PathBuf]) -> std::io::Result<World> {
        Ok(World { folder: folder.to_path_buf(), models: Models::open(game, mods)?, chunks: HashMap::new(), been: HashSet::new(), changes: VecDeque::new(), changed: 0 })
    }

    /// The texture sheet, as a PNG.
    pub fn sheet(&self) -> std::io::Result<Vec<u8>> {
        let mut png = std::io::Cursor::new(Vec::new());
        self.models.sheet.write_to(&mut png, image::ImageFormat::Png).map_err(std::io::Error::other)?;
        Ok(png.into_inner())
    }

    pub fn sheet_size(&self) -> (u32, u32) {
        self.models.sheet.dimensions()
    }

    /// The faces of these chunks, or that nothing changed. What changed beside one counts for
    /// its edge the next time it's saved itself.
    pub fn draw(&mut self, dimension: &str, wanted: &[Wanted]) -> Vec<Drawn> {
        let Some(regions) = chunk::region_dir(&self.folder, dimension) else { return Vec::new() };
        if self.chunks.len() > KEPT {
            self.chunks.clear();
        }
        let mut stamps: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        let mut stamp_of = |x: i32, z: i32| stamps.entry((x >> 5, z >> 5)).or_insert_with(|| chunk::stamps(&regions, x >> 5, z >> 5).unwrap_or_default()).get((x & 31) as usize + (z & 31) as usize * 32).copied().unwrap_or(0);
        let everything = dimension != "minecraft:overworld";
        let mut drawn = Vec::new();
        for want in wanted {
            let stamp = stamp_of(want.x, want.z);
            if stamp == want.stamp {
                drawn.push(Drawn { x: want.x, z: want.z, stamp, mesh: None });
                continue;
            }
            let mut around: [[Option<Arc<Chunk>>; 3]; 3] = Default::default();
            let mut torn = false;
            for (dz, row) in around.iter_mut().enumerate() {
                for (dx, place) in row.iter_mut().enumerate() {
                    let (x, z) = (want.x + dx as i32 - 1, want.z + dz as i32 - 1);
                    let now = stamp_of(x, z);
                    let key = (dimension.to_string(), x, z);
                    *place = match self.chunks.get(&key) {
                        Some((kept, chunk)) if *kept == now => chunk.clone(),
                        _ => {
                            let read = (now != 0).then(|| chunk::read(&regions, x, z, &mut self.models)).flatten().map(Arc::new);
                            let had = self.chunks.get(&key).and_then(|(_, chunk)| chunk.clone());
                            match (had, read) {
                                // The server was writing it just then: as it was, until it's asked for again.
                                (Some(had), None) => {
                                    torn |= (dx, dz) == (1, 1);
                                    Some(had)
                                }
                                (had, read) => {
                                    if let (Some(had), Some(read)) = (&had, &read) {
                                        self.compare(dimension, (x, z), had, read);
                                    }
                                    self.chunks.insert(key, (now, read.clone()));
                                    read
                                }
                            }
                        }
                    };
                }
            }
            if torn && want.stamp != 0 {
                drawn.push(Drawn { x: want.x, z: want.z, stamp: want.stamp, mesh: None });
                continue;
            }
            // Begun but never finished: as good as not made, so asked for again later.
            if around[1][1].is_none() && want.stamp == 0 {
                drawn.push(Drawn { x: want.x, z: want.z, stamp: 0, mesh: None });
                continue;
            }
            let under = if everything { Under::Everything } else { want.under.map_or(Under::Nothing, |(from, to)| Under::Between(from, to)) };
            let mesh = mesh::mesh(std::array::from_fn(|z| std::array::from_fn(|x| around[z][x].as_deref())), &self.models, under);
            drawn.push(Drawn { x: want.x, z: want.z, stamp, mesh: Some((mesh.solid, mesh.clear)) });
        }
        drawn
    }

    /// Notes which blocks changed from one save of a chunk to the next.
    fn compare(&mut self, dimension: &str, (cx, cz): (i32, i32), had: &Chunk, now: &Chunk) {
        // More than this at once is the world's doing or a command's, not somebody's hands.
        const HANDS: usize = 48;
        if had.lowest != now.lowest {
            return;
        }
        let mut found = Vec::new();
        for (index, sections) in had.sections.iter().zip(&now.sections).enumerate() {
            let (Some(before), Some(after)) = sections.into() else { continue };
            if before.blocks == after.blocks {
                continue;
            }
            for place in 0..4096 {
                let (was, is) = (before.block(place), after.block(place));
                if was == is {
                    continue;
                }
                let (was, is) = (self.models.look(was), self.models.look(is));
                // A door opening or wheat growing is still the same block.
                if was.kind == is.kind || (was.nothing && is.nothing) {
                    continue;
                }
                let at = [cx * 16 + (place & 15) as i32, (now.lowest + index as i32) * 16 + (place >> 8) as i32, cz * 16 + (place >> 4 & 15) as i32];
                found.push((at, !is.nothing));
                if found.len() > HANDS {
                    return;
                }
            }
        }
        for (at, placed) in found {
            self.changed += 1;
            self.changes.push_back(Change { number: self.changed, dimension: dimension.to_string(), at, placed });
        }
        while self.changes.len() > 16 {
            self.changes.pop_front();
        }
    }

    /// The blocks that changed lately, oldest first.
    pub fn changes(&self) -> Vec<Change> {
        self.changes.iter().cloned().collect()
    }

    /// How high the ground is somewhere, if that's been saved.
    pub fn ground(&mut self, dimension: &str, x: i32, z: i32) -> Option<i32> {
        let known = self.chunks.get(&(dimension.to_string(), x >> 4, z >> 4)).and_then(|(_, chunk)| chunk.clone());
        let chunk = match known {
            Some(chunk) => chunk,
            None => {
                let regions = chunk::region_dir(&self.folder, dimension)?;
                Arc::new(chunk::read(&regions, x >> 4, z >> 4, &mut self.models)?)
            }
        };
        let top = chunk.top[(x & 15) as usize + (z & 15) as usize * 16];
        (top != i16::MIN).then_some(top.into())
    }

    /// The places in this world somebody has been to.
    pub fn dimensions(&mut self) -> Vec<String> {
        let mut found: Vec<String> = ["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end"].into_iter().map(str::to_string).collect();
        // Mods' own.
        for space in std::fs::read_dir(self.folder.join("dimensions")).into_iter().flatten().flatten() {
            for place in std::fs::read_dir(space.path()).into_iter().flatten().flatten() {
                let name = format!("{}:{}", space.file_name().to_string_lossy(), place.file_name().to_string_lossy());
                if !found.contains(&name) && place.path().join("region").is_dir() {
                    found.push(name);
                }
            }
        }
        found.retain(|name| name == "minecraft:overworld" || self.been_to(name));
        found
    }

    fn been_to(&mut self, dimension: &str) -> bool {
        if !self.been.contains(dimension) && self.finished(dimension, 0, 0).take(BEEN).count() == BEEN {
            self.been.insert(dimension.to_string());
        }
        self.been.contains(dimension)
    }

    /// The chunks of a place that players could see, the nearest to somewhere first.
    fn finished(&mut self, dimension: &str, x: i32, z: i32) -> impl Iterator<Item = (i32, i32, Chunk)> {
        let regions = chunk::region_dir(&self.folder, dimension);
        let mut saved: Vec<(i32, i32)> = regions.iter().flat_map(|regions| chunk::saved(regions)).collect();
        saved.sort_by_key(|(cx, cz)| (i64::from(cx - (x >> 4))).pow(2) + (i64::from(cz - (z >> 4))).pow(2));
        saved.into_iter().filter_map(move |(cx, cz)| Some((cx, cz, chunk::read(regions.as_ref()?, cx, cz, &mut self.models)?)))
    }

    /// Where to begin looking at a place: on the ground, or in the Nether in a cave with a clear
    /// view of it, and somewhere that's saved.
    pub fn begin(&mut self, dimension: &str) -> [i32; 3] {
        let ([x, y, z], _) = self.start();
        if dimension == "minecraft:the_nether" {
            return self.clearing(dimension, x / 8, z / 8).unwrap_or([x / 8, 60, z / 8]);
        }
        let (x, z) = if dimension == "minecraft:the_end" { (0, 0) } else { (x, z) };
        if let Some(ground) = self.ground(dimension, x, z) {
            return [x, ground, z];
        }
        let near = self.finished(dimension, x, z).find_map(|(cx, cz, chunk)| (0..256).find(|column| chunk.top[*column] != i16::MIN).map(|column| [cx * 16 + (column & 15) as i32, chunk.top[column].into(), cz * 16 + (column >> 4) as i32]));
        near.unwrap_or([x, y, z])
    }

    /// The nearest spot in a cave that nothing stands in front of, or the clearest there is.
    fn clearing(&mut self, dimension: &str, x: i32, z: i32) -> Option<[i32; 3]> {
        let near: Vec<(i32, i32, Chunk)> = self.finished(dimension, x, z).take(256).collect();
        let by_place: HashMap<(i32, i32), &Chunk> = near.iter().map(|(cx, cz, chunk)| ((*cx, *cz), chunk)).collect();
        let open = |[x, y, z]: [i32; 3]| by_place.get(&(x >> 4, z >> 4)).is_some_and(|chunk| self.models.look(chunk.block((x & 15) as usize, y, (z & 15) as usize)).nothing);
        const STEPS: i32 = 40;
        let mut best: Option<(i32, [i32; 3])> = None;
        for (cx, cz, _) in &near {
            for (dx, dz) in [(4, 4), (12, 12), (4, 12), (12, 4)] {
                for y in 20..100 {
                    let spot = [cx * 16 + dx, y, cz * 16 + dz];
                    let above = [spot[0], y + 1, spot[2]];
                    if open(spot) || !open(above) {
                        continue;
                    }
                    let clear = (1..=STEPS).take_while(|step| open(std::array::from_fn(|axis| (f64::from(above[axis]) + BACK[axis] * f64::from(*step) / f64::from(STEPS)).floor() as i32))).count() as i32;
                    if clear == STEPS {
                        return Some(spot);
                    }
                    if best.is_none_or(|(most, _)| clear > most) {
                        best = Some((clear, spot));
                    }
                }
            }
        }
        best.map(|(_, spot)| spot)
    }

    /// Where the world begins for new players, and what time it is there.
    pub fn start(&self) -> ([i32; 3], i64) {
        beginning(&self.folder)
    }

    /// Looks at another folder from here on: the same world at another time, whose blocks look
    /// the same.
    pub fn turn_to(&mut self, folder: &Path) {
        self.folder = folder.to_path_buf();
        self.chunks.clear();
        self.been.clear();
    }

    /// Where to stand for a picture of a spot: out from it and above, on the side with the
    /// clearest view of it. None where there's no land.
    pub fn outlook(&mut self, dimension: &str, at: [i32; 3]) -> Option<Outlook> {
        const OUT: f64 = 34.0;
        let whole = |from: [f64; 3], around: f64, down: f64| Outlook { dimension: dimension.to_string(), from, around, down };
        if dimension == "minecraft:the_nether" {
            // Under a roof, so from inside the nearest cave there's something to see in.
            let spot = self.clearing(dimension, at[0], at[2])?;
            return Some(whole(std::array::from_fn(|axis| f64::from(spot[axis]) + BACK[axis] * 0.9), 0.6, 0.62));
        }
        let mut heights: HashMap<(i32, i32), Option<Vec<i16>>> = HashMap::new();
        let regions = chunk::region_dir(&self.folder, dimension)?;
        let models = &mut self.models;
        let mut ground = |x: f64, z: f64| {
            let (x, z) = (x.floor() as i32, z.floor() as i32);
            let tops = heights.entry((x >> 4, z >> 4)).or_insert_with(|| chunk::read(&regions, x >> 4, z >> 4, models).map(|chunk| chunk.top.to_vec()));
            tops.as_ref().map(|tops| tops[(x & 15) as usize + (z & 15) as usize * 16]).filter(|top| *top != i16::MIN).map(f64::from)
        };
        let (x, z) = (f64::from(at[0]) + 0.5, f64::from(at[2]) + 0.5);
        let floor = ground(x, z)?;
        let mut best: Option<(f64, Outlook)> = None;
        for turn in 0..12 {
            let around = 0.6 + f64::from(turn) * std::f64::consts::TAU / 12.0;
            let (east, south) = (around.sin(), -around.cos());
            let below = ground(x + east * OUT, z + south * OUT);
            let rise = (below.unwrap_or(floor) + 9.0 - floor).clamp(15.0, 44.0);
            let mut faults = (rise - 15.0) * 0.25;
            for step in 1..=16 {
                let part = f64::from(step) / 16.0;
                match ground(x + east * OUT * part, z + south * OUT * part) {
                    Some(top) if top + 1.0 > floor + 1.0 + rise * part => faults += 4.0,
                    None => faults += 1.0,
                    _ => {}
                }
            }
            // Land behind it as well, rather than the edge of what's been made.
            faults += (1..=6).filter(|far| ground(x - east * 16.0 * f64::from(*far), z - south * 16.0 * f64::from(*far)).is_none()).count() as f64 * 2.0;
            if best.as_ref().is_none_or(|(least, _)| faults < *least) {
                best = Some((faults, whole([x + east * OUT, floor + 1.0 + rise, z + south * OUT], around, (rise / OUT).atan() * 0.8)));
            }
        }
        best.map(|(_, outlook)| outlook)
    }
}

/// Where the camera is for a picture, and how it's turned: around (0 looks south) and down, in
/// radians, as src/spectate/view.ts has it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Outlook {
    pub dimension: String,
    pub from: [f64; 3],
    pub around: f64,
    pub down: f64,
}

/// Where a world begins for new players, and what time it is there.
pub fn beginning(folder: &Path) -> ([i32; 3], i64) {
    let level = crate::nbt::read_file(&folder.join("level.dat")).ok();
    let data = level.as_ref().and_then(|level| level.get("Data"));
    let number = |path: &[&str]| data.and_then(|data| data.at(path)).and_then(crate::nbt::Tag::as_i64);
    let spawn = match data.and_then(|data| data.at(&["spawn", "pos"])) {
        Some(crate::nbt::Tag::IntArray(at)) if at.len() == 3 => [at[0], at[1], at[2]],
        _ => ["SpawnX", "SpawnY", "SpawnZ"].map(|key| number(&[key]).unwrap_or(0) as i32),
    };
    // Since 26.1 the time is in a file of its own.
    let clock = || crate::nbt::read_file(&folder.join("data/minecraft/world_clocks.dat")).ok()?.at(&["data", "minecraft:overworld", "total_ticks"])?.as_i64();
    (spawn, number(&["DayTime"]).or_else(clock).unwrap_or(6000).rem_euclid(24000))
}

/// Squeezes what `pack` made, for the way to a phone (zlib). The corners go byte by byte, all
/// first bytes, then all second ones, and so on: a quarter of the size, as neighbours are alike.
pub fn squeeze(packed: &[u8]) -> std::io::Result<Vec<u8>> {
    use std::io::Write as _;
    let count = packed.first_chunk::<4>().map_or(0, |count| u32::from_le_bytes(*count) as usize);
    let (head, corners) = packed.split_at((4 + count * 20).min(packed.len()));
    let mut sorted = Vec::with_capacity(packed.len());
    sorted.extend_from_slice(head);
    for byte in 0..CORNER {
        sorted.extend(corners.iter().skip(byte).step_by(CORNER));
    }
    let mut squeezed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(5));
    squeezed.write_all(&sorted)?;
    squeezed.finish()
}

/// Packs drawn chunks to send: how many, then for each where it is, its stamp and the lengths of
/// its two kinds of faces (4294967295: it hasn't changed), then the faces themselves, each chunk
/// after the other.
pub fn pack(drawn: &[Drawn]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend((drawn.len() as u32).to_le_bytes());
    for chunk in drawn {
        out.extend(chunk.x.to_le_bytes());
        out.extend(chunk.z.to_le_bytes());
        out.extend(chunk.stamp.to_le_bytes());
        let (solid, clear) = chunk.mesh.as_ref().map_or((u32::MAX, 0), |(solid, clear)| (solid.len() as u32, clear.len() as u32));
        out.extend(solid.to_le_bytes());
        out.extend(clear.to_le_bytes());
    }
    for (solid, clear) in drawn.iter().filter_map(|chunk| chunk.mesh.as_ref()) {
        out.extend_from_slice(solid);
        out.extend_from_slice(clear);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_to_a_phone_can_be_put_back() {
        let faces: Vec<u8> = (0..CORNER as u32 * 8).map(|value| (value % 251) as u8).collect();
        let packed = pack(&[Drawn { x: -3, z: 7, stamp: 9, mesh: Some((faces.clone(), faces[..CORNER * 4].to_vec())) }, Drawn { x: 1, z: 1, stamp: 4, mesh: None }]);
        let mut sorted = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(&squeeze(&packed).unwrap()[..]), &mut sorted).unwrap();
        // As src/spectate/phone.ts puts it back.
        let head = 4 + 2 * 20;
        let corners = (sorted.len() - head) / CORNER;
        let mut back = sorted[..head].to_vec();
        for corner in 0..corners {
            back.extend((0..CORNER).map(|byte| sorted[head + byte * corners + corner]));
        }
        assert_eq!(back, packed);
    }

    /// A world with one chunk of the Nether that its server made by itself, then with somebody
    /// having been there.
    #[test]
    fn only_offers_places_somebody_has_been_to() {
        let folder = std::env::temp_dir().join(format!("wisp-places-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let regions = folder.join("dimensions/minecraft/the_nether/region");
        std::fs::create_dir_all(&regions).unwrap();
        // Lava up to 47, then open up to the roof. (It needs none of the game's pictures.)
        let sections: Vec<String> = (0..8).map(|y| format!("{y}:{}", if y < 3 || y == 7 { "minecraft:lava" } else { "minecraft:air" })).collect();
        let write = |many: usize| {
            let mut file = vec![0u8; 8192];
            for index in 0..many {
                let at = file.len() / 4096;
                file[index * 4..index * 4 + 4].copy_from_slice(&((at as u32) << 8 | 1).to_be_bytes());
                file[4096 + index * 4..4100 + index * 4].copy_from_slice(&7u32.to_be_bytes());
                let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
                std::io::Write::write_all(&mut packed, &test_chunk(&sections)).unwrap();
                let packed = packed.finish().unwrap();
                let mut sector = Vec::new();
                sector.extend((packed.len() as u32 + 1).to_be_bytes());
                sector.push(2);
                sector.extend(packed);
                sector.resize(4096, 0);
                file.extend(sector);
            }
            std::fs::write(regions.join("r.0.0.mca"), file).unwrap();
        };
        let game = folder.join("game.jar");
        zip::ZipWriter::new(std::fs::File::create(&game).unwrap()).finish().unwrap();
        let mut world = World::open(&folder, &game, &[]).unwrap();
        write(1);
        assert_eq!(world.dimensions(), ["minecraft:overworld"]);
        write(32);
        assert_eq!(world.dimensions(), ["minecraft:overworld", "minecraft:the_nether"]);
        let [x, y, z] = world.begin("minecraft:the_nether");
        assert!((0..512).contains(&x) && (0..16).contains(&z), "{x} {z}");
        assert_eq!(y, 47);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A finished chunk of whole sections, "number:block" each, as its server writes it.
    fn test_chunk(sections: &[String]) -> Vec<u8> {
        fn text(out: &mut Vec<u8>, value: &str) {
            out.extend((value.len() as u16).to_be_bytes());
            out.extend(value.as_bytes());
        }
        fn named(out: &mut Vec<u8>, kind: u8, name: &str) {
            out.push(kind);
            text(out, name);
        }
        let mut out = Vec::new();
        named(&mut out, 10, "");
        named(&mut out, 8, "Status");
        text(&mut out, "minecraft:full");
        named(&mut out, 9, "sections");
        out.push(10);
        out.extend((sections.len() as u32).to_be_bytes());
        for section in sections {
            let (y, block) = section.split_once(':').unwrap();
            named(&mut out, 1, "Y");
            out.push(y.parse().unwrap());
            named(&mut out, 10, "block_states");
            named(&mut out, 9, "palette");
            out.push(10);
            out.extend(1u32.to_be_bytes());
            named(&mut out, 8, "Name");
            text(&mut out, block);
            out.extend([0, 0, 0]);
        }
        out.push(0);
        out
    }
}

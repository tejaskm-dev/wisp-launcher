//! Reads the chunks a server has saved: Minecraft's region files, from 1.16 on.
//!
//! Read while the server writes them, so anything torn or unfinished is simply not there this
//! time, and is asked for again.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::nbt::{self, Tag};

use super::models::Models;

/// The most one saved chunk may take. Real ones are kilobytes.
const MAX_CHUNK: u32 = 16 * 1024 * 1024;

/// One 16 by 16 by 16 piece of a chunk.
pub struct Section {
    /// Which block each place holds, by its number in `Models`. One number: the same all through.
    pub blocks: Vec<u32>,
    pub sky: Option<Vec<i8>>,
    pub light: Option<Vec<i8>>,
    /// Biomes, by their number in `Models`, in 4 by 4 by 4 cells.
    pub biomes: Vec<u16>,
}

pub struct Chunk {
    /// The lowest section's number.
    pub lowest: i32,
    pub sections: Vec<Option<Section>>,
    /// Each column's highest block that isn't air, and that isn't air or a liquid.
    pub top: [i16; 256],
    pub ground: [i16; 256],
}

/// The folder a world keeps a dimension's regions in, wherever this version (or Paper, which
/// gives each dimension a world folder of its own) puts it.
pub fn region_dir(world: &Path, dimension: &str) -> Option<PathBuf> {
    let (space, name) = dimension.split_once(':').unwrap_or(("minecraft", dimension));
    if [space, name].iter().any(|part| part.is_empty() || part.contains("..") || part.starts_with('/')) {
        return None;
    }
    let old = match dimension {
        "minecraft:overworld" => Some(("", "")),
        "minecraft:the_nether" => Some(("DIM-1", "_nether")),
        "minecraft:the_end" => Some(("DIM1", "_the_end")),
        _ => None,
    };
    let mut places = vec![world.join("dimensions").join(space).join(name).join("region")];
    if let Some((folder, suffix)) = old {
        places.push(world.join(folder).join("region"));
        if !suffix.is_empty()
            && let (Some(parent), Some(own)) = (world.parent(), world.file_name().and_then(|own| own.to_str()))
        {
            let beside = parent.join(format!("{own}{suffix}"));
            places.push(beside.join("dimensions").join(space).join(name).join("region"));
            places.push(beside.join(folder).join("region"));
        }
    }
    places.into_iter().find(|place| place.is_dir())
}

/// Which save of each chunk one region has, by its place (none: never). It's from when that was and
/// where in the file it went, so two in the same second differ.
pub fn stamps(regions: &Path, rx: i32, rz: i32) -> Option<Vec<u32>> {
    let mut header = vec![0u8; 8192];
    std::fs::File::open(regions.join(format!("r.{rx}.{rz}.mca"))).ok()?.read_exact(&mut header).ok()?;
    let number = |at: usize| u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
    Some((0..1024).map(|index| if number(index * 4) == 0 { 0 } else { number(4096 + index * 4).wrapping_mul(31).wrapping_add(number(index * 4)).max(1) }).collect())
}

/// Where every chunk is that has been saved at all, finished or not.
pub fn saved(regions: &Path) -> Vec<(i32, i32)> {
    let named = |name: &str| {
        let mut parts = name.strip_prefix("r.")?.strip_suffix(".mca")?.split('.').map(str::parse::<i32>);
        Some((parts.next()?.ok()?, parts.next()?.ok()?))
    };
    let mut found = Vec::new();
    for (rx, rz) in std::fs::read_dir(regions).into_iter().flatten().flatten().filter_map(|file| named(file.file_name().to_str()?)) {
        let stamps = stamps(regions, rx, rz).unwrap_or_default();
        found.extend(stamps.iter().enumerate().filter(|(_, stamp)| **stamp != 0).map(|(index, _)| (rx * 32 + (index & 31) as i32, rz * 32 + (index >> 5) as i32)));
    }
    found
}

/// A chunk as the server last saved it, if it's one players could see.
pub fn read(regions: &Path, x: i32, z: i32, models: &mut Models) -> Option<Chunk> {
    decode(&nbt::parse(&bytes(regions, x, z)?).ok()?, models)
}

fn bytes(regions: &Path, x: i32, z: i32) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(regions.join(format!("r.{}.{}.mca", x >> 5, z >> 5))).ok()?;
    let mut four = [0u8; 4];
    file.seek(SeekFrom::Start(u64::from((x & 31) as u32 + (z & 31) as u32 * 32) * 4)).ok()?;
    file.read_exact(&mut four).ok()?;
    let place = u32::from_be_bytes(four);
    if place == 0 {
        return None;
    }
    file.seek(SeekFrom::Start(u64::from(place >> 8) * 4096)).ok()?;
    let mut head = [0u8; 5];
    file.read_exact(&mut head).ok()?;
    let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
    if length < 2 || length > MAX_CHUNK {
        return None;
    }
    let packed = if head[4] & 0x80 != 0 {
        // Too big for the region: in a file of its own.
        std::fs::read(regions.join(format!("c.{x}.{z}.mcc"))).ok()?
    } else {
        let mut packed = vec![0u8; length as usize - 1];
        file.read_exact(&mut packed).ok()?;
        packed
    };
    // 1 gzip, 2 zlib, 3 as it is: told apart by how they begin. 4 (LZ4) isn't read.
    (head[4] & 0x7f != 4).then_some(packed)
}

fn decode(root: &Tag, models: &mut Models) -> Option<Chunk> {
    // Before 1.18 everything was one level down, and named with a capital.
    let old = root.get("Level");
    let level = old.unwrap_or(root);
    // Named in small letters since 26.4.
    let status = level.get("Status").or_else(|| level.get("status")).and_then(Tag::as_str)?;
    if !status.ends_with("full") && !status.ends_with("spawn") && !status.ends_with("heightmaps") {
        return None;
    }
    let Some(Tag::List(list)) = level.get("sections").or_else(|| level.get("Sections")) else { return None };
    let numbered: Vec<(i32, &Tag)> = list.iter().filter_map(|section| Some((section.get("Y")?.as_i64()? as i32, section))).collect();
    let lowest = numbered.iter().map(|(y, _)| *y).min()?.max(-128);
    let highest = numbered.iter().map(|(y, _)| *y).max()?.min(127);
    let mut sections: Vec<Option<Section>> = (lowest..=highest).map(|_| None).collect();
    for (y, tag) in numbered {
        if let Some(place) = sections.get_mut((y - lowest) as usize) {
            *place = section(tag, models);
        }
    }
    let (mut top, mut ground) = ([i16::MIN; 256], [i16::MIN; 256]);
    for (index, section) in sections.iter().enumerate().rev() {
        let Some(section) = section else { continue };
        if section.blocks.len() == 1 && models.look(section.blocks[0]).nothing {
            continue;
        }
        let base = (lowest + index as i32) * 16;
        for column in 0..256 {
            if ground[column] != i16::MIN {
                continue;
            }
            for y in (0..16).rev() {
                let look = models.look(section.block(column + y * 256));
                if look.nothing {
                    continue;
                }
                let height = (base + y as i32) as i16;
                top[column] = top[column].max(height);
                // Kelp, slabs and leaves don't keep daylight or a look out.
                if look.solid {
                    ground[column] = height;
                    break;
                }
            }
        }
    }
    Some(Chunk { lowest, sections, top, ground })
}

fn section(tag: &Tag, models: &mut Models) -> Option<Section> {
    let (palette, data) = match tag.get("block_states") {
        Some(states) => (states.get("palette")?, states.get("data")),
        None => (tag.get("Palette")?, tag.get("BlockStates")),
    };
    let Tag::List(palette) = palette else { return None };
    let ids: Vec<u32> = palette.iter().map(|entry| models.number(entry)).collect();
    let blocks = spread(&ids, data, 4096, 4);
    let biomes = match tag.get("biomes") {
        Some(biomes) => {
            let Some(Tag::List(palette)) = biomes.get("palette") else { return None };
            let ids: Vec<u16> = palette.iter().map(|name| models.biome(name.as_str().unwrap_or("minecraft:plains"))).collect();
            spread(&ids, biomes.get("data"), 64, 1)
        }
        None => vec![models.biome("minecraft:plains")],
    };
    let light = |name: &str| match tag.get(name) {
        Some(Tag::ByteArray(bytes)) if bytes.len() == 2048 => Some(bytes.clone()),
        _ => None,
    };
    Some(Section { blocks, sky: light("SkyLight"), light: light("BlockLight"), biomes })
}

/// Lays a palette out over its places: numbers of just enough bits, as many whole ones to a long
/// as fit (since 1.16).
fn spread<T: Copy>(ids: &[T], data: Option<&Tag>, places: usize, least_bits: u32) -> Vec<T> {
    let Some(&first) = ids.first() else { return Vec::new() };
    let Some(Tag::LongArray(data)) = data else { return vec![first] };
    if ids.len() == 1 {
        return vec![first];
    }
    let bits = (usize::BITS - (ids.len() - 1).leading_zeros()).max(least_bits);
    let (each, mask) = ((64 / bits) as usize, (1u64 << bits) - 1);
    (0..places)
        .map(|place| {
            let long = data.get(place / each).copied().unwrap_or(0) as u64;
            ids.get(((long >> ((place % each) as u32 * bits)) & mask) as usize).copied().unwrap_or(first)
        })
        .collect()
}

impl Section {
    /// By x + z * 16 + y * 256.
    pub fn block(&self, place: usize) -> u32 {
        self.blocks.get(place).or(self.blocks.first()).copied().unwrap_or(0)
    }

    fn biome(&self, x: usize, y: usize, z: usize) -> u16 {
        self.biomes.get((x >> 2) + (z >> 2) * 4 + (y >> 2) * 16).or(self.biomes.first()).copied().unwrap_or(0)
    }
}

fn nibble(bytes: &[i8], place: usize) -> u8 {
    let both = bytes[place >> 1] as u8;
    if place & 1 == 0 { both & 15 } else { both >> 4 }
}

impl Chunk {
    fn section(&self, y: i32) -> Option<&Section> {
        self.sections.get(usize::try_from((y >> 4) - self.lowest).ok()?)?.as_ref()
    }

    /// `x` and `z` from 0 to 15.
    pub fn block(&self, x: usize, y: i32, z: usize) -> u32 {
        self.section(y).map_or(0, |section| section.block(x + z * 16 + (y & 15) as usize * 256))
    }

    pub fn biome(&self, x: usize, y: i32, z: usize) -> u16 {
        self.section(y).map_or(0, |section| section.biome(x, (y & 15) as usize, z))
    }

    /// The light from the sky and from blocks, 0 to 15 each.
    pub fn light(&self, x: usize, y: i32, z: usize) -> (u8, u8) {
        let place = x + z * 16 + (y & 15) as usize * 256;
        let own = self.section(y);
        let block = own.and_then(|section| section.light.as_deref()).map_or(0, |light| nibble(light, place));
        if let Some(sky) = own.and_then(|section| section.sky.as_deref()) {
            return (nibble(sky, place), block);
        }
        // Not saved: it's as light as the bottom of the first section above that says.
        let above = (((y >> 4) + 1 - self.lowest).max(0) as usize..self.sections.len()).find_map(|index| self.sections[index].as_ref()?.sky.as_deref());
        (above.map_or(15, |sky| nibble(sky, x + z * 16)), block)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_palette_is_laid_out_in_as_few_bits_as_it_needs() {
        // Four bits at least for blocks: sixteen to a long, the first in the lowest bits.
        let blocks = spread(&[7u32, 8, 9], Some(&Tag::LongArray(vec![0x210, 0x1])), 32, 4);
        assert_eq!(blocks[..4], [7, 8, 9, 7]);
        assert_eq!(blocks[16], 8);
        // One bit for two biomes, and no data for one.
        assert_eq!(spread(&[1u16, 2], Some(&Tag::LongArray(vec![0b10])), 64, 1)[..3], [1, 2, 1]);
        assert_eq!(spread(&[5u16], None, 64, 1), [5]);
        // Five bits don't share a number between longs: twelve to each.
        let ids: Vec<u32> = (0..17).collect();
        assert_eq!(spread(&ids, Some(&Tag::LongArray(vec![0, 16])), 4096, 4)[12], 16);
    }

    #[test]
    fn a_dimension_is_found_where_each_version_keeps_it() {
        let root = std::env::temp_dir().join(format!("wisp-spectate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let world = root.join("world");
        assert_eq!(region_dir(&world, "minecraft:overworld"), None);
        std::fs::create_dir_all(world.join("region")).unwrap();
        std::fs::create_dir_all(root.join("world_nether/DIM-1/region")).unwrap();
        assert_eq!(region_dir(&world, "minecraft:overworld"), Some(world.join("region")));
        assert_eq!(region_dir(&world, "minecraft:the_nether"), Some(root.join("world_nether/DIM-1/region")));
        std::fs::create_dir_all(world.join("dimensions/minecraft/overworld/region")).unwrap();
        assert_eq!(region_dir(&world, "minecraft:overworld"), Some(world.join("dimensions/minecraft/overworld/region")));
        assert_eq!(region_dir(&world, "minecraft:../../etc"), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}

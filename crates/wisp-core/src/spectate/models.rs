//! What blocks look like, read from the player's own game file (and the server's mods): block
//! states to models to faces, with every texture on one sheet. Nothing of Minecraft's is part of
//! Wisp: without the game's file there's nothing to show.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use serde_json::Value;

use crate::nbt::Tag;

pub const DOWN: usize = 0;
pub const UP: usize = 1;
pub const NORTH: usize = 2;
pub const SOUTH: usize = 3;
pub const WEST: usize = 4;
/// Which way each side looks.
pub const WAYS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
/// How bright each side is, as the game draws them.
pub const SHADE: [f32; 6] = [0.5, 1.0, 0.8, 0.8, 0.6, 0.6];
const CELL: u32 = 16;
/// Texture sheets no wider and no taller than this (every phone takes 4096).
const WIDTH: u32 = 2048;
const TALLEST: u32 = 4096;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tint {
    #[default]
    None,
    Grass,
    Foliage,
    DryFoliage,
    Water,
    Fixed(u32),
}

/// One face, in a block's own 0 to 16.
#[derive(Clone, Debug)]
pub struct Face {
    pub corners: [[f32; 3]; 4],
    /// On the sheet, in pixels.
    pub uv: [[f32; 2]; 4],
    pub side: usize,
    /// Not drawn when the neighbour on this side covers it.
    pub cull: Option<usize>,
    pub tint: Tint,
    /// As bright on every side (plants, mostly).
    pub even: bool,
    pub clear: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Liquid {
    Water,
    Lava,
}

/// One way a block can look.
#[derive(Clone, Debug, Default)]
pub struct Look {
    /// Blocks that look different by where they stand have several.
    pub ways: Vec<Vec<Face>>,
    /// Which sides hide a neighbour's face entirely.
    pub covers: [bool; 6],
    /// A whole block nothing shines through.
    pub solid: bool,
    /// Its faces against another of the same kind aren't drawn (glass, ice, leaves).
    pub joins: bool,
    pub kind: u32,
    pub smooth: bool,
    /// Nothing there: air, and blocks nobody sees.
    pub nothing: bool,
    pub liquid: Option<(Liquid, u8)>,
}

#[derive(Clone, Copy, Debug)]
pub struct Biome {
    pub grass: [u8; 3],
    pub foliage: [u8; 3],
    pub dry: [u8; 3],
    pub water: [u8; 3],
}

#[derive(Clone, Copy)]
struct Spot {
    x: f32,
    y: f32,
    /// Sheet pixels per texture pixel, for textures drawn as 16 by 16.
    size: f32,
    clear: bool,
}

type Jar = zip::ZipArchive<std::io::BufReader<std::fs::File>>;

pub struct Models {
    jars: Vec<Jar>,
    looks: Vec<Look>,
    numbers: HashMap<String, u32>,
    kinds: HashMap<String, u32>,
    models: HashMap<String, Value>,
    biomes: Vec<Biome>,
    biome_numbers: HashMap<String, u16>,
    maps: [Option<image::RgbImage>; 3],
    spots: HashMap<String, Spot>,
    /// Every texture on one sheet.
    pub sheet: image::RgbaImage,
    /// Where water and lava are on it.
    pub water: [f32; 2],
    pub lava: [f32; 2],
}

impl Models {
    /// Opens the game's own file, and the mods whose blocks may stand in the world. Mods come
    /// after the game: what the game has, it shows.
    pub fn open(game: &Path, mods: &[std::path::PathBuf]) -> std::io::Result<Models> {
        let open = |path: &Path| -> std::io::Result<Jar> { zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(path)?)).map_err(std::io::Error::other) };
        let mut jars = vec![open(game)?];
        jars.extend(mods.iter().filter_map(|path| open(path).ok()));
        let mut models = Models {
            jars,
            looks: Vec::new(),
            numbers: HashMap::new(),
            kinds: HashMap::new(),
            models: HashMap::new(),
            biomes: Vec::new(),
            biome_numbers: HashMap::new(),
            maps: [None, None, None],
            spots: HashMap::new(),
            sheet: image::RgbaImage::new(1, 1),
            water: [0.0; 2],
            lava: [0.0; 2],
        };
        models.lay_out();
        models.maps = ["grass", "foliage", "dry_foliage"].map(|name| {
            let bytes = models.file(&format!("assets/minecraft/textures/colormap/{name}.png"))?;
            image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok().map(|map| map.to_rgb8())
        });
        // Number 0 is what isn't there.
        models.number(&Tag::String("minecraft:air".into()));
        models.biome("minecraft:plains");
        Ok(models)
    }

    fn file(&mut self, name: &str) -> Option<Vec<u8>> {
        self.jars.iter_mut().find_map(|jar| {
            let mut file = jar.by_name(name).ok()?;
            let mut bytes = Vec::new();
            file.by_ref().take(16 * 1024 * 1024).read_to_end(&mut bytes).ok()?;
            Some(bytes)
        })
    }

    fn json(&mut self, name: &str) -> Option<Value> {
        serde_json::from_slice(&self.file(name)?).ok()
    }

    /// Puts every block texture on the sheet, each in a cell of its own, so far away ones can be
    /// drawn small without their neighbours showing.
    fn lay_out(&mut self) {
        let mut found: Vec<(String, u32, image::RgbaImage)> = Vec::new();
        for jar in &mut self.jars {
            let names: Vec<String> = jar.file_names().filter_map(Result::ok).filter(|name| name.ends_with(".png") && name.starts_with("assets/")).map(|name| name.into_owned()).collect();
            for name in names {
                let Some((space, rest)) = name["assets/".len()..].split_once("/textures/") else { continue };
                let entity = rest.starts_with("entity/chest/") || rest.starts_with("entity/shulker/");
                if !(entity || rest.starts_with("block/") || rest.starts_with("blocks/")) {
                    continue;
                }
                let key = format!("{space}:{}", rest.trim_end_matches(".png"));
                let mut bytes = Vec::new();
                if jar.by_name(&name).ok().and_then(|file| file.take(4 * 1024 * 1024).read_to_end(&mut bytes).ok()).is_none() {
                    continue;
                }
                let Ok(picture) = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png) else { continue };
                let picture = picture.to_rgba8();
                let side = if entity { 64 } else { CELL };
                // Moving ones are a strip: the first picture of it.
                let first = image::imageops::crop_imm(&picture, 0, 0, picture.width(), picture.width().min(picture.height())).to_image();
                let fitted = if first.width() == side && first.height() == side { first } else { image::imageops::resize(&first, side, side, image::imageops::FilterType::Nearest) };
                found.push((key, side, fitted));
            }
        }
        // The big ones first, so rows stay full.
        found.sort_by(|one, other| other.1.cmp(&one.1).then_with(|| one.0.cmp(&other.0)));
        found.dedup_by(|one, other| one.0 == other.0);
        let (mut x, mut y, mut row) = (0, 0, 0);
        let mut placed = Vec::new();
        for (key, side, picture) in found {
            if row != side || x + side > WIDTH {
                if row != 0 {
                    y += row;
                }
                (x, row) = (0, side);
            }
            if y + side > TALLEST {
                break;
            }
            placed.push((key, x, y, picture));
            x += side;
        }
        let tall = (y + row).max(1).next_power_of_two();
        self.sheet = image::RgbaImage::new(WIDTH, tall);
        for (key, x, y, mut picture) in placed {
            let clear = picture.pixels().any(|pixel| (26..=229).contains(&pixel[3]));
            bleed(&mut picture);
            image::imageops::replace(&mut self.sheet, &picture, i64::from(x), i64::from(y));
            self.spots.insert(key, Spot { x: x as f32, y: y as f32, size: picture.width() as f32 / 16.0, clear });
        }
        let at = |spots: &HashMap<String, Spot>, name: &str| spots.get(name).map_or([0.0; 2], |spot| [spot.x, spot.y]);
        self.water = at(&self.spots, "minecraft:block/water_still");
        self.lava = at(&self.spots, "minecraft:block/lava_still");
    }

    pub fn look(&self, number: u32) -> &Look {
        &self.looks[number as usize]
    }

    pub fn biome_look(&self, number: u16) -> &Biome {
        &self.biomes[number as usize]
    }

    /// The number of a block as a chunk names it: a name, with its properties if it has any.
    /// Newer versions write a block without any as its bare name.
    pub fn number(&mut self, entry: &Tag) -> u32 {
        let entry = entry.get("").unwrap_or(entry);
        let (name, mut properties) = match entry {
            Tag::String(name) => (name.as_str(), Vec::new()),
            _ => {
                let properties = match entry.get("Properties").or_else(|| entry.get("properties")) {
                    Some(Tag::Compound(all)) => all.iter().filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_string()))).collect(),
                    _ => Vec::new(),
                };
                (entry.get("Name").or_else(|| entry.get("name")).or_else(|| entry.get("id")).and_then(Tag::as_str).unwrap_or("minecraft:air"), properties)
            }
        };
        properties.sort();
        let mut key = name.to_string();
        for (property, value) in &properties {
            key.push_str(&format!(",{property}={value}"));
        }
        if let Some(number) = self.numbers.get(&key) {
            return *number;
        }
        let name = name.to_string();
        let mut look = self.make(&name, &properties);
        let next = self.kinds.len() as u32;
        look.kind = *self.kinds.entry(name).or_insert(next);
        let number = self.looks.len() as u32;
        self.looks.push(look);
        self.numbers.insert(key, number);
        number
    }

    fn make(&mut self, name: &str, properties: &[(String, String)]) -> Look {
        let (space, plain) = name.split_once(':').unwrap_or(("minecraft", name));
        let mut properties = properties.to_vec();
        if properties.is_empty() {
            properties = self.usual(space, plain);
        }
        let properties = &properties[..];
        let value = |key: &str| properties.iter().find(|(property, _)| property == key).map(|(_, value)| value.as_str());
        if matches!(plain, "air" | "cave_air" | "void_air" | "barrier" | "light" | "structure_void" | "moving_piston") {
            return Look { nothing: true, ..Look::default() };
        }
        let level = || value("level").and_then(|level| level.parse().ok()).unwrap_or(0);
        let liquid = match plain {
            "water" => Some((Liquid::Water, level())),
            "lava" => Some((Liquid::Lava, level())),
            "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass" => Some((Liquid::Water, 0)),
            _ if value("waterlogged") == Some("true") => Some((Liquid::Water, 0)),
            _ => None,
        };
        if matches!(plain, "water" | "lava" | "bubble_column") {
            return Look { liquid, ..Look::default() };
        }
        let (mut ways, smooth) = self.ways(space, plain, properties);
        if ways.iter().all(Vec::is_empty) {
            ways = self.by_hand(space, plain, &value).into_iter().collect();
        }
        let tint = tint_of(plain, &value);
        for face in ways.iter_mut().flatten() {
            if face.tint != Tint::None {
                face.tint = tint;
            }
        }
        let mut covers = [false; 6];
        for (side, covered) in covers.iter_mut().enumerate() {
            *covered = !ways.is_empty() && ways.iter().all(|faces| faces.iter().any(|face| !face.clear && face.side == side && face.cull == Some(side) && whole(face) && self.opaque_at(face)));
        }
        let boxy = |faces: &Vec<Face>| (0..6).all(|side| faces.iter().any(|face| face.side == side && face.cull == Some(side) && whole(face)));
        let solid = covers.iter().all(|covered| *covered);
        Look { joins: !solid && !ways.is_empty() && ways.iter().all(boxy), nothing: ways.is_empty() && liquid.is_none(), ways, covers, solid, kind: 0, smooth, liquid }
    }

    /// What a block's properties are when none are written down, which is how newer versions
    /// save a block that's as it usually is: of those its file tells apart, plus being in water.
    fn usual(&mut self, space: &str, name: &str) -> Vec<(String, String)> {
        fn conditions(when: &Value, offer: &mut dyn FnMut(&str, &str)) {
            for (key, value) in when.as_object().into_iter().flatten() {
                match value {
                    Value::Array(several) => several.iter().for_each(|one| conditions(one, offer)),
                    Value::String(value) => offer(key, value),
                    other => offer(key, &other.to_string()),
                }
            }
        }
        let mut offered: Vec<(String, Vec<String>)> = Vec::new();
        let mut offer = |key: &str, values: &str| {
            let place = offered.iter().position(|(known, _)| known == key).unwrap_or_else(|| {
                offered.push((key.to_string(), Vec::new()));
                offered.len() - 1
            });
            offered[place].1.extend(values.trim_start_matches('!').split('|').map(str::to_string));
        };
        if let Some(states) = self.json(&format!("assets/{space}/blockstates/{name}.json")) {
            for key in states["variants"].as_object().into_iter().flat_map(|variants| variants.keys()) {
                key.split(',').filter_map(|part| part.split_once('=')).for_each(|(key, value)| offer(key, value));
            }
            for part in states["multipart"].as_array().into_iter().flatten() {
                conditions(&part["when"], &mut offer);
            }
        }
        let mut usual: Vec<(String, String)> = offered.iter().map(|(key, values)| (key.clone(), usually(name, key, values))).collect();
        if (name.contains("coral") && !name.ends_with("_block")) || matches!(name, "sea_pickle" | "conduit") {
            usual.retain(|(key, _)| key != "waterlogged");
            usual.push(("waterlogged".into(), "true".into()));
        }
        usual.sort();
        usual
    }

    fn opaque_at(&self, face: &Face) -> bool {
        // The texture whose cell the face's middle is in.
        let middle = [0, 1].map(|axis| face.uv.iter().map(|uv| uv[axis]).sum::<f32>() / 4.0);
        let (x, y) = ((middle[0] / CELL as f32).floor() * CELL as f32, (middle[1] / CELL as f32).floor() * CELL as f32);
        (0..CELL).all(|dy| (0..CELL).all(|dx| self.sheet.get_pixel_checked(x as u32 + dx, y as u32 + dy).is_some_and(|pixel| pixel[3] == 255)))
    }

    /// Every way the block state's file says it looks.
    fn ways(&mut self, space: &str, name: &str, properties: &[(String, String)]) -> (Vec<Vec<Face>>, bool) {
        let Some(states) = self.json(&format!("assets/{space}/blockstates/{name}.json")) else { return (Vec::new(), true) };
        let has = |key: &str, wanted: &str| properties.iter().any(|(property, value)| property == key && wanted.split('|').any(|one| one == value));
        let mut smooth = true;
        if let Some(variants) = states["variants"].as_object() {
            let fits = |key: &str| key.is_empty() || key == "normal" || key.split(',').all(|part| part.split_once('=').is_some_and(|(key, value)| has(key, value)));
            let Some((_, chosen)) = variants.iter().find(|(key, _)| fits(key)) else { return (Vec::new(), true) };
            let options: Vec<&Value> = chosen.as_array().map_or_else(|| vec![chosen], |list| list.iter().take(16).collect());
            let ways = options
                .into_iter()
                .map(|option| {
                    let (faces, even) = self.placed(option);
                    smooth &= even;
                    faces
                })
                .collect();
            return (ways, smooth);
        }
        let mut faces = Vec::new();
        for part in states["multipart"].as_array().into_iter().flatten() {
            if part.get("when").is_none_or(|when| holds(when, &has)) {
                let apply = &part["apply"];
                let (more, even) = self.placed(apply.get(0).unwrap_or(apply));
                smooth &= even;
                faces.extend(more);
            }
        }
        (vec![faces], smooth)
    }

    /// A model turned the way a block state asks.
    fn placed(&mut self, option: &Value) -> (Vec<Face>, bool) {
        let Some(model) = option["model"].as_str() else { return (Vec::new(), true) };
        let quarter = |key: &str| (option[key].as_i64().unwrap_or(0) / 90).rem_euclid(4);
        let (x, y, z, lock) = (quarter("x"), quarter("y"), quarter("z"), option["uvlock"].as_bool().unwrap_or(false));
        let (mut faces, smooth) = self.faces(model);
        for face in &mut faces {
            turn(face, x, y, z);
            if lock && (x, y, z) != (0, 0, 0) {
                self.lock(face);
            }
        }
        (faces, smooth)
    }

    /// Lays a turned face's texture by where it stands rather than as it was turned.
    fn lock(&self, face: &mut Face) {
        let least = [0, 1].map(|axis| face.uv.iter().map(|uv| uv[axis]).fold(f32::MAX, f32::min));
        let cell = [0, 1].map(|axis| (least[axis] / CELL as f32 + 0.001).floor() * CELL as f32);
        let side = face.side;
        for (corner, uv) in face.corners.iter().zip(&mut face.uv) {
            let flat = flat(side, *corner);
            *uv = [cell[0] + flat[0].clamp(0.0, 16.0), cell[1] + flat[1].clamp(0.0, 16.0)];
        }
    }

    /// A model with everything it takes from its parents.
    fn model(&mut self, name: &str) -> Option<Value> {
        let (space, path) = name.split_once(':').unwrap_or(("minecraft", name));
        let key = format!("{space}:{path}");
        if let Some(known) = self.models.get(&key) {
            return Some(known.clone());
        }
        let mut model = self.json(&format!("assets/{space}/models/{path}.json"))?;
        // Kept before its parent is read: one that's its own parent ends here.
        self.models.insert(key.clone(), Value::Null);
        if let Some(parent) = model["parent"].as_str().map(str::to_string).and_then(|parent| self.model(&parent)) {
            let mut textures = parent["textures"].as_object().cloned().unwrap_or_default();
            textures.extend(model["textures"].as_object().cloned().unwrap_or_default());
            model["textures"] = Value::Object(textures);
            for key in ["elements", "ambientocclusion"] {
                if model.get(key).is_none_or(Value::is_null) {
                    model[key] = parent[key].clone();
                }
            }
        }
        self.models.insert(key, model.clone());
        Some(model)
    }

    fn faces(&mut self, name: &str) -> (Vec<Face>, bool) {
        let Some(model) = self.model(name) else { return (Vec::new(), true) };
        let mut faces = Vec::new();
        for element in model["elements"].as_array().into_iter().flatten().take(512) {
            let (Some(from), Some(to)) = (three(&element["from"]), three(&element["to"])) else { continue };
            let even = element["shade"].as_bool() == Some(false) || element["shade_direction_override"].as_str() == Some("up");
            for (side, key) in ["down", "up", "north", "south", "west", "east"].into_iter().enumerate() {
                let Some(face) = element["faces"].get(key) else { continue };
                let Some(spot) = self.texture(&model["textures"], face["texture"].as_str().unwrap_or_default()) else { continue };
                let uv = face["uv"].as_array().filter(|uv| uv.len() == 4).map(|uv| [0, 1, 2, 3].map(|index| uv[index].as_f64().unwrap_or(0.0) as f32));
                let mut made = face_of(side, from, to, uv, (face["rotation"].as_i64().unwrap_or(0) / 90).rem_euclid(4) as usize, spot);
                made.cull = face["cullface"].as_str().and_then(side_of);
                made.tint = if face["tintindex"].as_i64().is_some_and(|index| index >= 0) { Tint::Grass } else { Tint::None };
                made.even = even;
                lean(&mut made, &element["rotation"]);
                faces.push(made);
            }
        }
        (faces, model["ambientocclusion"].as_bool() != Some(false))
    }

    fn texture(&self, textures: &Value, name: &str) -> Option<Spot> {
        let mut name = name.to_string();
        // Names lead to names; a loop ends here.
        for _ in 0..12 {
            let next = textures.get(name.trim_start_matches('#'));
            match next {
                Some(Value::String(next)) => name = next.clone(),
                Some(next) => name = next["sprite"].as_str()?.to_string(),
                None => break,
            }
            if !name.starts_with('#') {
                break;
            }
        }
        self.spot(&name)
    }

    fn spot(&self, name: &str) -> Option<Spot> {
        let name = name.trim_start_matches('#');
        self.spots.get(name).or_else(|| self.spots.get(&format!("minecraft:{name}"))).copied()
    }

    /// Blocks the game draws with code instead of a model, in the simplest shape that reads as
    /// them.
    fn by_hand<'a>(&mut self, space: &str, name: &str, value: &dyn Fn(&str) -> Option<&'a str>) -> Option<Vec<Face>> {
        let turned = match value("facing") {
            Some("west") => 1,
            Some("north") => 2,
            Some("east") => 3,
            _ => 0,
        };
        let particle = {
            let states = self.json(&format!("assets/{space}/blockstates/{name}.json"));
            let model = states.and_then(|states| Some(states["variants"].as_object()?.values().next().map(|first| first.get(0).unwrap_or(first).clone())?["model"].as_str()?.to_string()));
            model.and_then(|model| self.model(&model)).and_then(|model| self.texture(&model["textures"], "#particle"))
        };
        let mut faces = Vec::new();
        let cuboid = |faces: &mut Vec<Face>, from: [f32; 3], to: [f32; 3], spot: Spot, uv: Option<[[f32; 4]; 6]>, turned_over: bool| {
            for side in 0..6 {
                let mut face = face_of(side, from, to, uv.map(|uv| uv[side]), if turned_over && side > UP { 2 } else { 0 }, spot);
                let edge = [from[1] <= 0.0, to[1] >= 16.0, from[2] <= 0.0, to[2] >= 16.0, from[0] <= 0.0, to[0] >= 16.0][side];
                face.cull = edge.then_some(side);
                faces.push(face);
            }
        };
        if name.ends_with("chest") {
            let which = match name {
                "ender_chest" => "ender".to_string(),
                "trapped_chest" => "trapped".to_string(),
                "chest" => "normal".to_string(),
                other => other.trim_start_matches("waxed_").trim_end_matches("_chest").split('_').rev().collect::<Vec<_>>().join("_"),
            };
            let spot = self.spot(&format!("entity/chest/{which}")).or_else(|| self.spot("entity/chest/normal"))?;
            // Two side by side meet in the middle.
            let (left, right) = match value("type") {
                Some("left") => (1.0, 16.0),
                Some("right") => (0.0, 15.0),
                _ => (1.0, 15.0),
            };
            let sides = |top: f32, bottom: f32| [[10.5, top, 14.0, bottom], [3.5, top, 7.0, bottom], [7.0, top, 10.5, bottom], [0.0, top, 3.5, bottom]];
            let around = |low: [f32; 4], high: [f32; 4], [north, south, west, east]: [[f32; 4]; 4]| [low, high, north, south, west, east];
            cuboid(&mut faces, [left, 0.0, 1.0], [right, 10.0, 15.0], spot, Some(around([7.0, 4.75, 10.5, 8.25], [3.5, 4.75, 7.0, 8.25], sides(8.25, 10.75))), true);
            cuboid(&mut faces, [left, 9.0, 1.0], [right, 14.0, 15.0], spot, Some(around([3.5, 0.0, 7.0, 3.5], [7.0, 0.0, 10.5, 3.5], sides(3.5, 4.75))), true);
            if value("type") != Some("left") && value("type") != Some("right") {
                cuboid(&mut faces, [7.0, 7.0, 15.0], [9.0, 11.0, 16.0], spot, Some([[0.25, 0.25, 0.75, 1.25]; 6]), true);
            }
        } else if name.ends_with("shulker_box") {
            let colour = name.trim_end_matches("shulker_box").trim_end_matches('_');
            let spot = self.spot(&if colour.is_empty() { "entity/shulker/shulker".into() } else { format!("entity/shulker/shulker_{colour}") })?;
            let side = |top: f32, bottom: f32| [[4.0, top, 8.0, bottom], [12.0, top, 16.0, bottom], [0.0, top, 4.0, bottom], [8.0, top, 12.0, bottom]];
            let around = |[north, south, west, east]: [[f32; 4]; 4]| [[8.0, 0.0, 12.0, 4.0], [4.0, 0.0, 8.0, 4.0], north, south, west, east];
            cuboid(&mut faces, [0.0; 3], [16.0, 4.0, 16.0], spot, Some(around(side(12.0, 13.0))), false);
            cuboid(&mut faces, [0.0, 4.0, 0.0], [16.0, 16.0, 16.0], spot, Some(around(side(4.0, 7.0))), false);
        } else if name.ends_with("sign") {
            let spot = particle?;
            match (name.contains("wall"), name.contains("hanging")) {
                (true, false) => cuboid(&mut faces, [0.0, 4.5, 0.0], [16.0, 12.5, 1.75], spot, None, false),
                (_, true) => cuboid(&mut faces, [1.0, 0.0, 7.0], [15.0, 10.0, 9.0], spot, None, false),
                _ => {
                    cuboid(&mut faces, [0.0, 9.0, 7.25], [16.0, 17.0, 8.75], spot, None, false);
                    cuboid(&mut faces, [7.25, 0.0, 7.25], [8.75, 9.0, 8.75], spot, None, false);
                }
            }
        } else if name.ends_with("banner") {
            let colour = name.trim_end_matches("_wall_banner").trim_end_matches("_banner");
            let spot = self.spot(&format!("block/{colour}_wool")).or(particle)?;
            cuboid(&mut faces, [1.5, 0.0, 7.0], [14.5, 28.0, 8.0], spot, None, false);
        } else if name.ends_with("head") || name.ends_with("skull") {
            let spot = self.spot(match name.trim_end_matches("_head").trim_end_matches("_skull").trim_end_matches("_wall") {
                "skeleton" => "block/bone_block_side",
                "wither_skeleton" => "block/coal_block",
                "zombie" | "creeper" => "block/moss_block",
                "piglin" => "block/pink_terracotta",
                "dragon" => "block/black_concrete",
                _ => "block/terracotta",
            })?;
            let (low, back) = if name.contains("wall") { (4.0, 0.0) } else { (0.0, 4.0) };
            cuboid(&mut faces, [4.0, low, back], [12.0, low + 8.0, back + 8.0], spot, None, false);
        } else if name.starts_with("end_portal") || name == "end_gateway" {
            cuboid(&mut faces, [0.0, 6.0, 0.0], [16.0, 12.0, 16.0], self.spot("block/black_concrete")?, None, false);
        } else {
            // A mod's machine, most often: its size at least is right.
            cuboid(&mut faces, [0.0; 3], [16.0; 3], particle?, None, false);
        }
        for face in &mut faces {
            turn(face, 0, turned, 0);
        }
        Some(faces)
    }

    /// The number of a biome, by its name.
    pub fn biome(&mut self, name: &str) -> u16 {
        if let Some(number) = self.biome_numbers.get(name) {
            return *number;
        }
        let (space, plain) = name.split_once(':').unwrap_or(("minecraft", name));
        let file = self.json(&format!("data/{space}/worldgen/biome/{plain}.json")).unwrap_or(Value::Null);
        // Colours are numbers in some versions, "#rrggbb" in others, and have moved about.
        let colour = |key: &str| {
            let places = [&file["effects"][key], &file["attributes"][format!("minecraft:visual/{key}")], &file[key]];
            places.into_iter().find_map(|value| value.as_i64().map(|number| number as u32).or_else(|| u32::from_str_radix(value.as_str()?.strip_prefix('#')?, 16).ok()))
        };
        let heat = file["temperature"].as_f64().unwrap_or(0.8).clamp(0.0, 1.0);
        let wet = file["downfall"].as_f64().unwrap_or(0.4).clamp(0.0, 1.0) * heat;
        let mapped = |map: &Option<image::RgbImage>| {
            map.as_ref()?.get_pixel_checked(((1.0 - heat) * 255.0) as u32, ((1.0 - wet) * 255.0) as u32).map(|pixel| pixel.0)
        };
        let mut grass = colour("grass_color").map(rgb).or_else(|| mapped(&self.maps[0])).unwrap_or([145, 189, 89]);
        match file["effects"]["grass_color_modifier"].as_str() {
            Some("dark_forest") => {
                let [r, g, b] = grass.map(u32::from);
                grass = rgb((((r << 16 | g << 8 | b) & 0xfe_fefe) + 0x28_340a) >> 1);
            }
            Some("swamp") => grass = rgb(0x6a_7039),
            _ => {}
        }
        let biome = Biome {
            grass,
            foliage: colour("foliage_color").map(rgb).or_else(|| mapped(&self.maps[1])).unwrap_or([119, 171, 47]),
            dry: colour("dry_foliage_color").map(rgb).or_else(|| mapped(&self.maps[2])).unwrap_or([163, 117, 70]),
            water: rgb(colour("water_color").unwrap_or(0x3f_76e4)),
        };
        let number = self.biomes.len() as u16;
        self.biomes.push(biome);
        self.biome_numbers.insert(name.to_string(), number);
        number
    }
}

pub fn rgb(colour: u32) -> [u8; 3] {
    [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8]
}

/// Gives see-through pixels the colour of what's beside them, so leaves far away don't go dark.
fn bleed(picture: &mut image::RgbaImage) {
    let (mut sum, mut count) = ([0u32; 3], 0);
    for pixel in picture.pixels().filter(|pixel| pixel[3] > 127) {
        (0..3).for_each(|index| sum[index] += u32::from(pixel[index]));
        count += 1;
    }
    if count == 0 {
        return;
    }
    let mean = sum.map(|sum| (sum / count) as u8);
    for pixel in picture.pixels_mut().filter(|pixel| pixel[3] == 0) {
        *pixel = image::Rgba([mean[0], mean[1], mean[2], 0]);
    }
}

/// What a property of a block usually is, going by how the game sets its own blocks up.
fn usually(name: &str, key: &str, values: &[String]) -> String {
    let guess = match key {
        "axis" if name == "nether_portal" => "x",
        "axis" => "y",
        "facing" => match name {
            "hopper" => "down",
            "observer" => "south",
            _ if name.ends_with("shulker_box") || name.contains("amethyst") || name == "end_rod" || name.ends_with("lightning_rod") => "up",
            _ => "north",
        },
        "half" if name.ends_with("stairs") || name.ends_with("trapdoor") => "bottom",
        "half" => "lower",
        "type" if name.ends_with("chest") => "single",
        "type" if name.ends_with("piston_head") => "normal",
        "type" => "bottom",
        "shape" if name.ends_with("rail") => "north_south",
        "shape" => "straight",
        "lit" if name.contains("campfire") || name.contains("redstone_torch") || name.contains("redstone_wall_torch") => "true",
        "up" | "down" | "north" | "south" | "east" | "west" if name.ends_with("mushroom_block") || name == "mushroom_stem" => "true",
        "up" if name.ends_with("_wall") => "true",
        "enabled" => "true",
        "hinge" => "left",
        "part" => "foot",
        "face" => "wall",
        "attachment" => "floor",
        "mode" => match name {
            "structure_block" => "load",
            "test_block" => "start",
            _ => "compare",
        },
        "rotation" if name.ends_with("_sign") => "8",
        "bottom" | "tip" if name.starts_with("pale_") => "true",
        "creaking_heart_state" => "uprooted",
        "vertical_direction" => "up",
        "thickness" => "tip",
        "orientation" => "north_up",
        "distance" => "7",
        "delay" | "layers" | "candles" | "pickles" | "eggs" | "flower_amount" | "segment_amount" => "1",
        "level" if name.contains("cauldron") => "1",
        "level" if name == "light" => "15",
        "sculk_sensor_phase" | "trial_spawner_state" | "vault_state" => "inactive",
        "copper_golem_pose" => "standing",
        "side_chain" => "unconnected",
        _ => "",
    };
    let offered = |usual: &str| values.iter().any(|value| value == usual);
    if offered(guess) {
        return guess.to_string();
    }
    if let Some(usual) = ["false", "none", "0"].into_iter().find(|usual| offered(usual)) {
        return usual.to_string();
    }
    // Only what's out of the ordinary is told apart ("lit": "true"): then it's something else.
    match values.first().map(String::as_str) {
        _ if matches!((name, key), ("composter", "level")) => "0".into(),
        _ if matches!((name, key), ("bamboo", "leaves")) => "none".into(),
        Some("true") => "false".into(),
        Some(_) if matches!(key, "north" | "south" | "east" | "west") => "none".into(),
        Some(_) if !guess.is_empty() => guess.into(),
        first => first.unwrap_or_default().into(),
    }
}

fn tint_of<'a>(name: &str, value: &dyn Fn(&str) -> Option<&'a str>) -> Tint {
    let number = |key: &str| value(key).and_then(|value| value.parse::<u32>().ok()).unwrap_or(0);
    match name {
        "spruce_leaves" => Tint::Fixed(0x61_9961),
        "birch_leaves" => Tint::Fixed(0x80_a755),
        "lily_pad" => Tint::Fixed(0x20_8030),
        "leaf_litter" => Tint::DryFoliage,
        "vine" => Tint::Foliage,
        "attached_melon_stem" | "attached_pumpkin_stem" => Tint::Fixed(0xe0_c71c),
        "melon_stem" | "pumpkin_stem" => {
            let age = number("age");
            Tint::Fixed((age * 32) << 16 | (255 - age * 8) << 8 | age * 4)
        }
        "redstone_wire" => {
            let power = number("power").min(15);
            Tint::Fixed((if power == 0 { 76 } else { 102 + power * 10 }) << 16 | (power.saturating_sub(11) * 12) << 8)
        }
        _ if name.contains("cauldron") => Tint::Water,
        _ if name.ends_with("leaves") => Tint::Foliage,
        _ => Tint::Grass,
    }
}

/// Whether a part of a multipart block is there: any of, all of, or every property as asked.
fn holds(when: &Value, has: &dyn Fn(&str, &str) -> bool) -> bool {
    let Some(when) = when.as_object() else { return true };
    if let Some(any) = when.get("OR").and_then(Value::as_array) {
        return any.iter().any(|one| holds(one, has));
    }
    if let Some(all) = when.get("AND").and_then(Value::as_array) {
        return all.iter().all(|one| holds(one, has));
    }
    when.iter().all(|(key, value)| match value {
        Value::String(wanted) => match wanted.strip_prefix('!') {
            Some(not) => !has(key, not),
            None => has(key, wanted),
        },
        other => has(key, &other.to_string()),
    })
}

fn side_of(name: &str) -> Option<usize> {
    ["down", "up", "north", "south", "west", "east"].iter().position(|side| *side == name).or((name == "bottom").then_some(DOWN))
}

fn three(value: &Value) -> Option<[f32; 3]> {
    let list = value.as_array().filter(|list| list.len() == 3)?;
    Some([0, 1, 2].map(|index| list[index].as_f64().unwrap_or(0.0) as f32))
}

fn whole(face: &Face) -> bool {
    let across = match face.side {
        DOWN | UP => [0, 2],
        NORTH | SOUTH => [0, 1],
        _ => [1, 2],
    };
    across.into_iter().all(|axis| face.corners.iter().any(|corner| corner[axis] <= 0.01) && face.corners.iter().any(|corner| corner[axis] >= 15.99))
}

/// Where on a texture a point of a side falls, laid flat.
fn flat(side: usize, [x, y, z]: [f32; 3]) -> [f32; 2] {
    match side {
        DOWN => [x, 16.0 - z],
        UP => [x, z],
        NORTH => [16.0 - x, 16.0 - y],
        SOUTH => [x, 16.0 - y],
        WEST => [z, 16.0 - y],
        _ => [16.0 - z, 16.0 - y],
    }
}

fn face_of(side: usize, from: [f32; 3], to: [f32; 3], uv: Option<[f32; 4]>, turned: usize, spot: Spot) -> Face {
    let ([x0, y0, z0], [x1, y1, z1]) = (from, to);
    let corners = match side {
        DOWN => [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]],
        UP => [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
        NORTH => [[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]],
        SOUTH => [[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]],
        WEST => [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
        _ => [[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]],
    };
    let [u0, v0, u1, v1] = uv.unwrap_or_else(|| {
        let (one, other) = (flat(side, corners[0]), flat(side, corners[2]));
        [one[0], one[1], other[0], other[1]].map(|at| at.clamp(0.0, 16.0))
    });
    // A hair inside, so a neighbour on the sheet never shows along an edge.
    let inside = |at: f32, other: f32| at + (other - at).signum() * if (other - at).abs() > 0.2 { 0.04 } else { 0.0 };
    let place = |index: usize| {
        let index = (index + turned) % 4;
        let u = if index < 2 { inside(u0, u1) } else { inside(u1, u0) };
        let v = if index == 0 || index == 3 { inside(v0, v1) } else { inside(v1, v0) };
        [spot.x + u * spot.size, spot.y + v * spot.size]
    };
    Face { corners, uv: [place(0), place(1), place(2), place(3)], side, cull: None, tint: Tint::None, even: false, clear: spot.clear }
}

/// Turns a face about an element's own axis, as models ask in degrees.
fn lean(face: &mut Face, rotation: &Value) {
    let Some(origin) = three(&rotation["origin"]) else { return };
    let mut turns: Vec<(usize, f32)> = Vec::new();
    if let (Some(axis), Some(angle)) = (rotation["axis"].as_str(), rotation["angle"].as_f64()) {
        turns.push((match axis { "x" => 0, "y" => 1, _ => 2 }, angle as f32));
    }
    for (axis, key) in ["x", "y", "z"].into_iter().enumerate() {
        if let Some(angle) = rotation[key].as_f64() {
            turns.push((axis, angle as f32));
        }
    }
    for (axis, degrees) in turns {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let grow = if rotation["rescale"].as_bool() == Some(true) && cos.abs() > 0.01 { 1.0 / cos.abs() } else { 1.0 };
        let (one, other) = [(1, 2), (2, 0), (0, 1)][axis];
        for corner in &mut face.corners {
            let (a, b) = (corner[one] - origin[one], corner[other] - origin[other]);
            corner[one] = origin[one] + (a * cos - b * sin) * grow;
            corner[other] = origin[other] + (a * sin + b * cos) * grow;
        }
        if degrees != 0.0 {
            face.cull = None;
        }
    }
}

/// Turns a face with its whole block, in quarters: about x, then y, then z.
fn turn(face: &mut Face, x: i64, y: i64, z: i64) {
    let spin = |point: [f32; 3]| {
        let [mut a, mut b, mut c] = point;
        for _ in 0..x {
            (b, c) = (c, -b);
        }
        for _ in 0..z {
            (a, b) = (b, -a);
        }
        for _ in 0..y {
            (a, c) = (-c, a);
        }
        [a, b, c]
    };
    let side = |side: usize| {
        let turned = spin(WAYS[side].map(|way| way as f32));
        WAYS.iter().position(|way| (0..3).all(|axis| (way[axis] as f32 - turned[axis]).abs() < 0.5)).unwrap_or(side)
    };
    for corner in &mut face.corners {
        *corner = spin(corner.map(|at| at - 8.0)).map(|at| at + 8.0);
    }
    face.side = side(face.side);
    face.cull = face.cull.map(side);
}

#[cfg(test)]
mod tests {
    use super::*;

    const EAST: usize = 5;

    fn spot() -> Spot {
        Spot { x: 32.0, y: 16.0, size: 1.0, clear: false }
    }

    /// Against the game's own list: `java -DbundlerMainClass=net.minecraft.data.Main -jar
    /// server.jar --reports` writes it. WISP_BLOCKS=…/reports/blocks.json WISP_GAME=…/26.3.jar
    #[test]
    #[ignore = "needs the game"]
    fn every_block_is_as_the_game_has_it() {
        let blocks: Value = serde_json::from_slice(&std::fs::read(std::env::var("WISP_BLOCKS").unwrap()).unwrap()).unwrap();
        let mut models = Models::open(Path::new(&std::env::var("WISP_GAME").unwrap()), &[]).unwrap();
        let mut wrong = Vec::new();
        for (name, block) in blocks.as_object().unwrap() {
            let plain = name.trim_start_matches("minecraft:");
            let default = block["states"].as_array().unwrap().iter().find(|state| state["default"] == true).unwrap();
            for (key, value) in models.usual("minecraft", plain) {
                let real = default["properties"][&key].as_str().unwrap_or("(none)");
                if real != value {
                    wrong.push(format!("{plain}: {key} is {real}, not {value}"));
                }
            }
            if default["properties"]["waterlogged"] == "true" && !models.usual("minecraft", plain).contains(&("waterlogged".into(), "true".into())) {
                wrong.push(format!("{plain}: is in water"));
            }
        }
        assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }

    #[test]
    fn a_block_with_nothing_written_is_as_it_usually_is() {
        let of = |name: &str, key: &str, values: &[&str]| usually(name, key, &values.iter().map(|value| value.to_string()).collect::<Vec<_>>());
        assert_eq!(of("grass_block", "snowy", &["true", "false"]), "false");
        assert_eq!(of("oak_stairs", "half", &["bottom", "top"]), "bottom");
        assert_eq!(of("rose_bush", "half", &["lower", "upper"]), "lower");
        assert_eq!(of("oak_log", "axis", &["x", "y", "z"]), "y");
        assert_eq!(of("oak_fence", "north", &["true"]), "false");
        assert_eq!(of("diorite_wall", "up", &["true"]), "true");
        assert_eq!(of("diorite_wall", "north", &["low", "tall"]), "none");
        assert_eq!(of("campfire", "lit", &["false", "true"]), "true");
        assert_eq!(of("pink_petals", "flower_amount", &["1", "2", "3", "4"]), "1");
    }

    #[test]
    fn a_block_turned_a_quarter_looks_the_next_way() {
        // As the game turns them: north, east, south, west with y; up goes north with x.
        let mut face = face_of(NORTH, [0.0; 3], [16.0; 3], None, 0, spot());
        face.cull = Some(NORTH);
        turn(&mut face, 0, 1, 0);
        assert_eq!((face.side, face.cull), (EAST, Some(EAST)));
        assert!(face.corners.iter().all(|corner| corner[0] == 16.0), "{:?}", face.corners);
        let mut face = face_of(UP, [0.0; 3], [16.0; 3], None, 0, spot());
        face.cull = Some(UP);
        turn(&mut face, 1, 0, 0);
        assert_eq!(face.side, NORTH);
        assert!(whole(&face) && face.corners.iter().all(|corner| corner[2] == 0.0));
    }

    #[test]
    fn a_face_takes_its_part_of_the_texture() {
        // The lower half of a side: the lower half of the picture, a hair inside.
        let face = face_of(SOUTH, [0.0; 3], [16.0, 8.0, 16.0], None, 0, spot());
        let (low, high) = (face.uv.iter().map(|uv| uv[1]).fold(f32::MAX, f32::min), face.uv.iter().map(|uv| uv[1]).fold(f32::MIN, f32::max));
        assert!((low - 24.04).abs() < 0.01 && (high - 31.96).abs() < 0.01, "{low} {high}");
    }

    #[test]
    fn parts_of_a_block_come_and_go_with_its_properties() {
        let has = |key: &str, wanted: &str| [("north", "true"), ("east", "low")].iter().any(|(property, value)| *property == key && wanted.split('|').any(|one| one == *value));
        let when = |text: &str| holds(&serde_json::from_str(text).unwrap(), &has);
        assert!(when(r#"{"north":"true"}"#) && !when(r#"{"south":"true"}"#));
        assert!(when(r#"{"east":"low|tall"}"#));
        assert!(when(r#"{"OR":[{"south":"true"},{"north":"true","east":"low"}]}"#));
        assert!(!when(r#"{"AND":[{"north":"true"},{"east":"tall"}]}"#));
    }
}

//! Turns a chunk into faces to draw: only the ones somebody could see, lit as the game lit them.

use super::chunk::Chunk;
use super::models::{DOWN, Liquid, Look, Models, SHADE, Tint, UP, WAYS};

/// Bytes to a corner: x, y and z in sixty-fourths of a block (i16), light from the sky and from
/// blocks (u8), where on the sheet in sixteenths of a pixel (u16), and the colour (u8), all
/// little-endian. Four corners to a face.
pub const CORNER: usize = 16;

/// What's drawn first, and what's drawn over it because it shows through.
#[derive(Default)]
pub struct Mesh {
    pub solid: Vec<u8>,
    pub clear: Vec<u8>,
}

/// A chunk with the eight around it: `[z][x]`, itself in the middle.
pub type Around<'a> = [[Option<&'a Chunk>; 3]; 3];

/// Which of what's under the ground is drawn too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Under {
    /// Only what daylight reaches, and the ground itself.
    Nothing,
    /// Between these heights as well: somebody is down there.
    Between(i32, i32),
    /// All of it: a place without a sky.
    Everything,
}

struct Look3<'a> {
    around: Around<'a>,
    models: &'a Models,
}

impl<'a> Look3<'a> {
    fn chunk(&self, x: i32, z: i32) -> Option<(&'a Chunk, usize, usize)> {
        let chunk = self.around[((z >> 4) + 1) as usize][((x >> 4) + 1) as usize]?;
        Some((chunk, (x & 15) as usize, (z & 15) as usize))
    }

    fn at(&self, x: i32, y: i32, z: i32) -> &'a Look {
        self.models.look(self.chunk(x, z).map_or(0, |(chunk, x, z)| chunk.block(x, y, z)))
    }

    /// Light from the sky and from blocks. What isn't known is as light as day.
    fn light(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        self.chunk(x, z).map_or((15, 0), |(chunk, x, z)| chunk.light(x, y, z))
    }

    fn ground(&self, x: i32, z: i32) -> i32 {
        self.chunk(x, z).map_or(i32::MIN, |(chunk, x, z)| chunk.ground[x + z * 16].into())
    }
}

pub fn mesh(around: Around, models: &Models, under: Under) -> Mesh {
    let mut mesh = Mesh::default();
    let Some(chunk) = around[1][1] else { return mesh };
    let world = Look3 { around, models };
    for (index, section) in chunk.sections.iter().enumerate() {
        let Some(section) = section else { continue };
        if section.blocks.len() == 1 && models.look(section.blocks[0]).nothing {
            continue;
        }
        let base = (chunk.lowest + index as i32) * 16;
        for place in 0..4096usize {
            let look = models.look(section.block(place));
            if look.nothing {
                continue;
            }
            let (x, y, z) = ((place & 15) as i32, base + (place >> 8) as i32, ((place >> 4) & 15) as i32);
            block(&mut mesh, &world, chunk, look, [x, y, z], under);
        }
    }
    mesh
}

/// Whether anyone could see into this place, given what's drawn under the ground.
fn seen(world: &Look3, x: i32, y: i32, z: i32, under: Under) -> bool {
    match under {
        Under::Everything => true,
        Under::Between(from, to) if (from..=to).contains(&y) => true,
        _ => {
            let (sky, lamps) = world.light(x, y, z);
            // Lamplight above the sea is a room somebody built, which shows through its windows.
            sky > 0 || y > world.ground(x, z) || (lamps > 0 && y > 60)
        }
    }
}

fn block(mesh: &mut Mesh, world: &Look3, chunk: &Chunk, look: &Look, [x, y, z]: [i32; 3], under: Under) {
    // Each side once: whether the neighbour leaves it to be seen.
    let mut open = [false; 6];
    let mut any = false;
    for (side, [dx, dy, dz]) in WAYS.into_iter().enumerate() {
        let (nx, ny, nz) = (x + dx, y + dy, z + dz);
        // The chunk beyond isn't there (yet): no wall along the edge.
        if world.chunk(nx, nz).is_none() {
            continue;
        }
        let next = world.at(nx, ny, nz);
        open[side] = !next.covers[side ^ 1] && !(look.joins && next.joins && next.kind == look.kind) && seen(world, nx, ny, nz, under);
        any |= open[side];
    }
    if !any && (look.solid || !seen(world, x, y, z, under)) {
        return;
    }
    if let Some((liquid, level)) = look.liquid {
        pour(mesh, world, chunk, look, liquid, level, [x, y, z], under);
    }
    let Some(faces) = (match look.ways.len() {
        0 => None,
        1 => look.ways.first(),
        // Always the same one for the same place.
        several => look.ways.get((x.wrapping_mul(3_129_871) ^ z.wrapping_mul(116_129_781) ^ y.wrapping_mul(7919)).wrapping_mul(42_317_861).unsigned_abs() as usize / 65536 % several),
    }) else {
        return;
    };
    for face in faces {
        if face.cull.is_some_and(|side| !open[side]) {
            continue;
        }
        let tint = colour(face.tint, world, chunk, x, y, z);
        let shade = if face.even { 1.0 } else { SHADE[face.side] };
        // A face on the block's edge is lit by what's beyond it.
        let beyond = face.cull.map_or([x, y, z], |side| [x + WAYS[side][0], y + WAYS[side][1], z + WAYS[side][2]]);
        let out = if face.clear { &mut mesh.clear } else { &mut mesh.solid };
        for (corner, uv) in face.corners.iter().zip(&face.uv) {
            let (sky, light, dark) = if look.smooth && !face.even && face.cull.is_some() { corner_light(world, beyond, face.side, *corner) } else { flat_light(world, beyond, [x, y, z]) };
            put(out, [x as f32 + corner[0] / 16.0, y as f32 + corner[1] / 16.0, z as f32 + corner[2] / 16.0], *uv, sky, light, tint, shade * dark);
        }
    }
}

fn flat_light(world: &Look3, beyond: [i32; 3], own: [i32; 3]) -> (f32, f32, f32) {
    let (sky, light) = world.light(beyond[0], beyond[1], beyond[2]);
    let (own_sky, own_light) = world.light(own[0], own[1], own[2]);
    (sky.max(own_sky).into(), light.max(own_light).into(), 1.0)
}

/// The light at one corner of a side: of the four places that meet there, and darker the more of
/// them are filled, which is what makes edges and corners read.
fn corner_light(world: &Look3, [x, y, z]: [i32; 3], side: usize, corner: [f32; 3]) -> (f32, f32, f32) {
    let toward = |at: f32| if at > 8.0 { 1 } else { -1 };
    let (one, other) = match side / 2 {
        0 => ([toward(corner[0]), 0, 0], [0, 0, toward(corner[2])]),
        1 => ([toward(corner[0]), 0, 0], [0, toward(corner[1]), 0]),
        _ => ([0, toward(corner[1]), 0], [0, 0, toward(corner[2])]),
    };
    let place = |a: i32, b: i32| [x + one[0] * a + other[0] * b, y + one[1] * a + other[1] * b, z + one[2] * a + other[2] * b];
    let filled = |[x, y, z]: [i32; 3]| world.at(x, y, z).solid;
    let (first, second) = (filled(place(1, 0)), filled(place(0, 1)));
    let between = (first && second) || filled(place(1, 1));
    let (mut sky, mut light, mut count) = (0.0, 0.0, 0.0);
    for (at, full) in [(place(0, 0), false), (place(1, 0), first), (place(0, 1), second), (place(1, 1), between)] {
        if !full {
            let (from_sky, from_blocks) = world.light(at[0], at[1], at[2]);
            sky += f32::from(from_sky);
            light += f32::from(from_blocks);
            count += 1.0;
        }
    }
    let dark = 1.0 - 0.2 * f32::from(u8::from(first) + u8::from(second) + u8::from(between));
    (sky / count, light / count, dark)
}

fn colour(tint: Tint, world: &Look3, chunk: &Chunk, x: i32, y: i32, z: i32) -> [u8; 3] {
    match tint {
        Tint::None => [255; 3],
        Tint::Fixed(colour) => super::models::rgb(colour),
        _ => {
            let biome = world.models.biome_look(chunk.biome(x as usize, y, z as usize));
            match tint {
                Tint::Foliage => biome.foliage,
                Tint::DryFoliage => biome.dry,
                Tint::Water => biome.water,
                _ => biome.grass,
            }
        }
    }
}

/// Water and lava: their tops lean toward where they run.
#[allow(clippy::too_many_arguments)]
fn pour(mesh: &mut Mesh, world: &Look3, chunk: &Chunk, look: &Look, liquid: Liquid, level: u8, [x, y, z]: [i32; 3], under: Under) {
    let same = |look: &Look| look.liquid.is_some_and(|(other, _)| other == liquid);
    let own = |level: u8| if level >= 8 { 8.0 / 9.0 } else { f32::from(8 - level) / 9.0 };
    let height = |x: i32, z: i32| -> Option<f32> {
        if same(world.at(x, y + 1, z)) {
            return Some(1.0);
        }
        let here = world.at(x, y, z);
        match here.liquid {
            Some((other, level)) if other == liquid => Some(own(level)),
            _ if here.solid => None,
            _ => Some(0.0),
        }
    };
    let top = if same(world.at(x, y + 1, z)) { None } else { Some(own(level)) };
    // Each corner stands as high as the four places that meet there, sources counting for more.
    let corner = |dx: i32, dz: i32| -> f32 {
        if top.is_none() {
            return 1.0;
        }
        let (mut sum, mut weight) = (0.0, 0.0);
        for (ox, oz) in [(0, 0), (dx, 0), (0, dz), (dx, dz)] {
            match height(x + ox, z + oz) {
                Some(high) if high >= 1.0 => return 1.0,
                Some(high) => {
                    let counts = if high >= 0.8 { 10.0 } else { 1.0 };
                    sum += high * counts;
                    weight += counts;
                }
                None => {}
            }
        }
        if weight == 0.0 { own(level) } else { sum / weight }
    };
    let high = [corner(-1, -1), corner(-1, 1), corner(1, 1), corner(1, -1)];
    let [u, v] = if liquid == Liquid::Water { world.models.water } else { world.models.lava };
    let (tint, clear) = if liquid == Liquid::Water { (colour(Tint::Water, world, chunk, x, y, z), true) } else { ([255; 3], false) };
    let out = if clear { &mut mesh.clear } else { &mut mesh.solid };
    let (fx, fy, fz) = (x as f32, y as f32, z as f32);
    for (side, [dx, dy, dz]) in WAYS.into_iter().enumerate() {
        let (nx, ny, nz) = (x + dx, y + dy, z + dz);
        if world.chunk(nx, nz).is_none() {
            continue;
        }
        let next = world.at(nx, ny, nz);
        // The top shows under a block that doesn't touch it.
        let hidden = if side == UP { top.is_some_and(|_| high.iter().all(|high| *high >= 1.0)) && next.covers[DOWN] } else { next.covers[side ^ 1] };
        if same(next) || hidden || (side != UP && look.covers[side]) || !(seen(world, nx, ny, nz, under) || seen(world, x, y, z, under)) {
            continue;
        }
        let (nw, sw, se, ne) = (high[0], high[1], high[2], high[3]);
        let corners: [[f32; 3]; 4] = match side {
            DOWN => [[0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0]],
            UP => [[0.0, nw, 0.0], [0.0, sw, 1.0], [1.0, se, 1.0], [1.0, ne, 0.0]],
            2 => [[1.0, ne, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, nw, 0.0]],
            3 => [[0.0, sw, 1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, se, 1.0]],
            4 => [[0.0, nw, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, sw, 1.0]],
            _ => [[1.0, se, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, ne, 0.0]],
        };
        let (sky, light, _) = flat_light(world, [nx, ny, nz], [x, y, z]);
        let light = if liquid == Liquid::Lava { 15.0 } else { light };
        let uv = [[0.1, 0.1], [0.1, 15.9], [15.9, 15.9], [15.9, 0.1]];
        for (corner, at) in corners.iter().zip(uv) {
            put(out, [fx + corner[0], fy + corner[1], fz + corner[2]], [u + at[0], v + at[1]], sky, light, tint, SHADE[side]);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn put(out: &mut Vec<u8>, at: [f32; 3], uv: [f32; 2], sky: f32, light: f32, tint: [u8; 3], shade: f32) {
    for at in at {
        out.extend(((at * 64.0).round() as i16).to_le_bytes());
    }
    out.extend([(sky * 17.0) as u8, (light * 17.0) as u8]);
    for at in uv {
        out.extend(((at * 16.0).round() as u16).to_le_bytes());
    }
    out.extend(tint.map(|part| (f32::from(part) * shade) as u8));
    out.push(255);
}

// The skin stage's build: "Lantern Shrine", a floating island at night. You stand on a stone path
// that runs through a vermilion torii and up a flight of stone stairs, past two little Wisp
// guardians, to a dark timber shrine whose paper walls glow from the lamps inside, under a curved
// tile roof.
// Cherry trees lean over it all and shed petals; a pond spills off the island's edge as a waterfall;
// stone lanterns light the way. Built block by block in the game's own blocks, so the same build can
// be placed in a world (`Build.toCommands`).
//
// Coordinates are blocks: x east, z south (towards the camera), y up; the player stands on (0, 0, 0).

import { Build, type BlockState, type Facing } from "./blocks";

// ── Noise, for shapes that look grown rather than drawn ──

function hash(x: number, y: number, z: number, seed: number) {
  const s = Math.sin(x * 127.1 + y * 311.7 + z * 74.7 + seed * 19.19) * 43758.5453;
  return s - Math.floor(s);
}

function noise(x: number, y: number, z: number, seed = 1): number {
  const xi = Math.floor(x);
  const yi = Math.floor(y);
  const zi = Math.floor(z);
  const [fx, fy, fz] = [x - xi, y - yi, z - zi].map((f) => f * f * (3 - 2 * f));
  const c = (dx: number, dy: number, dz: number) => hash(xi + dx, yi + dy, zi + dz, seed);
  const l = (a: number, b: number, k: number) => a + (b - a) * k;
  return l(l(l(c(0, 0, 0), c(1, 0, 0), fx), l(c(0, 1, 0), c(1, 1, 0), fx), fy), l(l(c(0, 0, 1), c(1, 0, 1), fx), l(c(0, 1, 1), c(1, 1, 1), fx), fy), fz);
}

function seeded(seed: number) {
  let state = seed % 2147483647;
  return () => {
    state = (state * 16807) % 2147483647;
    return (state - 1) / 2147483646;
  };
}

const stairs = (id: string, facing: Facing, half: "bottom" | "top" = "bottom"): BlockState => ({ id, facing, half });
const slab = (id: string, half: "bottom" | "top" = "bottom"): BlockState => ({ id, half });

// ── The plan ──

/** How far the build is turned about the player, so the stage's first view sees it three-quarters on:
 *  the torii and shrine off to the right, a cherry tree and the moon to the left. */
export const TURN = -0.5;

/** The torii's row, the stairs, the terrace and the shrine, front to back. */
export const PLAN = {
  toriiZ: -14,
  stairsZ: -17,
  terraceZ: -19,
  terraceY: 3,
  shrineFront: -24,
  shrineBack: -30,
} as const;

/** Where the cherry trees stand, for the petals they shed (block coordinates of each canopy). */
export const CANOPIES: [number, number, number][] = [];

/** Where the glowing things are, and how big a glow each gets. */
export interface Glow {
  x: number;
  y: number;
  z: number;
  size: number;
  color: string;
}

export function buildShrine(): { build: Build; glows: Glow[] } {
  const b = new Build();
  const glows: Glow[] = [];
  const random = seeded(4242);
  CANOPIES.length = 0;

  // ── The island: an oval, deepest in the middle, rising at the back ──
  const top = new Map<string, number>();
  const surface = (x: number, z: number) => top.get(`${x},${z}`);
  for (let x = -17; x <= 17; x += 1) {
    for (let z = -41; z <= 9; z += 1) {
      const dx = x / 14.5;
      const dz = (z + 15.5) / 23.5;
      const edge = Math.hypot(dx, dz) + (noise(x * 0.22, 0, z * 0.22, 3) - 0.5) * 0.28;
      if (edge > 1) continue;
      const depth = Math.round(Math.pow(1 - edge, 0.7) * 15 + noise(x * 0.35, 1, z * 0.35, 5) * 4) + 1;
      // A rise behind the shrine, and gentle swells at the sides.
      const back = Math.max(0, -z - 34) * 0.6 + Math.max(0, Math.abs(x) - 10) * 0.35 * Math.max(0, -z - 8) * 0.1;
      const swell = Math.max(0, edge - 0.55) * (noise(x * 0.3, 2, z * 0.3, 7) - 0.4) * 3;
      const height = Math.max(0, Math.round(back + swell));
      top.set(`${x},${z}`, height);
      for (let y = -depth; y <= height; y += 1) {
        const below = height - y;
        let id = "stone";
        if (below === 0) id = "grass_block";
        else if (below <= 2) id = y < -1 && noise(x, y, z, 8) > 0.6 ? "rooted_dirt" : "dirt";
        else if (y < -9) id = noise(x * 0.4, y * 0.6, z * 0.4, 9) > 0.55 ? "tuff" : "deepslate";
        else if (noise(x * 0.4, y * 0.4, z * 0.4, 11) > 0.62) id = "andesite";
        else if (noise(x * 0.5, y * 0.5, z * 0.5, 13) > 0.7) id = "cobblestone";
        b.set(x, y, z, id);
      }
      // Vines down the underside's rim.
      if (edge > 0.8 && random() < 0.4) {
        const facing: Facing = Math.abs(dx) > Math.abs(dz) ? (dx > 0 ? "west" : "east") : dz > 0 ? "north" : "south";
        for (let k = 1; k <= 1 + Math.floor(random() * 3); k += 1) b.fill(x, -depth - k, z, { id: "vine", facing });
      }
    }
  }
  // Ground cover: moss and coarse patches in the grass.
  for (const [key, height] of top) {
    const [x, z] = key.split(",").map(Number);
    const n = noise(x * 0.3, 4, z * 0.3, 17);
    if (n > 0.66) b.set(x, height, z, "moss_block");
    else if (n < 0.13) b.set(x, height, z, "coarse_dirt");
  }

  // ── The path from where you stand to the stairs: stepping stones in raked gravel ──
  for (let z = 4; z >= PLAN.stairsZ + 1; z -= 1) {
    for (let x = -2; x <= 2; x += 1) {
      if (surface(x, z) === undefined) continue;
      const edgeOfPath = Math.abs(x) === 2;
      b.set(x, 0, z, edgeOfPath ? (noise(x, 0, z, 19) > 0.5 ? "gravel" : "mossy_cobblestone") : "gravel");
    }
    // Stepping stones down the middle, every other block wide.
    if (z <= 2) b.set(0, 0, z, z % 2 === 0 ? "polished_andesite" : "smooth_stone");
    if (z % 3 === 0 && z <= 2) {
      b.set(-1, 0, z, "polished_andesite");
      b.set(1, 0, z, "polished_andesite");
    }
  }
  // Where you stand: a round of stone.
  for (let x = -2; x <= 2; x += 1)
    for (let z = -2; z <= 2; z += 1) {
      const r = Math.hypot(x, z);
      if (r <= 1.5) b.set(x, 0, z, "polished_andesite");
      else if (r <= 2.3) b.set(x, 0, z, (x + z) % 2 === 0 ? "stone_bricks" : "mossy_stone_bricks");
    }

  // ── The pond on the left, spilling off the edge as a waterfall ──
  const pond = (x: number, z: number) => Math.hypot((x + 7) / 2.8, (z - 1) / 2.2) + (noise(x * 0.6, 6, z * 0.6, 21) - 0.5) * 0.3;
  for (let x = -11; x <= -3; x += 1)
    for (let z = -3; z <= 5; z += 1) {
      const d = pond(x, z);
      if (d <= 1) {
        b.set(x, 0, z, "water");
        b.set(x, -1, z, d < 0.55 ? "water" : "gravel");
        b.set(x, -2, z, "gravel");
        if (random() < 0.16) b.set(x, 1, z, "lily_pad");
      } else if (d <= 1.35 && surface(x, z) !== undefined) {
        b.set(x, 0, z, random() < 0.5 ? "mossy_cobblestone" : "cobblestone");
        if (random() < 0.3) b.set(x, 1, z, random() < 0.5 ? "mossy_cobblestone" : "moss_carpet");
      }
    }
  // A channel west to the edge, and the fall down the island's side.
  let fallX = -11;
  for (let x = -10; x >= -16; x -= 1) {
    if (surface(x, 1) === undefined) {
      fallX = x;
      break;
    }
    b.set(x, 0, 1, "water");
    b.set(x, -1, 1, "gravel");
    b.set(x, 0, 0, "mossy_cobblestone");
    b.set(x, 0, 2, "mossy_cobblestone");
  }
  for (let y = 0; y >= -13; y -= 1) b.set(fallX, y, 1, { id: "water", falling: true });

  // ── The torii ──
  const tz = PLAN.toriiZ;
  for (const side of [-1, 1]) {
    const x = side * 4;
    b.set(x, 0, tz, "polished_andesite");
    b.set(x, 1, tz, "polished_blackstone");
    for (let y = 2; y <= 6; y += 1) b.set(x, y, tz, { id: "stripped_mangrove_log", axis: "y" });
  }
  // The tie beam through the pillars, and its ends.
  for (let x = -5; x <= 5; x += 1) if (Math.abs(x) !== 4) b.set(x, 4, tz, { id: "stripped_mangrove_log", axis: "x" });
  b.set(-6, 4, tz, stairs("mangrove_planks_stairs", "east", "top"));
  b.set(6, 4, tz, stairs("mangrove_planks_stairs", "west", "top"));
  // The plaque between the beams.
  b.set(0, 5, tz, "dark_oak_planks");
  // The top beams: vermilion, then black, sweeping up at the ends.
  for (let x = -6; x <= 6; x += 1) if (Math.abs(x) !== 4) b.set(x, 6, tz, "mangrove_planks");
  b.set(-7, 6, tz, stairs("mangrove_planks_stairs", "east", "top"));
  b.set(7, 6, tz, stairs("mangrove_planks_stairs", "west", "top"));
  for (let x = -7; x <= 7; x += 1) b.set(x, 7, tz, "polished_blackstone");
  b.set(-8, 7, tz, stairs("polished_blackstone_stairs", "east", "top"));
  b.set(8, 7, tz, stairs("polished_blackstone_stairs", "west", "top"));
  b.set(-7, 8, tz, slab("polished_blackstone_slab"));
  b.set(7, 8, tz, slab("polished_blackstone_slab"));
  b.set(-8, 8, tz, stairs("polished_blackstone_stairs", "west"));
  b.set(8, 8, tz, stairs("polished_blackstone_stairs", "east"));
  // A rope with paper streamers under the tie beam.
  for (let x = -3; x <= 3; x += 1) b.set(x, 3, tz, { id: "rope", axis: "x" });
  for (const x of [-2, 0, 2]) b.set(x, 2, tz, { id: "shide", facing: "south" });

  // ── The terrace and its stairs ──
  const ty = PLAN.terraceY;
  // A stone wall either side of the stairs; beyond it the ground banks up in grass.
  for (let x = -11; x <= 11; x += 1)
    for (let z = PLAN.terraceZ; z >= -42; z -= 1) {
      const h = surface(x, z);
      if (h === undefined) continue;
      const wall = Math.abs(x) <= 6;
      const bump = noise(x * 0.6, 7, z * 0.6, 27) > 0.62 ? 1 : 0;
      const bank = wall ? ty : Math.min(ty, 1 + PLAN.terraceZ - z + bump, ty + 8 - Math.abs(x) + bump);
      if (bank <= 0) continue;
      const rise = Math.max(h, bank);
      for (let y = 1; y <= rise; y += 1) {
        const face = wall && z === PLAN.terraceZ;
        let id = "dirt";
        if (face) id = y === rise ? "stone_bricks" : noise(x, y, z, 23) > 0.55 ? "mossy_stone_bricks" : noise(x, y, z, 24) > 0.85 ? "cracked_stone_bricks" : "stone_bricks";
        else if (y === rise) id = noise(x * 0.3, 4, z * 0.3, 17) > 0.66 ? "moss_block" : "grass_block";
        else if (noise(x * 0.7, y * 0.7, z * 0.7, 29) > 0.62) id = "andesite";
        b.set(x, y, z, id);
      }
      top.set(`${x},${z}`, rise);
      if (wall && z === PLAN.terraceZ && Math.abs(x) >= 4) b.set(x, rise + 1, z, noise(x, 9, z, 25) > 0.4 ? "moss_carpet" : "short_grass");
    }
  // Stairs up the middle, cheek walls either side.
  for (let k = 0; k < 3; k += 1) {
    const z = PLAN.stairsZ - k;
    const y = k + 1;
    for (let x = -2; x <= 2; x += 1) {
      for (let below = 1; below < y; below += 1) b.set(x, below, z, "stone_bricks");
      b.set(x, y, z, stairs(Math.abs(x) === 2 && k === 0 ? "mossy_stone_bricks_stairs" : "stone_bricks_stairs", "north"));
      for (let above = y + 1; above <= ty + 1; above += 1) b.set(x, above, z, null);
    }
    for (const side of [-3, 3]) {
      for (let below = 1; below <= y; below += 1) b.set(side, below, z, below === y ? "stone_bricks" : "mossy_stone_bricks");
      b.set(side, y + 1, z, "stone_brick_wall");
    }
  }
  // Clear the stairs' path onto the terrace, and the cheek walls' last posts carry lanterns.
  for (let x = -2; x <= 2; x += 1) b.set(x, ty + 1, PLAN.terraceZ, null);
  for (const side of [-3, 3]) {
    b.set(side, ty + 1, PLAN.terraceZ, "stone_brick_wall");
    b.set(side, ty + 2, PLAN.terraceZ, "lantern");
    glows.push({ x: side, y: ty + 2, z: PLAN.terraceZ, size: 60, color: "#ffb36b" });
  }
  // A paved way across the terrace to the shrine.
  for (let z = PLAN.terraceZ - 1; z >= PLAN.shrineFront + 1; z -= 1) for (let x = -1; x <= 1; x += 1) b.set(x, ty, z, x === 0 ? "polished_andesite" : "stone_bricks");

  // Flowering bushes at the foot of the wall and on the banks, and vines down the wall's face.
  for (const [x, z, h] of [
    [-6, PLAN.terraceZ + 1, 2],
    [6, PLAN.terraceZ + 1, 1],
    [-4, PLAN.terraceZ + 1, 1],
    [-8, PLAN.terraceZ - 1, 1],
    [9, PLAN.terraceZ - 2, 1],
    [8, PLAN.terraceZ, 1],
  ] as const) {
    const ground = top.get(`${x},${z}`) ?? 0;
    for (let y = 1; y <= h; y += 1) b.fill(x, ground + y, z, "azalea_leaves");
    if (h === 2) b.fill(x + 1, ground + 1, z, "azalea_leaves");
  }
  for (let x = -6; x <= 6; x += 1) {
    if (Math.abs(x) <= 3 || random() > 0.55) continue;
    const length = 1 + Math.floor(random() * 2);
    for (let k = 0; k < length; k += 1) b.fill(x, ty - k, PLAN.terraceZ + 1, { id: "vine", facing: "north" });
  }

  // ── Two little Wisp guardians at the foot of the stairs ──
  for (const side of [-1, 1]) {
    const x = side * 5;
    const z = PLAN.stairsZ - 1;
    b.set(x, 1, z, "polished_andesite");
    b.set(x, 2, z, "calcite");
    b.set(x, 3, z, "wisp_face");
  }

  // ── The shrine ──
  const front = PLAN.shrineFront;
  const back = PLAN.shrineBack;
  const floor = ty + 2;
  // Its stone base, and steps up the middle.
  for (let x = -6; x <= 6; x += 1) for (let z = front + 1; z >= back - 1; z -= 1) b.set(x, ty + 1, z, Math.abs(x) === 6 || z === front + 1 || z === back - 1 ? "stone_bricks" : "polished_andesite");
  for (let x = -1; x <= 1; x += 1) b.set(x, ty + 1, front + 2, stairs("polished_andesite_stairs", "north"));
  for (let x = -5; x <= 5; x += 1) for (let z = front; z >= back; z -= 1) b.set(x, floor, z, "dark_oak_planks");
  // The veranda's edge.
  for (let x = -5; x <= 5; x += 1) b.set(x, floor, front + 1, slab("dark_oak_planks_slab"));
  const wallTop = floor + 3;
  for (let x = -5; x <= 5; x += 1)
    for (let z = front - 1; z >= back; z -= 1) {
      const outer = Math.abs(x) === 5 || z === front - 1 || z === back;
      if (!outer) continue;
      for (let y = floor + 1; y <= wallTop; y += 1) {
        const post = (Math.abs(x) === 5 || Math.abs(x) === 2) && (z === front - 1 || z === back) || (Math.abs(x) === 5 && (z - back) % 3 === 0);
        if (post) b.set(x, y, z, { id: "stripped_dark_oak_log", axis: "y" });
        else if (y === wallTop) b.set(x, y, z, "dark_oak_planks");
        else if (z === back) b.set(x, y, z, "dark_oak_planks");
        else b.set(x, y, z, "shoji_lit");
      }
    }
  // Veranda posts out front.
  for (const x of [-5, -2, 2, 5]) for (let y = floor + 1; y <= wallTop; y += 1) b.set(x, y, front, { id: "stripped_dark_oak_log", axis: "y" });
  // A beam round the top.
  const beam = wallTop + 1;
  for (let x = -6; x <= 6; x += 1) {
    b.set(x, beam, front, { id: "stripped_dark_oak_log", axis: "x" });
    b.set(x, beam, back, { id: "stripped_dark_oak_log", axis: "x" });
  }
  for (let z = front - 1; z >= back + 1; z -= 1) {
    b.set(-6, beam, z, { id: "stripped_dark_oak_log", axis: "z" });
    b.set(6, beam, z, { id: "stripped_dark_oak_log", axis: "z" });
  }
  for (let x = -5; x <= 5; x += 1) for (let z = front - 1; z >= back + 1; z -= 1) b.set(x, beam, z, "dark_oak_planks");
  // The great rope between the middle posts, streamers hanging from it, and lanterns either side.
  for (let x = -1; x <= 1; x += 1) b.set(x, wallTop, front, { id: "rope", axis: "x" });
  for (const x of [-1, 1]) b.set(x, wallTop - 1, front, { id: "shide", facing: "south" });
  for (const side of [-1, 1]) {
    const x = side * 4;
    b.set(x, wallTop, front, "iron_chain");
    b.set(x, wallTop - 1, front, "paper_lantern");
    glows.push({ x, y: wallTop - 1, z: front, size: 70, color: "#ff8a5a" });
  }

  // The roof: curved tile eaves all round at the bottom, a gable above, a ridge with gold ends.
  const eaveFront = front + 2;
  const eaveBack = back - 2;
  const roofY = beam + 1;
  for (let i = 0; i < 6; i += 1) {
    const y = roofY + i;
    const z0 = eaveFront - i;
    const z1 = eaveBack + i;
    if (z0 < z1) break;
    const half = i < 2 ? 8 - i : 6;
    if (z0 === z1) {
      for (let x = -half; x <= half; x += 1) b.set(x, y, z0, slab("polished_blackstone_slab"));
      b.set(-half - 1, y, z0, "gold_block");
      b.set(half + 1, y, z0, "gold_block");
      break;
    }
    for (let x = -half; x <= half; x += 1) {
      b.set(x, y, z0, stairs("deepslate_tiles_stairs", "north"));
      b.set(x, y, z1, stairs("deepslate_tiles_stairs", "south"));
      for (let z = z0 - 1; z > z1; z -= 1) b.set(x, y, z, "deepslate_tiles");
    }
    if (i < 2) {
      for (let z = z0 - 1; z > z1; z -= 1) {
        b.set(-half, y, z, stairs("deepslate_tiles_stairs", "east"));
        b.set(half, y, z, stairs("deepslate_tiles_stairs", "west"));
      }
    } else {
      // The gable ends, white plaster framed in dark timber.
      for (let z = z0 - 1; z > z1; z -= 1) {
        b.set(-half, y, z, z === z0 - 1 || z === z1 + 1 ? "dark_oak_planks" : "calcite");
        b.set(half, y, z, z === z0 - 1 || z === z1 + 1 ? "dark_oak_planks" : "calcite");
      }
    }
    // The eaves sweep up at their corners.
    if (i === 0) {
      for (const sx of [-1, 1])
        for (const [zc, facing] of [
          [z0, "north"],
          [z1, "south"],
        ] as const) {
          b.set(sx * (half + 1), y + 1, zc + (facing === "north" ? 1 : -1), stairs("deepslate_tiles_stairs", facing));
          b.set(sx * (half + 1), y, zc + (facing === "north" ? 1 : -1), slab("polished_blackstone_slab", "top"));
        }
    }
  }
  // Under the eaves: dark timber, and lanterns hanging at the front corners.
  for (let x = -8; x <= 8; x += 1)
    for (let z = eaveFront; z >= eaveBack; z -= 1) {
      const inside = Math.abs(x) <= 6 && z <= front && z >= back;
      if (!inside && !b.get(x, beam, z)) b.set(x, beam, z, slab("dark_oak_planks_slab", "top"));
    }
  for (const side of [-1, 1]) {
    const x = side * 7;
    b.set(x, beam - 1, eaveFront, "iron_chain");
    b.set(x, beam - 2, eaveFront, { id: "lantern", hanging: true });
    glows.push({ x, y: beam - 2, z: eaveFront, size: 56, color: "#ffb36b" });
  }

  // ── Stone lanterns ──
  const toro = (x: number, y: number, z: number) => {
    b.set(x, y, z, "stone_brick_wall");
    b.set(x, y + 1, z, "stone_brick_wall");
    b.set(x, y + 2, z, "stone_lantern_light");
    b.set(x, y + 3, z, slab("smooth_stone_slab"));
    glows.push({ x, y: y + 2, z, size: 64, color: "#ffbf73" });
  };
  toro(-3, 1, -11);
  toro(3, 1, -11);
  toro(-7, 1, -1);
  toro(7, 1, -1);
  toro(-4, ty + 1, PLAN.terraceZ - 1);
  toro(4, ty + 1, PLAN.terraceZ - 1);

  // ── Cherry trees ──
  const cherry = (bx: number, by: number, bz: number, height: number, lean: [number, number], size: number, seed: number) => {
    const rng = seeded(seed);
    let x = bx;
    let z = bz;
    // Roots flaring at the foot.
    for (const [dx, dz, axis] of [
      [1, 0, "x"],
      [-1, 0, "x"],
      [0, 1, "z"],
      [0, -1, "z"],
    ] as const)
      if (rng() < 0.6) b.set(bx + dx, by, bz + dz, { id: "cherry_log", axis });
    for (let y = by; y <= by + height; y += 1) {
      b.set(x, y, z, { id: "cherry_log", axis: "y" });
      if (y - by === Math.floor(height * 0.45) || y - by === Math.floor(height * 0.75)) {
        x += lean[0];
        z += lean[1];
        b.set(x, y, z, { id: "cherry_log", axis: "y" });
      }
    }
    const crown: [number, number, number] = [x, by + height, z];
    // Branches out in a spread, each ending in a cloud of blossom.
    const branches = 4 + Math.floor(rng() * 2);
    const ends: [number, number, number, number][] = [[crown[0], crown[1] + 1, crown[2], size]];
    for (let k = 0; k < branches; k += 1) {
      const angle = (k / branches) * Math.PI * 2 + rng() * 0.8;
      const reach = 2 + Math.floor(rng() * 2) + (size > 4 ? 1 : 0);
      let px = crown[0];
      let pz = crown[2];
      let py = crown[1] - 1;
      for (let s = 1; s <= reach; s += 1) {
        const nx = Math.round(crown[0] + Math.cos(angle) * s);
        const nz = Math.round(crown[2] + Math.sin(angle) * s);
        if (s % 2 === 0) py += 1;
        const axis = Math.abs(nx - px) >= Math.abs(nz - pz) ? "x" : "z";
        b.set(nx, py, nz, { id: "cherry_log", axis });
        [px, pz] = [nx, nz];
      }
      ends.push([px, py + 1, pz, size * (0.6 + rng() * 0.2)]);
    }
    // Blossom in puffs round each branch end, flat-bottomed and domed, with gaps between.
    const puffs: [number, number, number, number][] = [];
    for (const [ex, ey, ez, radius] of ends) {
      puffs.push([ex, ey, ez, radius * 0.62]);
      for (let k = 0; k < 2; k += 1) puffs.push([ex + (rng() - 0.5) * radius, ey + (rng() - 0.3) * 1.5, ez + (rng() - 0.5) * radius, radius * (0.4 + rng() * 0.15)]);
    }
    for (const [px, py, pz, r] of puffs) {
      for (let y = Math.floor(py - r * 0.65); y <= Math.ceil(py + r * 0.7); y += 1)
        for (let lx = Math.floor(px - r - 1); lx <= Math.ceil(px + r + 1); lx += 1)
          for (let lz = Math.floor(pz - r - 1); lz <= Math.ceil(pz + r + 1); lz += 1) {
            const dy = y - py;
            const d = Math.hypot(lx - px, dy * (dy < 0 ? 1.7 : 1.35), lz - pz) + (noise(lx * 0.7, y * 0.7, lz * 0.7, seed) - 0.5) * 1.1;
            if (d > r) continue;
            if (d > r - 1.2 && noise(lx * 1.3, y * 1.3, lz * 1.3, seed + 7) > 0.72) continue;
            b.fill(lx, y, lz, "cherry_leaves");
          }
    }
    // Blossom trailing down from the canopy's underside, lanterns hung from the boughs, and petals
    // on the ground beneath.
    const reach = size + 3;
    let lanterns = 0;
    for (let lx = crown[0] - reach; lx <= crown[0] + reach; lx += 1)
      for (let lz = crown[2] - reach; lz <= crown[2] + reach; lz += 1) {
        let lowest: number | null = null;
        for (let y = crown[1] + 6; y >= crown[1] - 4; y -= 1) if (b.get(lx, y, lz)?.id === "cherry_leaves") lowest = y;
        const out = Math.hypot(lx - crown[0], lz - crown[2]);
        if (lowest !== null && !b.get(lx, lowest - 1, lz)) {
          if (out > size * 0.55 && rng() < 0.42) {
            const drop = 1 + Math.floor(rng() * 3);
            for (let k = 1; k <= drop; k += 1) b.fill(lx, lowest - k, lz, "cherry_leaves");
          } else if (lanterns < 2 && out > 1.5 && out < size * 0.6 && rng() < 0.12 && !b.get(lx, lowest - 2, lz) && !b.get(lx, lowest - 3, lz)) {
            b.set(lx, lowest - 1, lz, "iron_chain");
            b.set(lx, lowest - 2, lz, { id: "lantern", hanging: true });
            glows.push({ x: lx, y: lowest - 2, z: lz, size: 46, color: "#ffb36b" });
            lanterns += 1;
          }
        }
        const ground = surface(lx, lz);
        if (ground !== undefined && out < reach && rng() < 0.5) {
          const on = b.get(lx, ground, lz)?.id;
          if (on === "grass_block" || on === "moss_block" || on === "coarse_dirt" || on === "gravel") b.fill(lx, ground + 1, lz, "pink_petals");
        }
      }
    CANOPIES.push(crown);
  };
  cherry(-9, 1, -7, 6, [-1, 0], 4.6, 61);
  cherry(10, 1, -10, 7, [1, -1], 5, 62);
  cherry(-9, ty + 1, -34, 6, [0, -1], 4, 63);
  cherry(10, ty + 1, -35, 6, [1, 0], 4.2, 64);

  // ── Rocks, grass and flowers on open ground ──
  const boulders: [number, number, number][] = [
    [-12, -13, 2],
    [12, -3, 2],
    [-5, 6, 1],
    [6, 5, 1],
    [12, -24, 2],
    [-12, -26, 2],
  ];
  for (const [rx, rz, r] of boulders) {
    const ground = surface(rx, rz);
    if (ground === undefined) continue;
    for (let x = rx - r; x <= rx + r; x += 1)
      for (let z = rz - r; z <= rz + r; z += 1)
        for (let y = ground + 1; y <= ground + r; y += 1) {
          const d = Math.hypot(x - rx, (y - ground) * 1.4, z - rz) + (noise(x, y, z, 31) - 0.5) * 0.8;
          if (d > r) continue;
          const id = noise(x * 0.8, y, z * 0.8, 33) > 0.55 ? "mossy_cobblestone" : y === ground + 1 ? "andesite" : noise(x, y, z, 34) > 0.5 ? "stone" : "tuff";
          b.set(x, y, z, id);
        }
  }
  for (const [key, height] of top) {
    const [x, z] = key.split(",").map(Number);
    const on = b.get(x, height, z)?.id;
    if ((on !== "grass_block" && on !== "moss_block") || b.get(x, height + 1, z)) continue;
    // Keep the ring round the player clear, so the camera can circle.
    const r = Math.hypot(x, z);
    if (r < 2.6) continue;
    const roll = random();
    const id = roll < 0.3 ? "short_grass" : roll < 0.38 ? "fern" : roll < 0.43 ? "lily_of_the_valley" : roll < 0.46 ? "red_tulip" : null;
    if (id) b.set(x, height + 1, z, id);
  }

  return { build: b, glows };
}

/** A small floating islet far off, with a cherry tree or a little torii. */
export function buildIslet(ox: number, oy: number, oz: number, size: number, seed: number, kind: "tree" | "torii"): Build {
  const b = new Build();
  const rng = seeded(seed);
  for (let x = -size; x <= size; x += 1)
    for (let z = -size; z <= size; z += 1) {
      const edge = Math.hypot(x, z) / size + (noise(x * 0.5 + seed, 0, z * 0.5, seed) - 0.5) * 0.3;
      if (edge > 1) continue;
      const depth = Math.round(Math.pow(1 - edge, 0.7) * size * 1.6) + 1;
      for (let y = -depth; y <= 0; y += 1) b.set(ox + x, oy + y, oz + z, y === 0 ? "grass_block" : y > -2 ? "dirt" : y < -4 ? "deepslate" : "stone");
    }
  if (kind === "torii") {
    for (const side of [-1, 1]) for (let y = 1; y <= 3; y += 1) b.set(ox + side * 1, oy + y, oz, { id: "stripped_mangrove_log", axis: "y" });
    for (let x = -2; x <= 2; x += 1) b.set(ox + x, oy + 4, oz, "polished_blackstone");
    b.set(ox, oy + 3, oz, { id: "stripped_mangrove_log", axis: "x" });
  } else {
    for (let y = 1; y <= 3; y += 1) b.set(ox, oy + y, oz, { id: "cherry_log", axis: "y" });
    for (let x = -2; x <= 2; x += 1)
      for (let z = -2; z <= 2; z += 1)
        for (let y = 3; y <= 5; y += 1) if (Math.hypot(x, (y - 4) * 1.8, z) < 2.4 + rng() * 0.4) b.fill(ox + x, oy + y, oz + z, "cherry_leaves");
  }
  return b;
}

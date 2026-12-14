// Blocks the way the game has them: full cubes, slabs, stairs that turn their own corners, walls and
// fences that join their neighbours, lanterns, chains, trapdoors, carpets, plants, leaves and water,
// each named after the Minecraft block it stands for (so a build can be placed in the game too).
//
// Meshing works like the game's: only faces that can be seen, corner shading where blocks crowd
// together, and light worked out once, block by block. Sky light falls from above and fades under
// roofs and canopies; lanterns give off block light that spreads and dims one level a block. Both
// are baked into the vertex colours, so the stage costs nothing to light while it runs.

import { BufferGeometry, Float32BufferAttribute, Group, Mesh, type Material } from "three";
import { BLOCK, GROUND } from "./voxel";

// ── States ──

export type Facing = "north" | "south" | "east" | "west";
export type Axis = "x" | "y" | "z";

export interface BlockState {
  id: string;
  /** Stairs: the side the tall part is on. Trapdoors (open): the side they lie against. */
  facing?: Facing;
  /** Stairs and slabs: upside down, or the top half. Trapdoors (closed): at the top. */
  half?: "bottom" | "top";
  /** Logs and rope: the way they run. */
  axis?: Axis;
  open?: boolean;
  hanging?: boolean;
  /** Water falling (shows the flowing picture). */
  falling?: boolean;
}

/** How each kind of block is drawn: its texture layer. */
export type Layer = "solid" | "leaves" | "plant" | "glow" | "water";

type Shape = "cube" | "log" | "slab" | "stairs" | "wall" | "fence" | "lantern" | "chain" | "trapdoor" | "carpet" | "cross" | "flat" | "water" | "rope" | "hang";

interface BlockDef {
  shape: Shape;
  /** Texture names: every face, or top, bottom and sides (logs: end and side). */
  all?: string;
  top?: string;
  bottom?: string;
  side?: string;
  /** The south face (towards the camera), if it differs from the other sides. */
  south?: string;
  layer?: Layer;
  /** Light it gives off, 0 to 15. */
  light?: number;
  /** The Minecraft block it stands for. */
  mc: string;
}

const cube = (texture: string, mc: string, extra: Partial<BlockDef> = {}): BlockDef => ({ shape: "cube", all: texture, mc, ...extra });
/** A block with its slab and stairs, named as the game names them: `stone_bricks` makes
 *  `stone_brick_slab`, `dark_oak_planks` makes `dark_oak_slab`. */
const family = (name: string, texture: string, mc: string) => {
  const base = mc.replace(/_planks$/, "").replace(/s$/, "");
  return {
    [name]: cube(texture, `${mc}`),
    [`${name}_slab`]: { shape: "slab", all: texture, mc: `${base}_slab` } as BlockDef,
    [`${name}_stairs`]: { shape: "stairs", all: texture, mc: `${base}_stairs` } as BlockDef,
  };
};

/** Every block the stage builds with. */
export const BLOCKS: Record<string, BlockDef> = {
  grass_block: { shape: "cube", top: "grassTop", bottom: "dirt", side: "grassSide", mc: "grass_block" },
  dirt: cube("dirt", "dirt"),
  coarse_dirt: cube("coarseDirt", "coarse_dirt"),
  dirt_path: { shape: "cube", top: "dirtPath", bottom: "dirt", side: "dirtPathSide", mc: "dirt_path" },
  rooted_dirt: cube("rootedDirt", "rooted_dirt"),
  moss_block: cube("moss", "moss_block"),
  moss_carpet: { shape: "carpet", all: "moss", mc: "moss_carpet" },
  gravel: cube("gravel", "gravel"),
  stone: cube("stone", "stone"),
  andesite: cube("andesite", "andesite"),
  tuff: cube("tuff", "tuff"),
  deepslate: cube("deepslate", "deepslate"),
  calcite: cube("calcite", "calcite"),
  wisp_face: { shape: "cube", all: "calcite", south: "wispFace", mc: "carved_pumpkin" },
  cobblestone: cube("cobblestone", "cobblestone"),
  mossy_cobblestone: cube("mossyCobblestone", "mossy_cobblestone"),
  ...family("stone_bricks", "stoneBricks", "stone_bricks"),
  ...family("mossy_stone_bricks", "mossyStoneBricks", "mossy_stone_bricks"),
  cracked_stone_bricks: cube("crackedStoneBricks", "cracked_stone_bricks"),
  stone_brick_wall: { shape: "wall", all: "stoneBricks", mc: "stone_brick_wall" },
  mossy_stone_brick_wall: { shape: "wall", all: "mossyStoneBricks", mc: "mossy_stone_brick_wall" },
  smooth_stone: { shape: "cube", top: "smoothStone", bottom: "smoothStone", side: "smoothStoneSide", mc: "smooth_stone" },
  smooth_stone_slab: { shape: "slab", top: "smoothStone", bottom: "smoothStone", side: "smoothStoneSide", mc: "smooth_stone_slab" },
  polished_andesite: cube("polishedAndesite", "polished_andesite"),
  polished_andesite_slab: { shape: "slab", all: "polishedAndesite", mc: "polished_andesite_slab" },
  polished_andesite_stairs: { shape: "stairs", all: "polishedAndesite", mc: "polished_andesite_stairs" },
  ...family("deepslate_tiles", "roofTiles", "deepslate_tiles"),
  ...family("polished_blackstone", "blackLacquer", "polished_blackstone"),
  // The shrine's lacquered vermilion wood (mangrove in the game) and its dark timber (dark oak).
  ...family("mangrove_planks", "lacquer", "mangrove_planks"),
  stripped_mangrove_log: { shape: "log", side: "lacquerLog", top: "lacquerLogTop", mc: "stripped_mangrove_log" },
  mangrove_fence: { shape: "fence", all: "lacquer", mc: "mangrove_fence" },
  ...family("dark_oak_planks", "darkPlanks", "dark_oak_planks"),
  dark_oak_log: { shape: "log", side: "darkLog", top: "darkLogTop", mc: "dark_oak_log" },
  stripped_dark_oak_log: { shape: "log", side: "darkStripped", top: "darkStrippedTop", mc: "stripped_dark_oak_log" },
  dark_oak_fence: { shape: "fence", all: "darkPlanks", mc: "dark_oak_fence" },
  dark_oak_trapdoor: { shape: "trapdoor", all: "darkTrapdoor", mc: "dark_oak_trapdoor" },
  cherry_log: { shape: "log", side: "cherryLog", top: "cherryLogTop", mc: "cherry_log" },
  cherry_leaves: { shape: "cube", all: "cherryLeaves", layer: "leaves", mc: "cherry_leaves" },
  azalea_leaves: { shape: "cube", all: "azaleaLeaves", layer: "leaves", mc: "flowering_azalea_leaves" },
  pink_petals: { shape: "flat", all: "pinkPetals", layer: "plant", mc: "pink_petals" },
  gold_block: cube("gold", "gold_block"),
  white_wool: cube("whiteWool", "white_wool"),
  // Paper screens: plain, and lit from inside.
  shoji: cube("shoji", "birch_trapdoor"),
  shoji_lit: cube("shojiLit", "pearlescent_froglight", { layer: "glow", light: 13 }),
  lantern: { shape: "lantern", all: "lantern", layer: "glow", light: 15, mc: "lantern" },
  iron_chain: { shape: "chain", all: "chain", layer: "plant", mc: "iron_chain" },
  paper_lantern: cube("paperLantern", "shroomlight", { layer: "glow", light: 15 }),
  stone_lantern_light: cube("toroLight", "ochre_froglight", { layer: "glow", light: 14 }),
  rope: { shape: "rope", all: "rope", mc: "hay_block" },
  shide: { shape: "hang", all: "shide", layer: "plant", mc: "white_banner" },
  water: { shape: "water", all: "water", layer: "water", mc: "water" },
  lily_pad: { shape: "flat", all: "lilyPad", layer: "plant", mc: "lily_pad" },
  short_grass: { shape: "cross", all: "shortGrass", layer: "plant", mc: "short_grass" },
  fern: { shape: "cross", all: "fern", layer: "plant", mc: "fern" },
  lily_of_the_valley: { shape: "cross", all: "moonBlossom", layer: "plant", mc: "lily_of_the_valley" },
  red_tulip: { shape: "cross", all: "emberFlower", layer: "plant", mc: "red_tulip" },
  vine: { shape: "hang", all: "vines", layer: "plant", mc: "vine" },
};

/** The block's picture on a face (0..5: +x, -x, +y, -y, +z, -z). */
function textureFor(def: BlockDef, face: number): string {
  if (face === 2) return def.top ?? def.all ?? def.side ?? "";
  if (face === 3) return def.bottom ?? def.all ?? def.side ?? "";
  if (face === 4 && def.south) return def.south;
  return def.side ?? def.all ?? def.top ?? "";
}

// ── A build ──

const pack = (x: number, y: number, z: number) => ((x + 512) * 1024 + (y + 512)) * 1024 + (z + 512);
type Triple = [number, number, number];

const DIRS: Record<Facing, [number, number]> = { north: [0, -1], south: [0, 1], east: [1, 0], west: [-1, 0] };
const LEFT: Record<Facing, Facing> = { north: "west", west: "south", south: "east", east: "north" };
const OPPOSITE: Record<Facing, Facing> = { north: "south", south: "north", east: "west", west: "east" };

/** Blocks by position: x east, y up (0 is the layer the player stands on), z south. */
export class Build {
  readonly cells = new Map<number, BlockState>();
  private readonly where = new Map<number, Triple>();

  set(x: number, y: number, z: number, block: string | BlockState | null) {
    const key = pack(x, y, z);
    if (block === null) {
      this.cells.delete(key);
      this.where.delete(key);
      return;
    }
    const state = typeof block === "string" ? { id: block } : block;
    if (!BLOCKS[state.id]) throw new Error(`No block called ${state.id}`);
    this.cells.set(key, state);
    this.where.set(key, [x, y, z]);
  }

  get(x: number, y: number, z: number): BlockState | undefined {
    return this.cells.get(pack(x, y, z));
  }

  /** Only where there's air. */
  fill(x: number, y: number, z: number, block: string | BlockState) {
    if (!this.cells.has(pack(x, y, z))) this.set(x, y, z, block);
  }

  /** Every block in a box, corners included. */
  box(x0: number, y0: number, z0: number, x1: number, y1: number, z1: number, block: string | BlockState | null) {
    for (let x = Math.min(x0, x1); x <= Math.max(x0, x1); x += 1)
      for (let y = Math.min(y0, y1); y <= Math.max(y0, y1); y += 1) for (let z = Math.min(z0, z1); z <= Math.max(z0, z1); z += 1) this.set(x, y, z, block);
  }

  *entries(): Generator<[Triple, BlockState]> {
    for (const [key, state] of this.cells) yield [this.where.get(key) as Triple, state];
  }

  /** The build as Minecraft commands, relative to where they're run from. */
  toCommands(): string[] {
    const lines: string[] = [];
    for (const [[x, y, z], state] of this.entries()) {
      const def = BLOCKS[state.id];
      const props: string[] = [];
      if (def.shape === "stairs") props.push(`facing=${state.facing ?? "north"}`, `half=${state.half ?? "bottom"}`);
      if (def.shape === "slab") props.push(`type=${state.half ?? "bottom"}`);
      if (def.shape === "log" || def.shape === "rope") props.push(`axis=${state.axis ?? "y"}`);
      if (def.shape === "trapdoor") props.push(`facing=${state.facing ?? "north"}`, `half=${state.half ?? "bottom"}`, `open=${Boolean(state.open)}`);
      if (def.shape === "lantern") props.push(`hanging=${Boolean(state.hanging)}`);
      if (def.layer === "leaves") props.push("persistent=true");
      if (def.mc === "carved_pumpkin") props.push("facing=south");
      if (def.mc === "vine") props.push(`${state.facing ?? "north"}=true`);
      if (def.mc === "pink_petals") props.push(`flower_amount=${1 + ((x * 7 + z * 13) & 3)}`);
      // In the game the pond's outflow pours off the edge by itself.
      if (state.falling) continue;
      lines.push(`setblock ~${x} ~${y} ~${z} minecraft:${def.mc}${props.length ? `[${props.join(",")}]` : ""}`);
    }
    return lines;
  }
}

// ── Shapes ──

interface Box {
  from: Triple;
  to: Triple;
}

const opaqueDef = (def: BlockDef | undefined) => !!def && (def.shape === "cube" || def.shape === "log") && (def.layer ?? "solid") !== "leaves";

function stairsShape(build: Build, x: number, y: number, z: number, state: BlockState): "straight" | "outer_left" | "outer_right" | "inner_left" | "inner_right" {
  const facing = state.facing ?? "north";
  const half = state.half ?? "bottom";
  const isStairs = (s: BlockState | undefined): s is BlockState => !!s && BLOCKS[s.id].shape === "stairs";
  const near = (dir: Facing) => {
    const [dx, dz] = DIRS[dir];
    return build.get(x + dx, y, z + dz);
  };
  const canTake = (dir: Facing) => {
    const other = near(dir);
    return !isStairs(other) || other.facing !== facing || (other.half ?? "bottom") !== half;
  };
  const front = near(facing);
  if (isStairs(front) && (front.half ?? "bottom") === half) {
    const turn = front.facing ?? "north";
    const sameAxis = DIRS[turn][0] === 0 === (DIRS[facing][0] === 0);
    if (!sameAxis && canTake(OPPOSITE[turn])) return turn === LEFT[facing] ? "outer_left" : "outer_right";
  }
  const back = near(OPPOSITE[facing]);
  if (isStairs(back) && (back.half ?? "bottom") === half) {
    const turn = back.facing ?? "north";
    const sameAxis = DIRS[turn][0] === 0 === (DIRS[facing][0] === 0);
    if (!sameAxis && canTake(turn)) return turn === LEFT[facing] ? "inner_left" : "inner_right";
  }
  return "straight";
}

/** Whether a quarter (qx, qz: 0 is the west/north half) is on a side. */
const onSide = (qx: number, qz: number, dir: Facing) => {
  const [dx, dz] = DIRS[dir];
  return dx !== 0 ? qx === (dx > 0 ? 1 : 0) : qz === (dz > 0 ? 1 : 0);
};

function connects(build: Build, x: number, y: number, z: number, dir: Facing, kinds: Shape[]) {
  const [dx, dz] = DIRS[dir];
  const other = build.get(x + dx, y, z + dz);
  if (!other) return false;
  const def = BLOCKS[other.id];
  return kinds.includes(def.shape) || opaqueDef(def);
}

/** The boxes a block is made of, in texels (0..16) inside its cell. */
function boxesOf(build: Build, x: number, y: number, z: number, state: BlockState, def: BlockDef): Box[] {
  switch (def.shape) {
    case "slab":
      return state.half === "top" ? [{ from: [0, 8, 0], to: [16, 16, 16] }] : [{ from: [0, 0, 0], to: [16, 8, 16] }];
    case "stairs": {
      const top = state.half === "top";
      const facing = state.facing ?? "north";
      const shape = stairsShape(build, x, y, z, state);
      const boxes: Box[] = [top ? { from: [0, 8, 0], to: [16, 16, 16] } : { from: [0, 0, 0], to: [16, 8, 16] }];
      const [y0, y1] = top ? [0, 8] : [8, 16];
      const has = (qx: number, qz: number) => {
        const front = onSide(qx, qz, facing);
        const left = onSide(qx, qz, LEFT[facing]);
        if (shape === "straight") return front;
        if (shape === "outer_left") return front && left;
        if (shape === "outer_right") return front && !left;
        if (shape === "inner_left") return front || left;
        return front || !left;
      };
      const rows = [0, 1].map((qz) => [has(0, qz), has(1, qz)]);
      if (rows.every(([a, b]) => a && b)) boxes.push({ from: [0, y0, 0], to: [16, y1, 16] });
      else if (rows[0][0] && rows[1][0] && !rows[0][1] && !rows[1][1]) boxes.push({ from: [0, y0, 0], to: [8, y1, 16] });
      else if (rows[0][1] && rows[1][1] && !rows[0][0] && !rows[1][0]) boxes.push({ from: [8, y0, 0], to: [16, y1, 16] });
      else
        rows.forEach(([west, east], qz) => {
          const [z0, z1] = qz === 0 ? [0, 8] : [8, 16];
          if (west && east) boxes.push({ from: [0, y0, z0], to: [16, y1, z1] });
          else if (west) boxes.push({ from: [0, y0, z0], to: [8, y1, z1] });
          else if (east) boxes.push({ from: [8, y0, z0], to: [16, y1, z1] });
        });
      return boxes;
    }
    case "wall": {
      const arms = (Object.keys(DIRS) as Facing[]).filter((dir) => connects(build, x, y, z, dir, ["wall"]));
      const above = build.get(x, y + 1, z);
      const tall = !!above;
      const straight = arms.length === 2 && (arms.join() === "north,south" || arms.join() === "east,west");
      const boxes: Box[] = straight && !above ? [] : [{ from: [4, 0, 4], to: [12, 16, 12] }];
      const h = tall ? 16 : 14;
      for (const arm of arms) {
        if (arm === "north") boxes.push({ from: [5, 0, 0], to: [11, h, 8] });
        if (arm === "south") boxes.push({ from: [5, 0, 8], to: [11, h, 16] });
        if (arm === "west") boxes.push({ from: [0, 0, 5], to: [8, h, 11] });
        if (arm === "east") boxes.push({ from: [8, 0, 5], to: [16, h, 11] });
      }
      return boxes;
    }
    case "fence": {
      const boxes: Box[] = [{ from: [6, 0, 6], to: [10, 16, 10] }];
      for (const dir of Object.keys(DIRS) as Facing[]) {
        if (!connects(build, x, y, z, dir, ["fence"])) continue;
        for (const [r0, r1] of [
          [6, 9],
          [12, 15],
        ]) {
          if (dir === "north") boxes.push({ from: [7, r0, 0], to: [9, r1, 6] });
          if (dir === "south") boxes.push({ from: [7, r0, 10], to: [9, r1, 16] });
          if (dir === "west") boxes.push({ from: [0, r0, 7], to: [6, r1, 9] });
          if (dir === "east") boxes.push({ from: [10, r0, 7], to: [16, r1, 9] });
        }
      }
      return boxes;
    }
    case "lantern":
      return state.hanging
        ? [
            { from: [5, 1, 5], to: [11, 8, 11] },
            { from: [6, 8, 6], to: [10, 10, 10] },
          ]
        : [
            { from: [5, 0, 5], to: [11, 7, 11] },
            { from: [6, 7, 6], to: [10, 9, 10] },
          ];
    case "trapdoor": {
      if (!state.open) return state.half === "top" ? [{ from: [0, 13, 0], to: [16, 16, 16] }] : [{ from: [0, 0, 0], to: [16, 3, 16] }];
      const side = state.facing ?? "north";
      if (side === "north") return [{ from: [0, 0, 0], to: [16, 16, 3] }];
      if (side === "south") return [{ from: [0, 0, 13], to: [16, 16, 16] }];
      if (side === "west") return [{ from: [0, 0, 0], to: [3, 16, 16] }];
      return [{ from: [13, 0, 0], to: [16, 16, 16] }];
    }
    case "carpet":
      return [{ from: [0, 0, 0], to: [16, 1, 16] }];
    case "rope":
      return state.axis === "z" ? [{ from: [5, 8, 0], to: [11, 14, 16] }] : [{ from: [0, 8, 5], to: [16, 14, 11] }];
    default:
      return [{ from: [0, 0, 0], to: [16, 16, 16] }];
  }
}

// ── Light ──

/** Light falling and spreading through a build: sky light and block light, 0 to 15, per cell. */
class Light {
  readonly min: Triple;
  readonly size: Triple;
  readonly sky: Uint8Array;
  readonly block: Uint8Array;
  private readonly solid: Uint8Array;

  constructor(build: Build) {
    const lo: Triple = [Infinity, Infinity, Infinity];
    const hi: Triple = [-Infinity, -Infinity, -Infinity];
    for (const [p] of build.entries()) for (let a = 0; a < 3; a += 1) [lo[a], hi[a]] = [Math.min(lo[a], p[a]), Math.max(hi[a], p[a])];
    this.min = [lo[0] - 2, lo[1] - 2, lo[2] - 2];
    this.size = [hi[0] - lo[0] + 5, hi[1] - lo[1] + 5, hi[2] - lo[2] + 5];
    const count = this.size[0] * this.size[1] * this.size[2];
    this.sky = new Uint8Array(count);
    this.block = new Uint8Array(count);
    this.solid = new Uint8Array(count);
    const leaves = new Uint8Array(count);
    const queue: number[] = [];
    for (const [[x, y, z], state] of build.entries()) {
      const def = BLOCKS[state.id];
      const i = this.index(x, y, z);
      if (opaqueDef(def)) this.solid[i] = 1;
      if (def.layer === "leaves" || def.shape === "water") leaves[i] = 1;
      if (def.light) {
        this.block[i] = def.light;
        queue.push(i);
      }
    }
    this.spread(this.block, queue);
    // Sky light: straight down from the top, a level lost in each leaf; then out sideways.
    const [sx, sy, sz] = this.size;
    for (let x = 0; x < sx; x += 1)
      for (let z = 0; z < sz; z += 1) {
        let level = 15;
        for (let y = sy - 1; y >= 0 && level > 0; y -= 1) {
          const i = (x * sy + y) * sz + z;
          if (this.solid[i]) break;
          if (leaves[i]) level -= 2;
          this.sky[i] = Math.max(0, level);
          queue.push(i);
        }
      }
    this.spread(this.sky, queue);
  }

  index(x: number, y: number, z: number) {
    const [ox, oy, oz] = this.min;
    return ((x - ox) * this.size[1] + (y - oy)) * this.size[2] + (z - oz);
  }

  inside(x: number, y: number, z: number) {
    const [ox, oy, oz] = this.min;
    return x >= ox && y >= oy && z >= oz && x < ox + this.size[0] && y < oy + this.size[1] && z < oz + this.size[2];
  }

  private spread(levels: Uint8Array, queue: number[]) {
    const [sx, sy, sz] = this.size;
    const steps = [sy * sz, -sy * sz, sz, -sz, 1, -1];
    let head = 0;
    while (head < queue.length) {
      const i = queue[head++];
      const next = levels[i] - 1;
      if (next <= 0) continue;
      const x = Math.floor(i / (sy * sz));
      const y = Math.floor(i / sz) % sy;
      const z = i % sz;
      for (let d = 0; d < 6; d += 1) {
        if ((d === 0 && x === sx - 1) || (d === 1 && x === 0) || (d === 2 && y === sy - 1) || (d === 3 && y === 0) || (d === 4 && z === sz - 1) || (d === 5 && z === 0)) continue;
        const j = i + steps[d];
        if (this.solid[j] || levels[j] >= next) continue;
        levels[j] = next;
        queue.push(j);
      }
    }
    queue.length = 0;
  }

  /** Sky and block light in a cell: open sky outside the build. */
  at(x: number, y: number, z: number): [number, number, boolean] {
    if (!this.inside(x, y, z)) return [15, 0, false];
    const i = this.index(x, y, z);
    return [this.sky[i], this.block[i], this.solid[i] === 1];
  }
}

// ── Meshing ──

/** The six faces in BoxGeometry's order: +x, -x, +y, -y, +z, -z; corners anticlockwise from outside. */
const FACES: { normal: Triple; corners: Triple[] }[] = [
  { normal: [1, 0, 0], corners: [[1, 0, 1], [1, 0, 0], [1, 1, 0], [1, 1, 1]] },
  { normal: [-1, 0, 0], corners: [[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]] },
  { normal: [0, 1, 0], corners: [[0, 1, 1], [1, 1, 1], [1, 1, 0], [0, 1, 0]] },
  { normal: [0, -1, 0], corners: [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]] },
  { normal: [0, 0, 1], corners: [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]] },
  { normal: [0, 0, -1], corners: [[1, 0, 0], [0, 0, 0], [0, 1, 0], [1, 1, 0]] },
];
/** The game's face shading: tops brightest, then north and south, east and west, then undersides. */
const FACE_SHADE = [0.62, 0.62, 1, 0.5, 0.8, 0.8];
/** Corner shading with 0 to 3 blocks crowding a corner. */
const AO = [1, 0.78, 0.62, 0.48];

/** A face's picture coordinates at a point (texels), so part-blocks show part of the picture. */
function uvAt(face: number, p: Triple): [number, number] {
  const [x, y, z] = p;
  switch (face) {
    case 0:
      return [16 - z, y];
    case 1:
      return [z, y];
    case 2:
      return [x, 16 - z];
    case 3:
      return [x, z];
    case 4:
      return [x, y];
    default:
      return [16 - x, y];
  }
}

export interface Lighting {
  /** Moonlight's colour at full sky light. */
  sky: Triple;
  /** Lantern light's colour at full block light. */
  warm: Triple;
  /** Light everything gets, however enclosed. */
  ambient: Triple;
}

/** How bright a light level looks: dim levels fall away fast, the way the game's do. */
const brightness = (level: number) => {
  const f = level / 15;
  return f / (3.2 - 2.2 * f);
};
/** Lantern light falls away a little slower, so lanterns throw a pool rather than a dot. */
const glowBrightness = (level: number) => {
  const f = level / 15;
  return f / (2.6 - 1.6 * f);
};

interface Bucket {
  key: string;
  position: number[];
  uv: number[];
  color: number[];
  index: number[];
}

/**
 * Meshes a build into `parent`: one mesh per layer and texture, made with `material(layer, texture)`.
 * Returns how many faces it drew.
 */
export function meshBuild(build: Build, parent: Group, material: (layer: Layer, texture: string) => Material, lighting: Lighting): number {
  const light = new Light(build);
  const buckets = new Map<string, Bucket>();
  const bucket = (layer: Layer, texture: string) => {
    const key = `${layer}|${texture}`;
    let found = buckets.get(key);
    if (!found) buckets.set(key, (found = { key, position: [], uv: [], color: [], index: [] }));
    return found;
  };
  const defAt = (x: number, y: number, z: number) => {
    const state = build.get(x, y, z);
    return state ? BLOCKS[state.id] : undefined;
  };
  const occludes = (x: number, y: number, z: number) => {
    const def = defAt(x, y, z);
    return !!def && (opaqueDef(def) || def.layer === "leaves");
  };
  const tint = (sky: number, block: number, shade: number, ao: number, lift = 0): Triple => {
    const s = brightness(sky) * shade * ao;
    const b = glowBrightness(block) * (0.55 + 0.45 * shade) * (0.4 + 0.6 * ao);
    // Worked out as the eye sees it: the stage draws colours straight to the screen. `lift` is
    // moonlight that reaches in anyway, so a canopy's underside isn't a black mass.
    return [0, 1, 2].map((c) => lighting.sky[c] * (s + lift * (0.5 + 0.5 * shade)) + lighting.warm[c] * b + lighting.ambient[c] * ao * shade) as Triple;
  };
  /** Light at a cell, for things lit as a whole (plants). */
  const cellTint = (x: number, y: number, z: number, shade = 1): Triple => {
    const [sky, block] = light.at(x, y, z);
    return tint(sky, block, shade, 1);
  };
  let faces = 0;

  for (const [[x, y, z], state] of build.entries()) {
    const def = BLOCKS[state.id];
    const layer = def.layer ?? "solid";
    const [cx, cy, cz] = [x * BLOCK - BLOCK / 2, GROUND - BLOCK + y * BLOCK, z * BLOCK - BLOCK / 2];
    const world = (p: Triple): Triple => [cx + p[0], cy + p[1], cz + p[2]];

    // Plants, petals, chains and hanging things: flat pictures lit by their own cell.
    if (def.shape === "cross" || def.shape === "chain" || def.shape === "flat" || def.shape === "hang") {
      const target = bucket(layer, textureFor(def, 4));
      const color = cellTint(x, y, z);
      const quads: Triple[][] = [];
      if (def.shape === "cross" || def.shape === "chain") {
        const w = def.shape === "chain" ? 1.5 : 7.2;
        quads.push(
          [[8 - w, 0, 8 - w], [8 + w, 0, 8 + w], [8 + w, 16, 8 + w], [8 - w, 16, 8 - w]],
          [[8 - w, 0, 8 + w], [8 + w, 0, 8 - w], [8 + w, 16, 8 - w], [8 - w, 16, 8 + w]],
        );
      } else if (def.shape === "flat") {
        const h = state.id === "lily_pad" ? 0.4 : 0.3;
        quads.push([[0, h, 16], [16, h, 16], [16, h, 0], [0, h, 0]]);
      } else {
        const z0 = state.facing === "north" ? 15 : state.facing === "south" ? 1 : 8;
        if (state.facing === "east" || state.facing === "west") {
          const x0 = state.facing === "west" ? 15 : 1;
          quads.push([[x0, 0, 0], [x0, 0, 16], [x0, 16, 16], [x0, 16, 0]]);
        } else quads.push([[0, 0, z0], [16, 0, z0], [16, 16, z0], [0, 16, z0]]);
      }
      for (const quad of quads) {
        const base = target.position.length / 3;
        quad.forEach((corner, k) => {
          target.position.push(...world(corner));
          target.uv.push([0, 1, 1, 0][k], [0, 0, 1, 1][k]);
          target.color.push(...color);
        });
        target.index.push(base, base + 1, base + 2, base, base + 2, base + 3);
        faces += 1;
      }
      continue;
    }

    // Water: a surface a little below the top, unless there's water above; sides only where seen.
    if (def.shape === "water") {
      const above = build.get(x, y + 1, z);
      const surface = above && BLOCKS[above.id].shape === "water" ? 16 : 14;
      FACES.forEach((face, side) => {
        const [nx, ny, nz] = face.normal;
        const next = defAt(x + nx, y + ny, z + nz);
        if (next && (next.shape === "water" || opaqueDef(next))) return;
        const texture = state.falling && side !== 2 && side !== 3 ? "waterFlow" : "water";
        const target = bucket("water", texture);
        const base = target.position.length / 3;
        const color = cellTint(x + nx, y + ny, z + nz, FACE_SHADE[side]);
        face.corners.forEach((corner) => {
          const p: Triple = [corner[0] * 16, corner[1] * surface, corner[2] * 16];
          target.position.push(...world(p));
          const [u, v] = uvAt(side, p);
          target.uv.push(u / 16, v / 16);
          target.color.push(...color);
        });
        target.index.push(base, base + 1, base + 2, base, base + 2, base + 3);
        faces += 1;
      });
      continue;
    }

    const boxes = boxesOf(build, x, y, z, state, def);
    const axis = def.shape === "log" ? state.axis ?? "y" : "y";
    for (const { from, to } of boxes) {
      FACES.forEach((face, side) => {
        const [nx, ny, nz] = face.normal;
        const axisIndex = nx !== 0 ? 0 : ny !== 0 ? 1 : 2;
        const positive = (nx || ny || nz) > 0;
        const atEdge = positive ? (to[axisIndex] === 16) : (from[axisIndex] === 0);
        const next = atEdge ? defAt(x + nx, y + ny, z + nz) : undefined;
        if (next) {
          if (opaqueDef(next)) return;
          if (layer === "leaves" && next.layer === "leaves" && def === next && (x + y + z) % 2 === 0) return;
        }
        // Logs lying down show their ends on the way they run, and their grain along it.
        let role = side;
        let swap = false;
        if (def.shape === "log") {
          const ends = axis === "x" ? [0, 1] : axis === "z" ? [4, 5] : [2, 3];
          role = ends.includes(side) ? 2 : 4;
          swap = (axis === "x" && (side >= 2)) || (axis === "z" && side <= 1);
        }
        const texture = textureFor(def, role);
        const target = bucket(layer, texture);
        const base = target.position.length / 3;
        // The cell this face looks into, and the two directions across it.
        const [ox, oy, oz] = atEdge ? [x + nx, y + ny, z + nz] : [x, y, z];
        const across = [0, 1, 2].filter((a) => face.normal[a] === 0);
        const lit = layer !== "glow";
        const shades = face.corners.map((corner) => {
          const p: Triple = [0, 1, 2].map((a) => from[a] + corner[a] * (to[a] - from[a])) as Triple;
          target.position.push(...world(p));
          let [u, v] = uvAt(side, p);
          if (swap) [u, v] = [v, u];
          target.uv.push(u / 16, v / 16);
          if (!lit) {
            target.color.push(1, 1, 1);
            return 1;
          }
          const da: Triple = [0, 0, 0];
          const db: Triple = [0, 0, 0];
          da[across[0]] = p[across[0]] >= 8 ? 1 : -1;
          db[across[1]] = p[across[1]] >= 8 ? 1 : -1;
          const one = occludes(ox + da[0], oy + da[1], oz + da[2]);
          const two = occludes(ox + db[0], oy + db[1], oz + db[2]);
          const both = occludes(ox + da[0] + db[0], oy + da[1] + db[1], oz + da[2] + db[2]);
          const ao = AO[one && two ? 3 : Number(one) + Number(two) + Number(both)];
          // Smooth light: the average of the open cells round this corner.
          let sky = 0;
          let block = 0;
          let count = 0;
          const sample = (sx: number, sy: number, sz: number) => {
            const [s, b, solid] = light.at(sx, sy, sz);
            if (solid) return;
            sky += s;
            block += b;
            count += 1;
          };
          sample(ox, oy, oz);
          sample(ox + da[0], oy + da[1], oz + da[2]);
          sample(ox + db[0], oy + db[1], oz + db[2]);
          if (!(one && two)) sample(ox + da[0] + db[0], oy + da[1] + db[1], oz + da[2] + db[2]);
          if (count === 0) {
            const [s, b] = light.at(x, y, z);
            [sky, block, count] = [s, b, 1];
          }
          const color = tint(sky / count, block / count, FACE_SHADE[side], ao, layer === "leaves" ? 0.22 : 0.07);
          target.color.push(...color);
          return color[0] + color[1] + color[2];
        });
        if (shades[0] + shades[2] >= shades[1] + shades[3]) target.index.push(base, base + 1, base + 2, base, base + 2, base + 3);
        else target.index.push(base, base + 1, base + 3, base + 1, base + 2, base + 3);
        faces += 1;
      });
    }
  }

  for (const found of buckets.values()) {
    const [layer, texture] = found.key.split("|") as [Layer, string];
    const geometry = new BufferGeometry();
    geometry.setAttribute("position", new Float32BufferAttribute(found.position, 3));
    geometry.setAttribute("uv", new Float32BufferAttribute(found.uv, 2));
    geometry.setAttribute("color", new Float32BufferAttribute(found.color, 3));
    geometry.setIndex(found.index);
    geometry.computeBoundingSphere();
    const mesh = new Mesh(geometry, material(layer, texture));
    // See-through things draw after the solid ones.
    if (layer === "water") mesh.renderOrder = 2;
    parent.add(mesh);
  }
  return faces;
}

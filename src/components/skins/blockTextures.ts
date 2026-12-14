// The shrine's block textures: 16×16 pixel pictures made here, in the game's style but our own art
// (nothing is taken from the game). Each is built the way pixel artists build block textures:
// clustered tones rather than noise, a light edge where a surface catches the light, dark seams
// between bricks, boards and tiles.

import type { CanvasTexture } from "three";
import { makeTextures, paint, seeded, type Pen } from "./voxel";

// ── Helpers ──

/** Smooth noise that wraps every 16 pixels, with `cells` cells across: clusters, not speckle. */
function wrapNoise(seed: number, cells: number) {
  const random = seeded(seed * 131 + cells);
  const grid = Array.from({ length: cells * cells }, () => random());
  const size = 16 / cells;
  return (x: number, y: number) => {
    const gx = x / size;
    const gy = y / size;
    const x0 = Math.floor(gx);
    const y0 = Math.floor(gy);
    const fx = gx - x0;
    const fy = gy - y0;
    const u = fx * fx * (3 - 2 * fx);
    const v = fy * fy * (3 - 2 * fy);
    const at = (i: number, j: number) => grid[(((j % cells) + cells) % cells) * cells + (((i % cells) + cells) % cells)];
    return (at(x0, y0) * (1 - u) + at(x0 + 1, y0) * u) * (1 - v) + (at(x0, y0 + 1) * (1 - u) + at(x0 + 1, y0 + 1) * u) * v;
  };
}

/** A colour from a ramp, dark to light, at 0..1. */
const ramp = (colors: string[], t: number) => colors[Math.max(0, Math.min(colors.length - 1, Math.floor(t * colors.length)))];

/** Clustered tones from a ramp: big soft patches, smaller ones, a little grain. */
function clustered(p: Pen, colors: string[], seed: number, grain = 0.25) {
  const big = wrapNoise(seed, 4);
  const small = wrapNoise(seed + 1, 8);
  p.each((x, y) => p.px(x, y, ramp(colors, big(x, y) * (0.7 - grain / 2) + small(x, y) * 0.3 + p.random() * grain)));
}

/** Rounded stones: each pixel belongs to its nearest stone; lit at the top left, mortar between. */
function stones(p: Pen, tones: string[][], mortar: string, count = 9) {
  const seeds = Array.from({ length: count }, () => ({ x: p.random() * 16, y: p.random() * 16, tone: Math.floor(p.random() * tones.length) }));
  const nearest = (x: number, y: number) => {
    let best = Infinity;
    let second = Infinity;
    let which = 0;
    seeds.forEach((s, index) => {
      for (const ox of [-16, 0, 16])
        for (const oy of [-16, 0, 16]) {
          const d = Math.hypot(x - s.x - ox, y - s.y - oy);
          if (d < best) [second, best, which] = [best, d, index];
          else if (d < second) second = d;
        }
    });
    return { which, edge: second - best };
  };
  p.each((x, y) => {
    const here = nearest(x, y);
    if (here.edge < 1) return p.px(x, y, mortar);
    const tone = tones[seeds[here.which].tone];
    const lit = nearest(x - 1, y - 1).which !== here.which;
    const shaded = nearest(x + 1, y + 1).which !== here.which;
    p.px(x, y, lit ? tone[3] : shaded ? tone[0] : tone[1 + (p.random() < 0.35 ? 1 : 0)]);
  });
}

/**
 * Bricks in two courses, the lower one offset half a brick: light top-left edges, dark seams.
 * `split` gives where each course's joints fall.
 */
function bricks(p: Pen, colors: string[], light: string, seam: string, seed: number) {
  const body = wrapNoise(seed, 4);
  p.each((x, y) => {
    const course = y < 8 ? 0 : 1;
    const joint = course === 0 ? x % 8 : (x + 4) % 8;
    const row = y % 8;
    if (row === 7 || joint === 7) return p.px(x, y, seam);
    if (row === 0 || joint === 0) return p.px(x, y, light);
    const t = body(x, y) * 0.65 + p.random() * 0.35 - (row === 6 || joint === 6 ? 0.25 : 0);
    p.px(x, y, ramp(colors, t));
  });
}

/** Moss creeping over a texture: thickest along the top and in the seams. */
function mossOver(p: Pen, seed: number, amount: number, seams: (x: number, y: number) => boolean) {
  const patch = wrapNoise(seed, 4);
  const moss = ["#3c5a26", "#4a6c2e", "#587d36", "#6a9040"];
  p.each((x, y) => {
    const t = patch(x, y) + (1 - y / 16) * 0.25 + (seams(x, y) ? 0.25 : 0);
    if (t > 1.15 - amount) p.px(x, y, ramp(moss, (t - (1.15 - amount)) * 2.4 + p.random() * 0.3));
  });
}

/** Boards four pixels tall, joints offset, each board's top edge catching the light. */
function boards(p: Pen, colors: string[], light: string, seam: string, seed: number) {
  const grain = wrapNoise(seed, 8);
  const joints = [3, 11, 7, 14];
  p.each((x, y) => {
    const board = Math.floor(y / 4);
    const row = y % 4;
    if (row === 3 || x === joints[board]) return p.px(x, y, seam);
    if (row === 0 && p.random() < 0.7) return p.px(x, y, light);
    const streak = grain(x * 0.5, y * 3) * 0.7 + p.random() * 0.3;
    p.px(x, y, ramp(colors, streak));
  });
}

/** A log's side: bark or grain in vertical streaks. */
function grainSide(p: Pen, colors: string[], dark: string, seed: number) {
  const columns = Array.from({ length: 16 }, () => p.random());
  const wave = wrapNoise(seed, 4);
  p.each((x, y) => {
    const t = columns[x] * 0.6 + wave(x, y) * 0.4;
    p.px(x, y, (x + Math.floor(y / 5)) % 5 === 0 && p.random() < 0.6 ? dark : ramp(colors, t));
  });
}

/** A log's end: rings round a heart, bark at the rim. */
function rings(p: Pen, bark: string, colors: string[]) {
  p.each((x, y) => {
    const r = Math.max(Math.abs(x - 7.5), Math.abs(y - 7.5));
    if (r >= 7) return p.px(x, y, bark);
    p.px(x, y, colors[Math.floor(r) % 2 === 0 ? 0 : 1 + (p.random() < 0.3 ? 1 : 0)]);
  });
}

/** Leaves: clustered tones with holes the sky shows through. */
function foliage(p: Pen, colors: string[], seed: number, holes: number) {
  const patch = wrapNoise(seed, 4);
  const gaps = wrapNoise(seed + 5, 8);
  p.each((x, y) => {
    if (gaps(x, y) * 0.7 + p.random() * 0.3 < holes) return p.clear(x, y);
    p.px(x, y, ramp(colors, patch(x, y) * 0.6 + p.random() * 0.4));
  });
}

const GRASS = ["#3d5a2b", "#466534", "#4f703a", "#5a7c40", "#668a48", "#749852"];
const DIRT = ["#47321f", "#523a25", "#5e432b", "#6a4c31", "#765638"];
const STONE = ["#5c5d63", "#66676d", "#707177", "#7a7b81", "#85868c"];
const BRICK = ["#5d5e64", "#66676d", "#6f7076", "#78797f"];
const LACQUER = ["#a72c22", "#b63326", "#c33b2b", "#cf4431"];
const DARK_WOOD = ["#2c1f16", "#33251a", "#3b2b1e", "#433122"];

/** Every texture the shrine uses, by name. Dispose them with the stage. */
export function makeBlockTextures(): Record<string, CanvasTexture> {
  // Plants, chains and vines come from the stage's first set.
  const first = makeTextures();
  const keep = { shortGrass: first.tallGrass, fern: first.fern, moonBlossom: first.moonBlossom, emberFlower: first.emberFlower, vines: first.vines, chain: first.chain, cloud: first.cloud };
  for (const [name, texture] of Object.entries(first)) if (!Object.values(keep).includes(texture) && name) texture.dispose();

  return {
    ...keep,
    grassTop: paint(101, (p) => {
      clustered(p, GRASS, 1, 0.3);
      // Blades catching the moon.
      for (let k = 0; k < 14; k += 1) p.px(Math.floor(p.random() * 16), Math.floor(p.random() * 16), p.pick(["#7da05a", "#86a862"]));
    }),
    grassSide: paint(102, (p) => {
      clustered(p, DIRT, 2);
      for (let x = 0; x < 16; x += 1) {
        const depth = 2 + Math.floor(p.random() * 2) + (p.random() < 0.25 ? 2 : 0);
        for (let y = 0; y < depth; y += 1) p.px(x, y, ramp(GRASS, 0.3 + p.random() * 0.6 - y * 0.08));
        p.px(x, depth, "#3a2a1a");
      }
    }),
    dirt: paint(103, (p) => {
      clustered(p, DIRT, 3);
      for (let k = 0; k < 6; k += 1) p.px(Math.floor(p.random() * 16), Math.floor(p.random() * 16), p.pick(["#7d6a55", "#8b7762", "#33241a"]));
    }),
    coarseDirt: paint(104, (p) => {
      clustered(p, DIRT, 4);
      for (let k = 0; k < 18; k += 1) p.px(Math.floor(p.random() * 16), Math.floor(p.random() * 16), p.pick(["#6f6a63", "#827c74", "#57524c"]));
    }),
    rootedDirt: paint(105, (p) => {
      clustered(p, DIRT, 5);
      let x = 3;
      for (let y = 0; y < 16; y += 1) {
        p.px(x, y, "#8c6a46");
        if (p.random() < 0.4) x += p.random() < 0.5 ? 1 : -1;
      }
      for (let y = 4; y < 12; y += 1) p.px(11 + Math.round(Math.sin(y)), y, "#7d5c3c");
    }),
    dirtPath: paint(106, (p) => {
      const tones = ["#6e5638", "#7a603f", "#866a46", "#92764e"];
      const band = wrapNoise(6, 2);
      p.each((x, y) => p.px(x, y, ramp(tones, band(x, y) * 0.5 + p.random() * 0.5)));
    }),
    dirtPathSide: paint(107, (p) => {
      clustered(p, DIRT, 7);
      for (let x = 0; x < 16; x += 1) {
        p.px(x, 0, "#866a46");
        p.px(x, 1, "#7a603f");
      }
    }),
    moss: paint(108, (p) => {
      clustered(p, ["#3a5824", "#45672b", "#517832", "#5d8838", "#6b9741"], 8, 0.3);
    }),
    gravel: paint(109, (p) =>
      stones(
        p,
        [
          ["#4e4b48", "#625e5a", "#6e6a65", "#85807a"],
          ["#55504a", "#6b655d", "#787168", "#8f877c"],
          ["#44454b", "#57585f", "#63646b", "#7a7b82"],
        ],
        "#3a3633",
        14,
      ),
    ),
    stone: paint(110, (p) => clustered(p, STONE, 10, 0.3)),
    andesite: paint(111, (p) => {
      clustered(p, ["#6c6d70", "#77787b", "#828386", "#8d8e91"], 11, 0.35);
      for (let k = 0; k < 10; k += 1) p.px(Math.floor(p.random() * 16), Math.floor(p.random() * 16), p.pick(["#a3a4a6", "#56575a"]));
    }),
    tuff: paint(112, (p) => {
      clustered(p, ["#4f524b", "#595d55", "#63675e", "#6e7268"], 12, 0.35);
      for (let k = 0; k < 8; k += 1) p.px(Math.floor(p.random() * 16), Math.floor(p.random() * 16), "#7d8175");
    }),
    deepslate: paint(113, (p) => {
      const band = wrapNoise(13, 2);
      p.each((x, y) => p.px(x, y, ramp(["#2b2b31", "#323238", "#393940", "#424249"], band(x * 0.25, y) * 0.6 + p.random() * 0.4)));
    }),
    calcite: paint(114, (p) => clustered(p, ["#d9d1c4", "#e3dccf", "#ece6dc", "#f4efe7", "#faf7f1"], 14, 0.25)),
    wispFace: paint(115, (p) => {
      clustered(p, ["#d9d1c4", "#e3dccf", "#ece6dc", "#f4efe7", "#faf7f1"], 15, 0.2);
      for (const ex of [4, 10]) for (let y = 6; y <= 9; y += 1) for (let x = ex; x <= ex + 1; x += 1) p.px(x, y, y === 6 ? "#3b3838" : "#1d1b1c");
      p.px(5, 7, "#5e5a58");
      p.px(11, 7, "#5e5a58");
    }),
    cobblestone: paint(116, (p) =>
      stones(
        p,
        [
          ["#545559", "#66676c", "#717277", "#8a8b90"],
          ["#4b4c50", "#5c5d62", "#67686d", "#7e7f84"],
        ],
        "#36373b",
      ),
    ),
    mossyCobblestone: paint(117, (p) => {
      stones(
        p,
        [
          ["#545559", "#66676c", "#717277", "#8a8b90"],
          ["#4b4c50", "#5c5d62", "#67686d", "#7e7f84"],
        ],
        "#36373b",
      );
      mossOver(p, 17, 0.55, () => false);
    }),
    stoneBricks: paint(118, (p) => bricks(p, BRICK, "#888990", "#45464c", 18)),
    mossyStoneBricks: paint(119, (p) => {
      bricks(p, BRICK, "#888990", "#45464c", 19);
      mossOver(p, 19, 0.5, (x, y) => y % 8 === 7 || (y < 8 ? x % 8 : (x + 4) % 8) === 7);
    }),
    crackedStoneBricks: paint(120, (p) => {
      bricks(p, BRICK, "#888990", "#45464c", 20);
      let x = 5;
      for (let y = 1; y < 15; y += 1) {
        p.px(x, y, "#3b3c41");
        if (p.random() < 0.5) x += p.random() < 0.5 ? 1 : -1;
      }
    }),
    smoothStone: paint(121, (p) =>
      p.each((x, y) => {
        const edge = x === 0 || y === 0 || x === 15 || y === 15;
        p.px(x, y, edge ? "#6e6f74" : p.pick(["#9a9ba0", "#a2a3a8", "#95969b"], [3, 2, 2]));
      }),
    ),
    smoothStoneSide: paint(122, (p) =>
      p.each((x, y) => {
        const seam = y === 7 || y === 15;
        const lip = y === 0 || y === 8;
        p.px(x, y, seam ? "#5f6065" : lip ? "#b0b1b6" : p.pick(["#9a9ba0", "#93949a", "#a2a3a8"]));
      }),
    ),
    polishedAndesite: paint(123, (p) => {
      const sheen = wrapNoise(23, 2);
      p.each((x, y) => {
        if (x === 15 || y === 15) return p.px(x, y, "#5f6063");
        if (x === 0 || y === 0) return p.px(x, y, "#a5a6a9");
        p.px(x, y, ramp(["#7f8083", "#87888b", "#8f9093", "#97989b"], sheen(x, y) * 0.6 + p.random() * 0.4));
      });
    }),
    // Roof tiles: rows of round-ended tiles, each row's lower edge in shadow.
    roofTiles: paint(124, (p) =>
      p.each((x, y) => {
        const row = Math.floor(y / 4);
        const within = y % 4;
        const across = (x + (row % 2) * 2) % 4;
        if (within === 3) return p.px(x, y, across === 0 ? "#16171d" : "#22232b");
        if (across === 0) return p.px(x, y, "#2a2b34");
        if (within === 0) return p.px(x, y, across === 1 ? "#7a7e8f" : "#666a7a");
        p.px(x, y, p.pick(["#3e414d", "#474a57", "#515462"], [3, 3, 2]));
      }),
    ),
    blackLacquer: paint(125, (p) =>
      p.each((x, y) => {
        if (x === 15 || y === 15) return p.px(x, y, "#0f0e10");
        if (x === 0 || y === 0) return p.px(x, y, "#3a3638");
        const shine = (x + y) % 11 === 0 && p.random() < 0.6;
        p.px(x, y, shine ? "#35313a" : p.pick(["#1b191c", "#211e22", "#252226"], [3, 2, 1]));
      }),
    ),
    lacquer: paint(126, (p) => {
      const grain = wrapNoise(26, 8);
      p.each((x, y) => {
        if (y === 15) return p.px(x, y, "#7a1f16");
        if (y === 0) return p.px(x, y, p.random() < 0.8 ? "#dc5840" : "#cf4431");
        if (y === 8 && (x === 4 || x === 12)) return p.px(x, y, "#8e271c");
        p.px(x, y, ramp(LACQUER, grain(x * 0.35, y * 2.2) * 0.75 + p.random() * 0.25));
      });
    }),
    lacquerLog: paint(127, (p) => {
      const columns = Array.from({ length: 16 }, () => p.random());
      p.each((x, y) => {
        const t = columns[x] * 0.7 + p.random() * 0.3;
        p.px(x, y, x === 0 ? "#e0624a" : x === 15 ? "#7c2219" : ramp(LACQUER, t));
      });
    }),
    lacquerLogTop: paint(128, (p) => rings(p, "#8a2419", ["#c94733", "#b03a2a", "#d55a42"])),
    darkPlanks: paint(129, (p) => boards(p, DARK_WOOD, "#4c3826", "#160f0a", 29)),
    darkLog: paint(130, (p) => grainSide(p, ["#241a13", "#2d2118", "#36281d", "#3f2f22"], "#150f0b", 30)),
    darkStripped: paint(150, (p) => {
      const columns = Array.from({ length: 16 }, () => p.random());
      p.each((x, y) => {
        const t = columns[x] * 0.75 + p.random() * 0.25;
        p.px(x, y, x === 0 ? "#5a4230" : x === 15 ? "#1c140e" : ramp(["#2e2219", "#382a1e", "#433224", "#4d3a29"], t));
      });
    }),
    darkStrippedTop: paint(151, (p) => rings(p, "#2a1f16", ["#4d3a29", "#433224", "#5a4430"])),
    darkLogTop: paint(131, (p) => rings(p, "#241a13", ["#5b4330", "#4d3828", "#674c36"])),
    darkTrapdoor: paint(132, (p) =>
      p.each((x, y) => {
        const frame = x <= 1 || x >= 14 || y <= 1 || y >= 14;
        const slat = y % 4 === 3;
        p.px(x, y, frame ? (x === 0 || y === 0 ? "#4c3826" : "#241a12") : slat ? "#160f0a" : p.pick(DARK_WOOD));
      }),
    ),
    cherryLog: paint(133, (p) => grainSide(p, ["#3e2530", "#4a2d39", "#563643", "#64404e"], "#26161e", 33)),
    cherryLogTop: paint(134, (p) => rings(p, "#38222d", ["#d79aaa", "#c4879a", "#e4b0bd"])),
    cherryLeaves: paint(135, (p) => foliage(p, ["#c4628f", "#d677a2", "#e48db5", "#eea6c6", "#f7bfd6", "#ffd8e7"], 35, 0.3)),
    azaleaLeaves: paint(149, (p) => {
      foliage(p, ["#2c4a22", "#345828", "#3e662e", "#4a7536", "#56843e"], 49, 0.18);
      for (let k = 0; k < 7; k += 1) {
        const x = Math.floor(p.random() * 15);
        const y = Math.floor(p.random() * 15);
        p.px(x, y, "#e58fb6");
        p.px(x + 1, y, "#f3b6cf");
      }
    }),
    pinkPetals: paint(136, (p) => {
      p.each((x, y) => p.clear(x, y));
      for (let k = 0; k < 11; k += 1) {
        const x = 1 + Math.floor(p.random() * 13);
        const y = 1 + Math.floor(p.random() * 13);
        const color = p.pick(["#f3b6cd", "#e99ab9", "#fbd3e1"]);
        p.px(x, y, color);
        p.px(x + 1, y, color);
        p.px(x, y + 1, p.pick(["#e28aae", "#f3b6cd"]));
        if (p.random() < 0.4) p.px(x + 1, y + 1, "#f7e08a");
      }
    }),
    gold: paint(137, (p) =>
      p.each((x, y) => {
        if (x === 0 || y === 0) return p.px(x, y, "#fff1a8");
        if (x === 15 || y === 15) return p.px(x, y, "#b47b12");
        p.px(x, y, p.pick(["#f6d24f", "#f0c23a", "#e7b52e", "#fbe17a"], [3, 3, 2, 1]));
      }),
    ),
    whiteWool: paint(138, (p) => p.each((x, y) => p.px(x, y, (x + y * 2) % 4 === 0 ? "#d8d2c8" : p.pick(["#efeae2", "#e7e1d7", "#f5f1ea"])))),
    // Paper screens in a dark wooden lattice: plain, and glowing from the lamps inside.
    shoji: paint(139, (p) =>
      p.each((x, y) => {
        if (x === 0 || x === 15 || y === 0 || y === 15) return p.px(x, y, "#2a1d14");
        if (x === 5 || x === 10 || y === 5 || y === 10) return p.px(x, y, "#4a3524");
        p.px(x, y, p.pick(["#e4d8c0", "#ddd0b6", "#e9dec8"]));
      }),
    ),
    shojiLit: paint(140, (p) =>
      p.each((x, y) => {
        if (x === 0 || x === 15 || y === 0 || y === 15) return p.px(x, y, "#3a2416");
        if (x === 5 || x === 10 || y === 5 || y === 10) return p.px(x, y, "#6b4226");
        const d = Math.hypot(x - 7.5, y - 9) / 9;
        p.px(x, y, ramp(["#ffd08a", "#ffd99c", "#ffe2b0", "#ffecc8"], 1 - d + p.random() * 0.15));
      }),
    ),
    // A lantern: dark iron top and bottom, bars down the sides, flame-light between.
    lantern: paint(141, (p) =>
      p.each((x, y) => {
        // The body is the picture's bottom seven rows (5..10 across); the cap sits just above.
        const iron = y <= 9 || y >= 15 || x === 5 || x === 10;
        const bar = x === 7 || x === 8;
        const d = Math.hypot(x - 7.5, y - 12);
        if (iron) return p.px(x, y, (x + y) % 3 === 0 ? "#4a4c56" : "#2e3038");
        if (bar && p.random() < 0.5) return p.px(x, y, "#3a3c46");
        p.px(x, y, d < 1.6 ? "#fff4d6" : d < 2.8 ? "#ffd27a" : "#f3a040");
      }),
    ),
    paperLantern: paint(142, (p) =>
      p.each((x, y) => {
        if (y <= 1 || y >= 14) return p.px(x, y, y === 1 || y === 14 ? "#2a1a14" : "#141010");
        const rib = y % 3 === 0;
        const d = Math.hypot(x - 7.5, y - 7.5) / 8;
        p.px(x, y, rib ? "#b5322a" : ramp(["#d8432f", "#e85a3a", "#f47a4a", "#ffa066"], 1 - d + p.random() * 0.1));
      }),
    ),
    // A stone lantern's light: grey stone round a window glowing through paper.
    toroLight: paint(143, (p) =>
      p.each((x, y) => {
        const stone = x <= 2 || x >= 13 || y <= 2 || y >= 13;
        if (stone) return p.px(x, y, x === 0 || y === 0 ? "#9a9ba0" : p.pick(["#6f7076", "#7a7b81", "#66676d"]));
        if (x === 7 || x === 8) return p.px(x, y, "#5a3a22");
        const d = Math.hypot(x - 7.5, y - 7.5) / 6;
        p.px(x, y, ramp(["#ffb45c", "#ffc878", "#ffdc9c", "#fff0cc"], 1 - d + p.random() * 0.1));
      }),
    ),
    rope: paint(144, (p) => p.each((x, y) => p.px(x, y, ramp(["#8f6f3e", "#a8854c", "#c2a061", "#d9bb7c"], (((x + y) % 5) / 5) * 0.8 + p.random() * 0.2)))),
    shide: paint(145, (p) => {
      p.each((x, y) => p.clear(x, y));
      // A zigzag paper streamer.
      const steps = [
        [7, 0, 3],
        [5, 3, 3],
        [8, 6, 3],
        [6, 9, 3],
        [9, 12, 3],
      ];
      for (const [x0, y0, h] of steps) for (let y = y0; y < y0 + h; y += 1) for (let x = x0; x < x0 + 3; x += 1) p.px(x, y, x === x0 ? "#d9d3c8" : "#f6f2ea");
    }),
    water: paint(146, (p) => {
      const wave = wrapNoise(46, 4);
      p.each((x, y) => p.px(x, y, ramp(["#1d3466", "#223c74", "#284483", "#2f4e93", "#3d62aa"], wave(x, y + Math.sin(x * 0.8) * 1.5) * 0.8 + p.random() * 0.2)));
    }),
    waterFlow: paint(147, (p) => {
      const columns = Array.from({ length: 16 }, () => p.random());
      p.each((x, y) => p.px(x, y, ramp(["#26407c", "#2e4c8e", "#3a5ca2", "#5a7fc2", "#9db6e4"], columns[x] * 0.7 + ((y + x * 5) % 9 === 0 ? 0.35 : 0) + p.random() * 0.15)));
    }),
    lilyPad: paint(148, (p) =>
      p.each((x, y) => {
        const d = Math.hypot(x - 7.5, y - 7.5);
        const notch = x > 7 && Math.abs(y - 7.5) < (x - 7) * 0.35;
        if (d > 7 || notch) return p.clear(x, y);
        p.px(x, y, d > 6 ? "#2f5a22" : p.pick(["#3f7a2c", "#4a8a34", "#366c27"]));
      }),
    ),
  };
}

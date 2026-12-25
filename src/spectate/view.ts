/**
 * A server's world drawn as somebody floating over it would see it. The computer that has the
 * world turns it into faces (`wisp_core::spectate`); this puts them on the screen, follows
 * players and flies about. No game, no account and nobody joining.
 *
 * The same view runs in Wisp's window and in the phone apps, so it leans on nothing but WebGL.
 */

export interface Opened {
  /** The texture sheet, a PNG in base64, and its size. */
  sheet: string;
  size: [number, number];
  /** Dimensions the world has. */
  places: string[];
  start: [number, number, number];
  time: number;
}

export interface Seen {
  name: string;
  at: [number, number, number];
  /** Around (0 south, 90 west) and down, in degrees. */
  turn: [number, number];
  dimension: string;
  /** Under the ground, so what's down there is drawn too. */
  under?: boolean;
  /** The last few moments: when by the server's watch, where, and which way they looked. */
  trail?: [number, [number, number, number], [number, number]][];
}

export interface Now {
  players: Seen[];
  time: number | null;
  running: boolean;
  /** Goes up when the server has written out what changed. */
  saves?: number;
  /** Blocks that changed lately, oldest first. */
  changes?: { number: number; dimension: string; at: [number, number, number]; placed: boolean }[];
}

/** x, z, the stamp it has, and the heights somebody is under the ground between. */
export type Want = [number, number, number, number?, number?];

export interface Source {
  open(place: string): Promise<Opened>;
  chunks(place: string, wanted: Want[]): Promise<ArrayBuffer>;
  now(): Promise<Now>;
  /** A player's skin as a picture's address, if there is one. */
  skin?(name: string): Promise<{ url: string; slim: boolean } | null>;
}

export type Mode = { kind: "fly" } | { kind: "follow"; name: string } | { kind: "eyes"; name: string };

export interface Told {
  players: string[];
  mode: Mode;
  places: string[];
  place: string;
  /** Nothing drawn yet. */
  loading: boolean;
  /** Flown to where the server has made no land yet. */
  edge: boolean;
  problem: string | null;
}

const CORNER = 16;
const EYES = 1.62;

type Mat = Float32Array;

function multiply(a: Mat, b: Mat): Mat {
  const out = new Float32Array(16);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) out[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
  return out;
}

function perspective(fov: number, aspect: number, near: number, far: number): Mat {
  const f = 1 / Math.tan(fov / 2);
  return new Float32Array([f / aspect, 0, 0, 0, 0, f, 0, 0, 0, 0, (far + near) / (near - far), -1, 0, 0, (2 * far * near) / (near - far), 0]);
}

/** Looking around (0 south, 90 west) and down, in radians, from where the camera is: positions
 *  are given from the camera, so far from the middle of the world nothing shakes. */
function looking(around: number, down: number): Mat {
  const [sa, ca, sd, cd] = [Math.sin(around), Math.cos(around), Math.sin(down), Math.cos(down)];
  const forward = [-sa * cd, -sd, ca * cd];
  const right = [-ca, 0, -sa];
  const up = [right[1] * forward[2] - right[2] * forward[1], right[2] * forward[0] - right[0] * forward[2], right[0] * forward[1] - right[1] * forward[0]];
  return new Float32Array([right[0], up[0], -forward[0], 0, right[1], up[1], -forward[1], 0, right[2], up[2], -forward[2], 0, 0, 0, 0, 1]);
}

const WORLD_VERTEX = `#version 300 es
layout(location=0) in vec3 at; layout(location=1) in vec2 light; layout(location=2) in vec2 uv; layout(location=3) in vec4 tint;
uniform mat4 view; uniform vec3 offset; uniform vec2 sheet; uniform float rise;
out vec2 spot; out vec3 colour; out vec2 lit; out float away;
void main() {
  vec3 place = at / 64.0 + offset;
  place.y -= rise;
  gl_Position = view * vec4(place, 1.0);
  spot = uv / 16.0 / sheet; colour = tint.rgb; lit = light; away = length(place.xz);
}`;

const LIGHT = `
uniform vec3 daylight; uniform vec3 mist; uniform vec2 mistFrom;
vec3 shine(vec2 lit) {
  vec2 curve = lit / (4.0 - 3.0 * lit);
  vec3 lamp = vec3(1.0, 0.86, 0.66) * curve.y * 1.15;
  return max(max(daylight * (0.06 + 0.94 * curve.x), lamp), vec3(0.075, 0.075, 0.095));
}
vec3 fade(vec3 colour, float away) { return mix(colour, mist, smoothstep(mistFrom.x, mistFrom.y, away)); }`;

const WORLD_FRAGMENT = `#version 300 es
precision highp float;
uniform sampler2D blocks; uniform float clear;
in vec2 spot; in vec3 colour; in vec2 lit; in float away; out vec4 shown;
${LIGHT}
void main() {
  vec4 texel = texture(blocks, spot);
  if (clear < 0.5 && texel.a < 0.4) discard;
  if (texel.a < 0.02) discard;
  shown = vec4(fade(texel.rgb * colour * shine(lit), away), clear < 0.5 ? 1.0 : texel.a);
}`;

const SKY_VERTEX = `#version 300 es
out vec2 at; void main() { vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2); at = p * 2.0 - 1.0; gl_Position = vec4(at, 1.0, 1.0); }`;

/** The sky, with the game's square sun and moon. */
const SKY_FRAGMENT = `#version 300 es
precision highp float;
uniform mat4 turned; uniform vec2 lens; uniform vec3 high; uniform vec3 mist; uniform vec3 glow; uniform vec3 sun; uniform float night;
in vec2 at; out vec4 shown;
float square(vec3 way, vec3 toward, float size) {
  float ahead = dot(way, toward); if (ahead < 0.1) return 0.0;
  vec3 side = vec3(0.0, 0.0, 1.0); vec3 up = cross(side, toward);
  vec2 p = abs(vec2(dot(way, side), dot(way, up)) / ahead);
  return step(max(p.x, p.y), size);
}
void main() {
  vec3 way = normalize((vec4(at * lens, -1.0, 0.0) * turned).xyz);
  float rise = clamp(way.y, 0.0, 1.0);
  vec3 colour = mix(mist, high, pow(rise, 0.55));
  colour += glow * pow(max(dot(way, sun), 0.0), 6.0) * (1.0 - rise);
  colour = mix(colour, vec3(1.0, 0.95, 0.78), square(way, sun, 0.085) * step(-0.1, way.y));
  colour = mix(colour, vec3(0.86, 0.89, 0.95), square(way, -sun, 0.06) * night * step(-0.1, way.y));
  shown = vec4(colour, 1.0);
}`;

const BODY_VERTEX = `#version 300 es
layout(location=0) in vec3 at; layout(location=1) in vec2 uv; layout(location=2) in float shade;
uniform mat4 view; uniform mat4 body; uniform vec2 lit0;
out vec2 spot; out float bright; out float away; out vec2 lit;
void main() { vec4 place = body * vec4(at, 1.0); gl_Position = view * place; spot = uv / 64.0; bright = shade; away = length(place.xz); lit = lit0; }`;

const BODY_FRAGMENT = `#version 300 es
precision highp float;
uniform sampler2D skin;
in vec2 spot; in float bright; in float away; in vec2 lit; out vec4 shown;
${LIGHT}
void main() { vec4 texel = texture(skin, spot); if (texel.a < 0.5) discard; shown = vec4(fade(texel.rgb * bright * shine(lit), away), 1.0); }`;

interface Drawn {
  x: number;
  z: number;
  stamp: number;
  under: string;
  low: number;
  high: number;
  solid: Part | null;
  clear: Part | null;
  /** When it arrived, for coming up out of the ground. */
  since: number;
  asked: number;
  /** The server has no finished land there. */
  unmade?: boolean;
}

interface Part {
  array: WebGLVertexArrayObject;
  buffer: WebGLBuffer;
  faces: number;
}

interface Figure {
  seen: Seen;
  from: { at: [number, number, number]; turn: [number, number] };
  to: { at: [number, number, number]; turn: [number, number] };
  since: number;
  at: [number, number, number];
  turn: [number, number];
  body: number;
  stride: number;
  speed: number;
  skin: WebGLTexture | null;
  slim: boolean;
  /** Its last steps, by the server's watch. */
  trail: NonNullable<Seen["trail"]>;
  /** Until when its arm is at work. */
  busy: number;
}

/** Where a picture is taken from, and what of. */
export interface Shot {
  dimension: string;
  from: [number, number, number];
  around: number;
  down: number;
  time: number;
  /** In pixels. */
  size: [number, number];
}

export interface Options {
  /** How many chunks out it draws. */
  reach: number;
  told: (told: Told) => void;
  /** Where each player's name goes on the screen, each frame. */
  names?: (names: { name: string; x: number; y: number; near: number }[]) => void;
  /** Only for `picture`: nothing moves, nobody is in it and nothing is asked for by itself. */
  still?: boolean;
}

export class WorldView {
  private gl: WebGL2RenderingContext;
  private world: Program;
  private sky: Program;
  private body: Program;
  private quads: WebGLBuffer;
  private quadCount = 0;
  private sheet: WebGLTexture | null = null;
  private size: [number, number] = [1, 1];
  private limbs: Record<"wide" | "slim", Limb[]> | null = null;
  private plain: WebGLTexture | null = null;
  private chunks = new Map<string, Drawn>();
  private figures = new Map<string, Figure>();
  private camera: [number, number, number] = [0, 80, 0];
  private around = 0.6;
  private down = 0.5;
  private far = 9;
  private shownFar = 9;
  /** Where the camera looks while following, a little behind the player's own steps. */
  private focus: [number, number, number] | null = null;
  /** What's left of the way from where the camera was when following began. */
  private drift: [number, number, number] | null = null;
  /** Where the camera is going, smoothed. */
  private speed: [number, number, number] = [0, 0, 0];
  private keys = new Set<string>();
  private push: [number, number, number] = [0, 0, 0];
  private mode: Mode = { kind: "fly" };
  private place = "minecraft:overworld";
  private places: string[] = [];
  private time = 6000;
  private shownTime = 6000;
  private busy = 0;
  /** The server's watch: the newest step and when it came, how far apart they come, and the moment shown. */
  private watch = { newest: -1, heard: 0, gap: 120, shown: 0 };
  private saves = -1;
  private noticed = -1;
  private frame = 0;
  private last = 0;
  private touched = false;
  private ended = false;
  private problem: string | null = null;
  private lastTold = "";
  private timers: number[] = [];
  private off: (() => void)[] = [];
  private view: Mat = new Float32Array(16);
  private slow = 0;
  private scale = Math.min(window.devicePixelRatio || 1, 2);

  constructor(
    private canvas: HTMLCanvasElement,
    private source: Source,
    private options: Options,
  ) {
    const gl = canvas.getContext("webgl2", { antialias: true, alpha: false, powerPreference: "high-performance" });
    if (!gl) throw new Error("This device can't draw it (no WebGL 2).");
    this.gl = gl;
    this.world = program(gl, WORLD_VERTEX, WORLD_FRAGMENT);
    this.sky = program(gl, SKY_VERTEX, SKY_FRAGMENT);
    this.body = program(gl, BODY_VERTEX, BODY_FRAGMENT);
    this.quads = gl.createBuffer()!;
    if (options.still) return;
    this.controls();
    void this.go(this.place, true);
    const every = (ms: number, work: () => void) => this.timers.push(window.setInterval(() => !document.hidden && work(), ms));
    void this.keepListening();
    every(120, () => this.load());
    this.last = performance.now();
    this.frame = requestAnimationFrame(this.draw);
  }

  /** Stops everything and gives the graphics memory back. */
  end() {
    this.ended = true;
    cancelAnimationFrame(this.frame);
    this.timers.forEach(clearInterval);
    this.off.forEach((off) => off());
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }

  // Asked from outside

  fly() {
    this.touched = true;
    // Out of their head first, or it starts inside whatever they're looking at.
    if (this.mode.kind === "eyes") {
      this.camera[0] += Math.sin(this.around) * 4;
      this.camera[1] += 3;
      this.camera[2] -= Math.cos(this.around) * 4;
    }
    this.mode = { kind: "fly" };
    this.tell();
  }

  follow(name: string, eyes = false) {
    this.touched = true;
    this.mode = { kind: eyes ? "eyes" : "follow", name };
    this.focus = null;
    const figure = this.figures.get(name);
    if (figure && figure.seen.dimension !== this.place) void this.go(figure.seen.dimension);
    if (figure) this.around = (figure.turn[0] * Math.PI) / 180;
    this.down = 0.35;
    this.tell();
  }

  visit(place: string) {
    this.touched = true;
    this.mode = { kind: "fly" };
    void this.go(place, true);
  }

  /** Draws one picture of a place, with everything around it there, as a JPEG. */
  async picture(shot: Shot): Promise<Blob> {
    this.place = shot.dimension;
    for (const chunk of this.chunks.values()) this.drop(chunk);
    this.chunks.clear();
    this.camera = [...shot.from];
    [this.around, this.down, this.time, this.shownTime] = [shot.around, shot.down, shot.time, shot.time];
    const { reach } = this.options;
    const [cx, cy, cz] = shot.from;
    const [mx, mz] = [Math.floor(cx) >> 4, Math.floor(cz) >> 4];
    const lens = this.lens(...shot.size);
    const wanted: { x: number; z: number; under: null; off: number }[] = [];
    for (let z = mz - reach; z <= mz + reach; z++) {
      for (let x = mx - reach; x <= mx + reach; x++) {
        const off = Math.hypot(x - mx, z - mz);
        if (off <= reach + 0.5 && visible(lens, x * 16 - cx, -64 - cy, z * 16 - cz, 384)) wanted.push({ x, z, under: null, off });
      }
    }
    wanted.sort((one, other) => one.off - other.off);
    for (let at = 0; at < wanted.length && !this.ended; at += 24) {
      const batch = wanted.slice(at, at + 24);
      batch.forEach((want) => this.expect(want, 0));
      this.take(await this.source.chunks(this.place, batch.map(({ x, z }) => [x, z, 0])), batch);
    }
    // As it is once everything has come up.
    this.paint(performance.now() + 60_000, ...shot.size);
    return new Promise((done, failed) => this.canvas.toBlob((blob) => (blob ? done(blob) : failed(new Error("The picture didn't come out."))), "image/jpeg", 0.84));
  }

  /** A stick or buttons held: sideways, ahead and up, -1 to 1 each. */
  move(side: number, ahead: number, up: number) {
    if (side || ahead || up) this.leave();
    this.push = [side, ahead, up];
  }

  // Loading

  private async go(place: string, toStart = false) {
    this.place = place;
    for (const chunk of this.chunks.values()) this.drop(chunk);
    this.chunks.clear();
    this.tell();
    try {
      const opened = await this.source.open(place);
      if (this.ended || this.place !== place) return;
      this.places = opened.places;
      this.time = this.shownTime = opened.time;
      if (!this.sheet) await this.takeSheet(opened);
      if (toStart && this.mode.kind === "fly") {
        const [x, y, z] = opened.start;
        this.around = 0.6;
        this.down = 0.62;
        this.camera = [x + Math.sin(this.around) * 26, y + 24, z - Math.cos(this.around) * 26];
      }
      this.problem = null;
    } catch (error) {
      this.problem = String((error as Error)?.message ?? error);
    }
    this.tell();
    this.load();
  }

  async takeSheet(opened: Pick<Opened, "sheet" | "size">) {
    const gl = this.gl;
    const picture = new Image();
    picture.src = `data:image/png;base64,${opened.sheet}`;
    await picture.decode();
    if (this.ended) return;
    const texture = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture);
    // Down to one pixel for a block's texture and no further, so none runs into the next.
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAX_LEVEL, 4);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    if (this.sheet) gl.deleteTexture(this.sheet);
    this.sheet = texture;
    this.size = opened.size;
  }

  private middle(): [number, number, number] {
    const figure = this.mode.kind !== "fly" ? this.figures.get(this.mode.name) : undefined;
    return figure ? figure.at : this.camera;
  }

  /** The heights somebody is under the ground between, near a chunk. */
  private under(x: number, z: number): [number, number] | null {
    let found: [number, number] | null = null;
    for (const figure of this.figures.values()) {
      const [px, py, pz] = figure.to.at;
      if (!figure.seen.under || figure.seen.dimension !== this.place || Math.max(Math.abs((px >> 4) - x), Math.abs((pz >> 4) - z)) > 2) continue;
      const level = Math.floor(py / 8) * 8;
      found = found ? [Math.min(found[0], level - 16), Math.max(found[1], level + 20)] : [level - 16, level + 20];
    }
    // Flown down into something: a cave, a cellar, a hall without windows.
    const [mx, my, mz] = this.camera.map(Math.floor);
    if (this.mode.kind === "fly" && Math.max(Math.abs((mx >> 4) - x), Math.abs((mz >> 4) - z)) <= 2) {
      const here = this.chunks.get(`${mx >> 4},${mz >> 4}`);
      if (here?.since && my < here.high) {
        const level = Math.floor(my / 16) * 16;
        found = found ? [Math.min(found[0], level - 16), Math.max(found[1], level + 32)] : [level - 16, level + 32];
      }
    }
    return found;
  }

  private load() {
    if (this.busy >= 2 || this.problem || !this.sheet) return;
    const [mx, , mz] = this.middle();
    const [cx, cz] = [Math.floor(mx) >> 4, Math.floor(mz) >> 4];
    const { reach } = this.options;
    const now = performance.now();
    const wanted: { x: number; z: number; stamp: number; under: [number, number] | null; order: number }[] = [];
    for (let z = cz - reach; z <= cz + reach; z++) {
      for (let x = cx - reach; x <= cx + reach; x++) {
        const off = Math.hypot(x - cx, z - cz);
        if (off > reach + 0.5) continue;
        const have = this.chunks.get(`${x},${z}`);
        const under = this.under(x, z);
        const changed = have && have.under !== String(under);
        // New ones first, nearest first. The rest is looked at again now and then.
        if (!have) wanted.push({ x, z, stamp: 0, under, order: off });
        else if (changed && now - have.asked > 400) wanted.push({ x, z, stamp: 0, under, order: off - 100 });
        else if (now - have.asked > (off < 4 ? 3000 : 9000)) wanted.push({ x, z, stamp: have.stamp, under, order: 1000 + off });
      }
    }
    for (const [key, chunk] of this.chunks) {
      if (Math.hypot(chunk.x - cx, chunk.z - cz) > reach + 2.5) {
        this.drop(chunk);
        this.chunks.delete(key);
      }
    }
    if (!wanted.length) return;
    wanted.sort((one, other) => one.order - other.order);
    const checks = wanted[0].order >= 1000;
    const batch = wanted.slice(0, checks ? 64 : 12);
    for (const want of batch) {
      const key = `${want.x},${want.z}`;
      const have = this.chunks.get(key);
      if (have) have.asked = now;
      else this.expect(want, now);
    }
    this.busy++;
    const place = this.place;
    this.source
      .chunks(place, batch.map(({ x, z, stamp, under }) => (under ? [x, z, stamp, ...under] : [x, z, stamp]) as Want))
      .then((data) => {
        if (!this.ended && place === this.place) this.take(data, batch);
      })
      .catch((error) => {
        // Asked again soon: the computer may be out of reach for a moment.
        console.warn("The world didn't come:", error);
        for (const { x, z } of batch) if (!this.chunks.get(`${x},${z}`)?.since) this.chunks.delete(`${x},${z}`);
      })
      .finally(() => {
        this.busy--;
        if (!this.ended) this.load();
      });
  }

  private expect({ x, z, under }: { x: number; z: number; under: [number, number] | null }, now: number) {
    this.chunks.set(`${x},${z}`, { x, z, stamp: 0, under: String(under), low: 0, high: 0, solid: null, clear: null, since: 0, asked: now });
  }

  private take(data: ArrayBuffer, batch: { x: number; z: number; under: [number, number] | null }[]) {
    const view = new DataView(data);
    const count = view.getUint32(0, true);
    let at = 4 + count * 20;
    const now = performance.now();
    for (let index = 0; index < count; index++) {
      const head = 4 + index * 20;
      const [x, z, stamp] = [view.getInt32(head, true), view.getInt32(head + 4, true), view.getUint32(head + 8, true)];
      const [solid, clear] = [view.getUint32(head + 12, true), view.getUint32(head + 16, true)];
      const chunk = this.chunks.get(`${x},${z}`);
      if (chunk) chunk.unmade = stamp === 0;
      if (solid === 0xffffffff) continue;
      const parts = [new Uint8Array(data, at, solid), new Uint8Array(data, at + solid, clear)];
      at += solid + clear;
      if (!chunk) continue;
      const first = !chunk.solid && !chunk.clear;
      this.drop(chunk);
      chunk.stamp = stamp;
      chunk.under = String(batch.find((one) => one.x === x && one.z === z)?.under ?? null);
      chunk.solid = this.part(parts[0]);
      chunk.clear = this.part(parts[1]);
      [chunk.low, chunk.high] = [320, -64];
      for (const part of parts) {
        const heights = new DataView(part.buffer, part.byteOffset, part.byteLength);
        for (let corner = 2; corner < part.byteLength; corner += CORNER * 2) {
          const height = heights.getInt16(corner, true) / 64;
          if (height < chunk.low) chunk.low = height;
          if (height > chunk.high) chunk.high = height;
        }
      }
      if (first) chunk.since = now;
    }
    this.tell();
  }

  private part(bytes: Uint8Array): Part | null {
    if (!bytes.byteLength) return null;
    const gl = this.gl;
    const faces = bytes.byteLength / CORNER / 4;
    const array = gl.createVertexArray()!;
    const buffer = gl.createBuffer()!;
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, bytes, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.SHORT, false, CORNER, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 2, gl.UNSIGNED_BYTE, true, CORNER, 6);
    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 2, gl.UNSIGNED_SHORT, false, CORNER, 8);
    gl.enableVertexAttribArray(3);
    gl.vertexAttribPointer(3, 4, gl.UNSIGNED_BYTE, true, CORNER, 12);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.quads);
    if (faces > this.quadCount) {
      this.quadCount = Math.max(16384, faces * 2);
      const order = new Uint32Array(this.quadCount * 6);
      for (let face = 0; face < this.quadCount; face++) order.set([face * 4, face * 4 + 1, face * 4 + 2, face * 4, face * 4 + 2, face * 4 + 3], face * 6);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, order, gl.STATIC_DRAW);
    }
    gl.bindVertexArray(null);
    return { array, buffer, faces };
  }

  private drop(chunk: Drawn) {
    for (const part of [chunk.solid, chunk.clear]) {
      if (part) {
        this.gl.deleteBuffer(part.buffer);
        this.gl.deleteVertexArray(part.array);
      }
    }
    chunk.solid = chunk.clear = null;
  }

  // Players

  /** Asks again as soon as the last answer is in, however long the way to the server is. */
  private async keepListening() {
    while (!this.ended) {
      if (!document.hidden) await this.listen();
      await new Promise((done) => window.setTimeout(done, document.hidden ? 500 : 90));
    }
  }

  private async listen() {
    let now: Now;
    try {
      now = await this.source.now();
    } catch {
      return;
    }
    if (this.ended) return;
    if (now.time !== null) this.time = now.time;
    const at = performance.now();
    for (const seen of now.players) {
      const have = this.figures.get(seen.name);
      if (!have) {
        const figure: Figure = { seen, from: seen, to: seen, since: at, at: [...seen.at], turn: [...seen.turn], body: seen.turn[0], stride: 0, speed: 0, skin: null, slim: false, trail: [], busy: 0 };
        this.figures.set(seen.name, figure);
        void this.dress(figure);
        continue;
      }
      // Far off all at once: it went there, it didn't walk.
      const jumped = Math.hypot(...seen.at.map((value, axis) => value - have.to.at[axis])) > 24 || seen.dimension !== have.seen.dimension;
      const newest = have.trail.at(-1)?.[0] ?? -1;
      const steps = (seen.trail ?? []).filter(([when]) => when > newest);
      // Its watch begins again when the world is opened anew.
      if (jumped || (seen.trail?.length && seen.trail.at(-1)![0] < newest)) have.trail = [];
      have.trail.push(...steps);
      if (have.trail.length > 60) have.trail.splice(0, have.trail.length - 60);
      have.from = jumped ? seen : { at: [...have.at], turn: [...have.turn] };
      have.to = seen;
      have.since = at;
      have.seen = seen;
    }
    for (const name of [...this.figures.keys()]) if (!now.players.some((player) => player.name === name)) this.figures.delete(name);
    if (this.mode.kind !== "fly") {
      const figure = this.figures.get(this.mode.name);
      if (!figure) this.mode = { kind: "fly" };
      else if (figure.seen.dimension !== this.place) void this.go(figure.seen.dimension);
    } else if (!this.touched) {
      // Somebody is on: that's what there is to see, wherever they are.
      const all = [...this.figures.values()];
      const first = all.find((figure) => figure.seen.dimension === this.place) ?? all[0];
      if (first) {
        this.follow(first.seen.name);
        this.touched = false;
      }
    }
    this.keepTime(now, at);
    this.notice(now, at);
    this.tell();
  }

  /** Works out which moment to show: just far enough back that the next step is always there. */
  private keepTime(now: Now, at: number) {
    const newest = Math.max(...now.players.map((player) => player.trail?.at(-1)?.[0] ?? -1), -1);
    const { watch } = this;
    if (newest < 0 || newest === watch.newest) return;
    if (watch.newest >= 0 && newest > watch.newest) {
      const gap = Math.max(at - watch.heard, newest - watch.newest);
      // Quick to wait longer when answers get slow, slow to trust them again.
      watch.gap += (Math.min(gap, 1500) - watch.gap) * (gap > watch.gap ? 0.5 : 0.05);
    } else watch.shown = newest;
    watch.newest = newest;
    watch.heard = at;
  }

  /** What changed around players: their arm swings, and it's fetched at once. */
  private notice(now: Now, at: number) {
    if (now.saves !== undefined && now.saves !== this.saves) {
      this.saves = now.saves;
      const near = [this.middle(), ...now.players.filter((player) => player.dimension === this.place).map((player) => player.at)];
      for (const chunk of this.chunks.values()) {
        if (near.some(([x, , z]) => Math.max(Math.abs((x >> 4) - chunk.x), Math.abs((z >> 4) - chunk.z)) <= 2)) chunk.asked = -1e9;
      }
    }
    const last = now.changes?.at(-1)?.number ?? 0;
    const first = this.noticed < 0;
    if (!first) {
      for (const change of now.changes ?? []) {
        if (change.number <= this.noticed) continue;
        let [who, best]: [Figure | null, number] = [null, 7];
        for (const figure of this.figures.values()) {
          if (figure.seen.dimension !== change.dimension) continue;
          const far = Math.hypot(...change.at.map((value, axis) => value + 0.5 - figure.at[axis] - (axis === 1 ? 1.6 : 0)));
          if (far < best) [who, best] = [figure, far];
        }
        if (who) who.busy = at + 900;
      }
    }
    this.noticed = last;
  }

  private async dress(figure: Figure) {
    const skin = await this.source.skin?.(figure.seen.name).catch(() => null);
    if (!skin || this.ended) return;
    const picture = new Image();
    picture.crossOrigin = "anonymous";
    picture.src = skin.url;
    try {
      await picture.decode();
    } catch {
      return;
    }
    if (this.ended || picture.width !== picture.height || picture.width < 64) return;
    figure.skin = this.small(picture);
    figure.slim = skin.slim;
  }

  private small(picture: TexImageSource): WebGLTexture {
    const gl = this.gl;
    const texture = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    return texture;
  }

  private walk(now: number, dt: number) {
    const { watch } = this;
    if (watch.newest >= 0) {
      const goal = watch.newest + (now - watch.heard) - Math.max(130, watch.gap * 1.6);
      watch.shown += dt * 1000;
      const off = goal - watch.shown;
      // A little faster or slower until it fits: nobody sees that, but they'd see a jump.
      watch.shown = Math.abs(off) > 2500 ? goal : watch.shown + off * Math.min(1, dt * 2);
    }
    for (const figure of this.figures.values()) {
      const was: [number, number, number] = [...figure.at];
      // Between the two steps the moment shown lies in, as the game itself does.
      const later = figure.trail.findIndex(([when]) => when > this.watch.shown);
      const [one, other] = later > 0 ? [figure.trail[later - 1], figure.trail[later]] : [figure.trail.at(later === 0 ? 0 : -1), undefined];
      if (one) {
        figure.from = { at: one[1], turn: one[2] };
        figure.to = other ? { at: other[1], turn: other[2] } : figure.from;
      }
      const part = !one ? Math.min(1, (now - figure.since) / 550) : other ? (this.watch.shown - one[0]) / Math.max(1, other[0] - one[0]) : 1;
      for (let axis = 0; axis < 3; axis++) figure.at[axis] = figure.from.at[axis] + (figure.to.at[axis] - figure.from.at[axis]) * part;
      figure.turn[0] = figure.from.turn[0] + turnBetween(figure.from.turn[0], figure.to.turn[0]) * part;
      figure.turn[1] = figure.from.turn[1] + (figure.to.turn[1] - figure.from.turn[1]) * part;
      const speed = Math.hypot(figure.at[0] - was[0], figure.at[2] - was[2]) / Math.max(dt, 0.001);
      figure.speed += (Math.min(speed, 8) - figure.speed) * Math.min(1, dt * 8);
      figure.stride += figure.speed * dt * 2.4;
      // The body follows the head once it's turned far enough, as in the game.
      const apart = turnBetween(figure.body, figure.turn[0]);
      const allowed = figure.speed > 0.4 ? 6 : 50;
      if (Math.abs(apart) > allowed) figure.body += (apart - Math.sign(apart) * allowed) * Math.min(1, dt * 10);
    }
  }

  // Moving about

  private leave() {
    this.touched = true;
    if (this.mode.kind === "fly") return;
    this.mode = { kind: "fly" };
    this.tell();
  }

  private controls() {
    const { canvas } = this;
    const on = <K extends keyof HTMLElementEventMap>(target: HTMLElement | Window, name: K, work: (event: HTMLElementEventMap[K]) => void, options?: AddEventListenerOptions) => {
      target.addEventListener(name, work as EventListener, options);
      this.off.push(() => target.removeEventListener(name, work as EventListener, options));
    };
    const fingers = new Map<number, [number, number]>();
    on(canvas, "pointerdown", (event) => {
      canvas.setPointerCapture(event.pointerId);
      fingers.set(event.pointerId, [event.clientX, event.clientY]);
      this.touched = true;
    });
    on(canvas, "pointermove", (event) => {
      const was = fingers.get(event.pointerId);
      if (!was) return;
      const [dx, dy] = [event.clientX - was[0], event.clientY - was[1]];
      if (fingers.size === 1) {
        // As in the game, whoever is watched: to the right looks right, down looks down.
        const pace = event.pointerType === "touch" ? 0.005 : 0.0042;
        this.around += dx * pace;
        // Going round somebody stops at the ground they stand on.
        const least = this.mode.kind === "follow" ? -Math.asin(Math.min(1, 1.1 / this.far)) : -1.5;
        this.down = Math.max(least, Math.min(1.5, this.down + dy * pace));
      } else {
        const other = [...fingers].find(([id]) => id !== event.pointerId)![1];
        const spread = Math.hypot(event.clientX - other[0], event.clientY - other[1]) - Math.hypot(was[0] - other[0], was[1] - other[1]);
        if (this.mode.kind === "follow") this.nearer(-spread * 0.02);
        else this.glide(-dx * 0.03, spread * 0.09, dy * 0.03);
      }
      fingers.set(event.pointerId, [event.clientX, event.clientY]);
    });
    const up = (event: PointerEvent) => void fingers.delete(event.pointerId);
    on(canvas, "pointerup", up);
    on(canvas, "pointercancel", up);
    on(canvas, "contextmenu", (event) => event.preventDefault());
    on(
      canvas,
      "wheel",
      (event) => {
        event.preventDefault();
        this.touched = true;
        if (this.mode.kind === "follow") this.nearer(event.deltaY * 0.01);
        else {
          this.leave();
          this.glide(0, -event.deltaY * 0.05, 0);
        }
      },
      { passive: false },
    );
    const typing = (event: KeyboardEvent) => (event.target as HTMLElement | null)?.closest?.("input, textarea, select, [contenteditable]");
    on(window, "keydown", (event) => {
      if (typing(event) || event.metaKey || event.ctrlKey || event.altKey || !MOVES[event.code]) return;
      event.preventDefault();
      this.keys.add(event.code);
      this.leave();
    });
    on(window, "keyup", (event) => void this.keys.delete(event.code));
    on(window, "blur", () => this.keys.clear());
  }

  private nearer(by: number) {
    this.far = Math.max(2.5, Math.min(60, this.far * (1 + Math.max(-0.4, Math.min(0.4, by * 0.15)))));
  }

  /** Moves the camera at once: sideways, the way it looks, and straight up. */
  private glide(side: number, ahead: number, up: number) {
    const [sa, ca, sd, cd] = [Math.sin(this.around), Math.cos(this.around), Math.sin(this.down), Math.cos(this.down)];
    this.camera[0] += -sa * cd * ahead - ca * side;
    this.camera[1] += -sd * ahead + up;
    this.camera[2] += ca * cd * ahead - sa * side;
  }

  private step(dt: number) {
    if (this.mode.kind !== "fly") {
      const figure = this.figures.get(this.mode.name);
      if (!figure) return;
      const [x, y, z] = figure.at;
      if (this.mode.kind === "eyes") {
        this.around = (figure.turn[0] * Math.PI) / 180;
        this.down = (figure.turn[1] * Math.PI) / 180;
        this.camera = [x, y + EYES, z];
        return;
      }
      if (!this.touched) this.around += dt * 0.05;
      const [sa, ca, sd, cd] = [Math.sin(this.around), Math.cos(this.around), Math.sin(this.down), Math.cos(this.down)];
      this.shownFar += (this.far - this.shownFar) * (1 - Math.exp(-dt * 16));
      // Their steps are smoothed, the finger never is: the camera goes round them with it, and
      // they stay in the middle.
      const [aim, fresh] = [[x, y + 1.3, z], !this.focus];
      if (!this.focus || Math.hypot(...aim.map((value, axis) => value - this.focus![axis])) > 24) this.focus = [aim[0], aim[1], aim[2]];
      const ease = 1 - Math.exp(-dt * 10);
      for (let axis = 0; axis < 3; axis++) this.focus[axis] += (aim[axis] - this.focus[axis]) * ease;
      const [fx, fy, fz] = this.focus;
      const target = [fx + sa * cd * this.shownFar, fy + sd * this.shownFar, fz - ca * cd * this.shownFar];
      if (fresh) {
        const way = target.map((value, axis) => this.camera[axis] - value);
        this.drift = Math.hypot(...way) > 80 ? null : [way[0], way[1], way[2]];
      }
      for (let axis = 0; axis < 3; axis++) {
        if (this.drift) this.drift[axis] *= 1 - ease;
        this.camera[axis] = target[axis] + (this.drift?.[axis] ?? 0);
      }
      return;
    }
    let [side, ahead, up] = this.push;
    for (const key of this.keys) {
      side += MOVES[key][0];
      ahead += MOVES[key][1];
      up += MOVES[key][2];
    }
    const pace = 16;
    const wanted = [side * pace, ahead * pace, up * pace * 0.8];
    for (let axis = 0; axis < 3; axis++) this.speed[axis] += (wanted[axis] - this.speed[axis]) * Math.min(1, dt * 9);
    // Ahead is along the ground, as flying is in the game; looking up and down doesn't climb.
    const [sa, ca] = [Math.sin(this.around), Math.cos(this.around)];
    this.camera[0] += (-sa * this.speed[1] - ca * this.speed[0]) * dt;
    this.camera[2] += (ca * this.speed[1] - sa * this.speed[0]) * dt;
    this.camera[1] = Math.max(-80, Math.min(420, this.camera[1] + this.speed[2] * dt));
  }

  // Drawing

  private draw = (now: number) => {
    if (this.ended) return;
    this.frame = requestAnimationFrame(this.draw);
    if (document.hidden) return;
    const dt = Math.min(0.1, (now - this.last) / 1000);
    this.last = now;
    // A device that can't keep up gets fewer pixels rather than fewer frames.
    this.slow += ((dt > 1 / 38 ? 1 : 0) - this.slow) * 0.02;
    if (this.slow > 0.6 && this.scale > 1) {
      this.scale = Math.max(1, this.scale - 0.25);
      this.slow = 0;
    }
    this.walk(now, dt);
    this.step(dt);
    this.shownTime += turnTime(this.shownTime, this.time) * Math.min(1, dt * 2);
    this.paint(now, Math.max(1, Math.round(this.canvas.clientWidth * this.scale)), Math.max(1, Math.round(this.canvas.clientHeight * this.scale)));
  };

  private lens(wide: number, tall: number): Mat {
    return multiply(perspective(this.fov(wide, tall), wide / tall, 0.1, this.options.reach * 40 + 400), looking(this.around, this.down));
  }

  private fov(wide: number, tall: number) {
    return this.options.still ? 0.86 : wide > tall ? 1.15 : 1.3;
  }

  private paint(now: number, wide: number, tall: number) {
    const { gl, canvas } = this;
    if (canvas.width !== wide || canvas.height !== tall) [canvas.width, canvas.height] = [wide, tall];
    gl.viewport(0, 0, wide, tall);
    const fov = this.fov(wide, tall);
    const edge = this.options.reach * 16;
    const turned = looking(this.around, this.down);
    const view = (this.view = this.lens(wide, tall));
    const light = skyAt(this.place, this.shownTime);

    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.BLEND);
    gl.disable(gl.CULL_FACE);
    gl.useProgram(this.sky.id);
    gl.uniformMatrix4fv(this.sky.at("turned"), false, turned);
    gl.uniform2f(this.sky.at("lens"), (Math.tan(fov / 2) * wide) / tall, Math.tan(fov / 2));
    gl.uniform3fv(this.sky.at("high"), light.high);
    gl.uniform3fv(this.sky.at("mist"), light.mist);
    gl.uniform3fv(this.sky.at("glow"), light.glow);
    gl.uniform3fv(this.sky.at("sun"), light.sun);
    gl.uniform1f(this.sky.at("night"), light.night);
    gl.bindVertexArray(null);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    if (!this.sheet) return;

    gl.enable(gl.DEPTH_TEST);
    // What a block wears over itself (grass over the side of dirt) is drawn in the same place.
    gl.depthFunc(gl.LEQUAL);
    gl.enable(gl.CULL_FACE);
    gl.depthMask(true);
    gl.clear(gl.DEPTH_BUFFER_BIT);
    const shine = (program: Program) => {
      gl.useProgram(program.id);
      gl.uniformMatrix4fv(program.at("view"), false, view);
      gl.uniform3fv(program.at("daylight"), light.day);
      gl.uniform3fv(program.at("mist"), light.mist);
      gl.uniform2f(program.at("mistFrom"), edge * 0.62, edge * 0.98);
    };
    shine(this.world);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.sheet);
    gl.uniform2fv(this.world.at("sheet"), this.size);
    gl.uniform1f(this.world.at("clear"), 0);
    const [cx, cy, cz] = this.camera;
    const shown: { chunk: Drawn; off: number }[] = [];
    for (const chunk of this.chunks.values()) {
      if (!chunk.solid && !chunk.clear) continue;
      if (visible(view, chunk.x * 16 - cx, chunk.low - 1 - cy, chunk.z * 16 - cz, chunk.high - chunk.low + 2)) shown.push({ chunk, off: Math.hypot(chunk.x * 16 + 8 - cx, chunk.z * 16 + 8 - cz) });
    }
    shown.sort((one, other) => one.off - other.off);
    const place = (chunk: Drawn, part: Part) => {
      const up = Math.min(1, (now - chunk.since) / 420);
      gl.uniform3f(this.world.at("offset"), chunk.x * 16 - cx, -cy, chunk.z * 16 - cz);
      gl.uniform1f(this.world.at("rise"), (1 - up) ** 3 * 10);
      gl.bindVertexArray(part.array);
      gl.drawElements(gl.TRIANGLES, part.faces * 6, gl.UNSIGNED_INT, 0);
    };
    for (const { chunk } of shown) if (chunk.solid) place(chunk, chunk.solid);
    this.drawPlayers(shine);
    gl.useProgram(this.world.id);
    gl.bindTexture(gl.TEXTURE_2D, this.sheet);
    gl.uniform1f(this.world.at("clear"), 1);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.disable(gl.CULL_FACE);
    gl.depthMask(false);
    for (const { chunk } of shown.reverse()) if (chunk.clear) place(chunk, chunk.clear);
    gl.depthMask(true);
    gl.bindVertexArray(null);
    this.nameThem(wide / this.scale, tall / this.scale);
  }

  private drawPlayers(shine: (program: Program) => void) {
    if (!this.figures.size) return;
    const { gl } = this;
    this.limbs ??= { wide: limbs(gl, false), slim: limbs(gl, true) };
    this.plain ??= this.small(plainSkin());
    shine(this.body);
    gl.uniform2f(this.body.at("lit0"), 1, 0.2);
    for (const figure of this.figures.values()) {
      if (figure.seen.dimension !== this.place || (this.mode.kind === "eyes" && this.mode.name === figure.seen.name)) continue;
      gl.bindTexture(gl.TEXTURE_2D, figure.skin ?? this.plain);
      const [x, y, z] = figure.at.map((value, axis) => value - this.camera[axis]);
      const swing = Math.sin(figure.stride) * Math.min(1, figure.speed / 4) * 0.9;
      const base = multiply(moved(x, y, z), around((-figure.body * Math.PI) / 180));
      for (const limb of this.limbs[figure.slim ? "slim" : "wide"]) {
        let turn = moved(...limb.joint);
        if (limb.swing === 0) {
          turn = multiply(turn, around((-turnBetween(figure.body, figure.turn[0]) * Math.PI) / 180));
          turn = multiply(turn, over((figure.turn[1] * Math.PI) / 180));
        } else {
          turn = multiply(turn, over(swing * limb.swing));
          // At work: the arm they use goes up and down, as when it hits something.
          if (limb.works && figure.busy > performance.now()) turn = multiply(turn, over(-1.15 - Math.sin(performance.now() / 48) * 0.45));
        }
        gl.uniformMatrix4fv(this.body.at("body"), false, multiply(base, turn));
        gl.bindVertexArray(limb.array);
        gl.drawArrays(gl.TRIANGLES, 0, limb.count);
      }
    }
    gl.bindVertexArray(null);
  }

  private nameThem(wide: number, tall: number) {
    if (!this.options.names) return;
    const names: { name: string; x: number; y: number; near: number }[] = [];
    for (const figure of this.figures.values()) {
      if (figure.seen.dimension !== this.place || (this.mode.kind === "eyes" && this.mode.name === figure.seen.name)) continue;
      const [x, y, z] = [figure.at[0] - this.camera[0], figure.at[1] + 2.2 - this.camera[1], figure.at[2] - this.camera[2]];
      const m = this.view;
      const w = m[3] * x + m[7] * y + m[11] * z + m[15];
      if (w < 0.2) continue;
      names.push({ name: figure.seen.name, x: (((m[0] * x + m[4] * y + m[8] * z + m[12]) / w) * 0.5 + 0.5) * wide, y: (0.5 - ((m[1] * x + m[5] * y + m[9] * z + m[13]) / w) * 0.5) * tall, near: w });
    }
    this.options.names(names);
  }

  /** Whether there's no land here or just ahead, because nobody has been there. */
  private atEdge(): boolean {
    if (this.mode.kind !== "fly") return false;
    const [x, , z] = this.camera;
    const unmade = (ahead: number) => {
      const [cx, cz] = [Math.floor(x - Math.sin(this.around) * ahead) >> 4, Math.floor(z + Math.cos(this.around) * ahead) >> 4];
      // Within what a server makes around a player (10 chunks): somebody is exploring it right now,
      // and it hasn't been saved yet.
      const explored = [...this.figures.values()].some(({ seen }) => seen.dimension === this.place && Math.hypot((seen.at[0] >> 4) - cx, (seen.at[2] >> 4) - cz) <= 9);
      return !explored && !!this.chunks.get(`${cx},${cz}`)?.unmade;
    };
    return unmade(0) || unmade(32);
  }

  private tell() {
    const drawn = [...this.chunks.values()].some((chunk) => chunk.since);
    const told: Told = { players: [...this.figures.keys()].sort(), mode: this.mode, places: this.places, place: this.place, loading: !drawn && !this.problem, edge: drawn && this.atEdge(), problem: this.problem };
    const text = JSON.stringify(told);
    if (text === this.lastTold || this.ended) return;
    this.lastTold = text;
    this.options.told(told);
  }
}

/** Sideways, ahead and up for each key. */
const MOVES: Record<string, [number, number, number]> = {
  KeyW: [0, 1, 0],
  KeyS: [0, -1, 0],
  KeyA: [-1, 0, 0],
  KeyD: [1, 0, 0],
  ArrowUp: [0, 1, 0],
  ArrowDown: [0, -1, 0],
  ArrowLeft: [-1, 0, 0],
  ArrowRight: [1, 0, 0],
  Space: [0, 0, 1],
  KeyE: [0, 0, 1],
  ShiftLeft: [0, 0, -1],
  KeyQ: [0, 0, -1],
};

function turnBetween(from: number, to: number): number {
  return ((((to - from) % 360) + 540) % 360) - 180;
}

function turnTime(from: number, to: number): number {
  return ((((to - from) % 24000) + 36000) % 24000) - 12000;
}

function mix(one: number[], other: number[], part: number): number[] {
  return one.map((value, index) => value + (other[index] - value) * part);
}

/** The light and the sky of a place at a time of its day (0 is sunrise, 6000 noon). */
export function skyAt(place: string, time: number) {
  if (place === "minecraft:the_nether") return { day: [0.62, 0.5, 0.44], high: [0.2, 0.04, 0.03], mist: [0.2, 0.05, 0.04], glow: [0, 0, 0], sun: [0, -1, 0], night: 0 };
  if (place === "minecraft:the_end") return { day: [0.66, 0.62, 0.72], high: [0.05, 0.03, 0.08], mist: [0.09, 0.06, 0.12], glow: [0, 0, 0], sun: [0, -1, 0], night: 0 };
  const angle = (time / 24000) * Math.PI * 2;
  const height = Math.sin(angle);
  const day = Math.max(0, Math.min(1, height * 2.4 + 0.5));
  const low = Math.max(0, 1 - Math.abs(height) * 3.2);
  return {
    day: mix(mix([0.27, 0.3, 0.46], [1, 1, 0.98], day), [1, 0.76, 0.58], low * 0.45),
    high: mix([0.02, 0.03, 0.07], [0.42, 0.63, 0.98], day),
    mist: mix(mix([0.05, 0.06, 0.12], [0.73, 0.84, 1], day), [0.93, 0.58, 0.38], low * 0.6),
    glow: [0.75 * low, 0.32 * low, 0.1 * low],
    sun: [Math.cos(angle), height, 0],
    night: 1 - day,
  };
}

/** Whether a chunk's box could be on the screen, given from the camera. */
export function visible(m: Mat, x: number, y: number, z: number, tall: number): boolean {
  const out = [0, 0, 0, 0, 0];
  for (let corner = 0; corner < 8; corner++) {
    const [px, py, pz] = [x + (corner & 1) * 16, y + ((corner >> 1) & 1) * tall, z + (corner >> 2) * 16];
    const [cx, cy, w] = [m[0] * px + m[4] * py + m[8] * pz + m[12], m[1] * px + m[5] * py + m[9] * pz + m[13], m[3] * px + m[7] * py + m[11] * pz + m[15]];
    if (cx < -w) out[0]++;
    if (cx > w) out[1]++;
    if (cy < -w) out[2]++;
    if (cy > w) out[3]++;
    if (w < 0) out[4]++;
  }
  return out.every((count) => count < 8);
}

interface Program {
  id: WebGLProgram;
  at: (name: string) => WebGLUniformLocation | null;
}

function program(gl: WebGL2RenderingContext, vertex: string, fragment: string): Program {
  const id = gl.createProgram()!;
  for (const [kind, text] of [
    [gl.VERTEX_SHADER, vertex],
    [gl.FRAGMENT_SHADER, fragment],
  ] as const) {
    const shader = gl.createShader(kind)!;
    gl.shaderSource(shader, text);
    gl.compileShader(shader);
    gl.attachShader(id, shader);
  }
  gl.linkProgram(id);
  if (!gl.getProgramParameter(id, gl.LINK_STATUS) && !gl.isContextLost()) throw new Error(`Couldn't get the graphics ready: ${gl.getProgramInfoLog(id) || "no reason given"}`);
  const known = new Map<string, WebGLUniformLocation | null>();
  return {
    id,
    at: (name) => {
      if (!known.has(name)) known.set(name, gl.getUniformLocation(id, name));
      return known.get(name)!;
    },
  };
}

const moved = (x: number, y: number, z: number): Mat => new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1]);
const around = (angle: number): Mat => {
  const [s, c] = [Math.sin(angle), Math.cos(angle)];
  return new Float32Array([c, 0, -s, 0, 0, 1, 0, 0, s, 0, c, 0, 0, 0, 0, 1]);
};
const over = (angle: number): Mat => {
  const [s, c] = [Math.sin(angle), Math.cos(angle)];
  return new Float32Array([1, 0, 0, 0, 0, c, s, 0, 0, -s, c, 0, 0, 0, 0, 1]);
};

interface Limb {
  array: WebGLVertexArrayObject;
  count: number;
  joint: [number, number, number];
  /** Which way it swings when walking; 0 is the head, which looks. */
  swing: number;
  /** The arm they break and place blocks with: the right one. */
  works: boolean;
}

/** A player's parts, looking south, with the skin's outer layer a little further out. */
function limbs(gl: WebGL2RenderingContext, slim: boolean): Limb[] {
  const px = 1.8 / 32;
  const arm = slim ? 3 : 4;
  type Box = { size: [number, number, number]; at: [number, number, number]; uv: [number, number]; grow: number };
  const make = (joint: [number, number, number], swing: number, boxes: Box[]): Limb => {
    const data: number[] = [];
    for (const { size, at, uv, grow } of boxes) {
      const [w, h, d] = size;
      const [x0, y0, z0, x1, y1, z1] = [at[0] - grow, at[1] - grow, at[2] - grow, at[0] + w + grow, at[1] + h + grow, at[2] + d + grow].map((value) => value * px);
      const [u, v] = uv;
      // Looking south: the player's right is west.
      const sides: [number[][], [number, number, number, number], number][] = [
        [[[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]], [u + d, v + d, w, h], 0.8],
        [[[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]], [u + 2 * d + w, v + d, w, h], 0.8],
        [[[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]], [u, v + d, d, h], 0.66],
        [[[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]], [u + d + w, v + d, d, h], 0.66],
        [[[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]], [u + d, v, w, d], 1],
        [[[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]], [u + d + w, v, w, d], 0.55],
      ];
      for (const [corners, [su, sv, sw, sh], shade] of sides) {
        const spots = [[su, sv], [su, sv + sh], [su + sw, sv + sh], [su + sw, sv]];
        for (const index of [0, 1, 2, 0, 2, 3]) data.push(...corners[index], ...spots[index], shade);
      }
    }
    const array = gl.createVertexArray()!;
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.STATIC_DRAW);
    for (const [slot, count, offset] of [[0, 3, 0], [1, 2, 12], [2, 1, 20]]) {
      gl.enableVertexAttribArray(slot);
      gl.vertexAttribPointer(slot, count, gl.FLOAT, false, 24, offset);
    }
    gl.bindVertexArray(null);
    return { array, count: data.length / 6, joint: joint.map((value) => value * px) as [number, number, number], swing, works: joint[0] < 0 && joint[1] > 18 };
  };
  const pair = (size: [number, number, number], at: [number, number, number], inner: [number, number], outer: [number, number], grow = 0.25): Box[] => [
    { size, at, uv: inner, grow: 0 },
    { size, at, uv: outer, grow },
  ];
  return [
    make([0, 24, 0], 0, pair([8, 8, 8], [-4, 0, -4], [0, 0], [32, 0], 0.5)),
    make([0, 12, 0], 0.0001, pair([8, 12, 4], [-4, 0, -2], [16, 16], [16, 32])),
    make([-4, 22, 0], 1, pair([arm, 12, 4], [-arm, -10, -2], [40, 16], [40, 32])),
    make([4, 22, 0], -1, pair([arm, 12, 4], [0, -10, -2], [32, 48], [48, 48])),
    make([-2, 12, 0], -1, pair([4, 12, 4], [-2, -12, -2], [0, 16], [0, 32])),
    make([2, 12, 0], 1, pair([4, 12, 4], [-2, -12, -2], [16, 48], [0, 48])),
  ];
}

/** Somebody whose skin isn't known: in Wisp's colours, with eyes to tell which way they look. */
function plainSkin(): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [64, 64];
  const pen = canvas.getContext("2d")!;
  const fill = (colour: string, ...box: [number, number, number, number]) => {
    pen.fillStyle = colour;
    pen.fillRect(...box);
  };
  fill("#efe3cc", 0, 0, 32, 16);
  fill("#3a2a24", 9, 11, 2, 3);
  fill("#3a2a24", 13, 11, 2, 3);
  fill("#b23a2c", 16, 16, 24, 16);
  fill("#d8c7a8", 40, 16, 16, 16);
  fill("#d8c7a8", 32, 48, 16, 16);
  fill("#4a332b", 0, 16, 16, 16);
  fill("#4a332b", 16, 48, 16, 16);
  return canvas;
}

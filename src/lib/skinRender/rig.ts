// The player's model for still renders, the way the game builds a player, in skin pixels. Arms and
// legs are each two blocks of 6 that can bend at the elbow and knee, as posed renders do; straight,
// they're the game's limbs exactly. Feet stand at y = 0 and the player faces +z (the camera's side),
// so the player's right hand is on the -x side.

export type SkinModel = "classic" | "slim";
export type PartName = "head" | "body" | "rightArm" | "rightForearm" | "leftArm" | "leftForearm" | "rightLeg" | "rightShin" | "leftLeg" | "leftShin";

/** Degrees. `x` swings forward, `y` turns to the player's left, `z` tips or lifts outward. */
export interface Turn {
  x?: number;
  y?: number;
  z?: number;
}

/**
 * A pose. Parts turn about their joints: the body at the hips (carrying the head and arms), the head
 * at the neck, arms at the shoulders, legs at the hips. Meanings, for every part:
 * - `x`: forward. The head nods down, the body leans forward, an arm or leg swings forward.
 * - `y`: toward the player's left (the viewer's right while they face the camera).
 * - `z`: the head and body tip toward the player's left shoulder; an arm or leg lifts outward.
 * Elbows bend the forearm forward, knees bend the shin back, in degrees.
 */
export interface Pose {
  /** Where the whole player is, in skin pixels. */
  at?: [number, number, number];
  /** The whole player, about the point between its feet. */
  turn?: Turn;
  body?: Turn;
  head?: Turn;
  rightArm?: Turn;
  leftArm?: Turn;
  rightLeg?: Turn;
  leftLeg?: Turn;
  rightElbow?: number;
  leftElbow?: number;
  rightKnee?: number;
  leftKnee?: number;
  /** Sinks the head into the shoulders (negative) or lifts it, in pixels, as posed renders do. */
  neck?: number;
  /** Something in one hand (the scene says what). */
  held?: Held;
}

/**
 * How an item sits in the fist. Untouched, its handle runs through the fist front to back and it
 * points straight out of the fist's front, flat side to the arm's side.
 * - `x`: tips the item toward the elbow (up, with the arm hanging).
 * - `y`: swings it toward the player's left.
 * - `z`: rolls it about its own length.
 */
export interface Held {
  hand: "right" | "left";
  turn?: Turn;
}

/**
 * An item as a flat picture built from blocks, one block for each of its pixels, the way the game
 * draws held items.
 */
export interface Item {
  sprite: ImageData;
  /** Where the hand holds it and where it points to, in the picture's pixels from its top left. */
  grip: [number, number];
  tip: [number, number];
  /** How big each of its blocks is, in skin pixels. */
  pixel: number;
  /** How many blocks thick it is. */
  depth: number;
}

export interface Part {
  name: PartName;
  /** The block's lowest corner and size, standing, in skin pixels. */
  min: [number, number, number];
  size: [number, number, number];
  /** Where the whole limb's base layer and outer layer start on the 64×64 skin. */
  uv: [number, number];
  overlayUv: [number, number];
  /** The whole limb's height, and how far below its top this block starts (0 for an upper half). */
  limbHeight: number;
  rowStart: number;
}

/** The ten blocks of a standing player. Arms are 3 wide on slim skins. */
export function parts(model: SkinModel): Part[] {
  const arm = model === "slim" ? 3 : 4;
  const whole = (name: PartName, min: [number, number, number], size: [number, number, number], uv: [number, number], overlayUv: [number, number]): Part => ({
    name,
    min,
    size,
    uv,
    overlayUv,
    limbHeight: size[1],
    rowStart: 0,
  });
  // A limb of 12 as two blocks of 6: the upper from its top, the lower beneath.
  const limb = (upper: PartName, lower: PartName, x: number, y: number, width: number, uv: [number, number], overlayUv: [number, number]): Part[] => [
    { name: upper, min: [x, y + 6, -2], size: [width, 6, 4], uv, overlayUv, limbHeight: 12, rowStart: 0 },
    { name: lower, min: [x, y, -2], size: [width, 6, 4], uv, overlayUv, limbHeight: 12, rowStart: 6 },
  ];
  return [
    whole("head", [-4, 24, -4], [8, 8, 8], [0, 0], [32, 0]),
    whole("body", [-4, 12, -2], [8, 12, 4], [16, 16], [16, 32]),
    ...limb("rightArm", "rightForearm", -4 - arm, 12, arm, [40, 16], [40, 32]),
    ...limb("leftArm", "leftForearm", 4, 12, arm, [32, 48], [48, 48]),
    ...limb("rightLeg", "rightShin", -4, 0, 4, [0, 16], [0, 32]),
    ...limb("leftLeg", "leftShin", 0, 0, 4, [16, 48], [0, 48]),
  ];
}

// ── 4×4 matrices, column-major (as WebGL takes them) ──

export type Mat4 = Float32Array;

export function identity(): Mat4 {
  const m = new Float32Array(16);
  m[0] = m[5] = m[10] = m[15] = 1;
  return m;
}

export function multiply(a: Mat4, b: Mat4): Mat4 {
  const out = new Float32Array(16);
  for (let column = 0; column < 4; column++) {
    for (let row = 0; row < 4; row++) {
      let sum = 0;
      for (let k = 0; k < 4; k++) sum += a[k * 4 + row] * b[column * 4 + k];
      out[column * 4 + row] = sum;
    }
  }
  return out;
}

export function translation(x: number, y: number, z: number): Mat4 {
  const m = identity();
  m[12] = x;
  m[13] = y;
  m[14] = z;
  return m;
}

const RAD = Math.PI / 180;

function rotX(degrees: number): Mat4 {
  const c = Math.cos(degrees * RAD);
  const s = Math.sin(degrees * RAD);
  const m = identity();
  m[5] = c;
  m[6] = s;
  m[9] = -s;
  m[10] = c;
  return m;
}

function rotY(degrees: number): Mat4 {
  const c = Math.cos(degrees * RAD);
  const s = Math.sin(degrees * RAD);
  const m = identity();
  m[0] = c;
  m[2] = -s;
  m[8] = s;
  m[10] = c;
  return m;
}

function rotZ(degrees: number): Mat4 {
  const c = Math.cos(degrees * RAD);
  const s = Math.sin(degrees * RAD);
  const m = identity();
  m[0] = c;
  m[1] = s;
  m[4] = -s;
  m[5] = c;
  return m;
}

/** A rigid transform's inverse (rotation and translation only). */
export function invertRigid(m: Mat4): Mat4 {
  const out = identity();
  // The rotation's transpose…
  for (let row = 0; row < 3; row++) for (let column = 0; column < 3; column++) out[column * 4 + row] = m[row * 4 + column];
  // …and the translation turned back.
  const [tx, ty, tz] = [m[12], m[13], m[14]];
  out[12] = -(out[0] * tx + out[4] * ty + out[8] * tz);
  out[13] = -(out[1] * tx + out[5] * ty + out[9] * tz);
  out[14] = -(out[2] * tx + out[6] * ty + out[10] * tz);
  return out;
}

export function transformPoint(m: Mat4, [x, y, z]: [number, number, number]): [number, number, number] {
  return [m[0] * x + m[4] * y + m[8] * z + m[12], m[1] * x + m[5] * y + m[9] * z + m[13], m[2] * x + m[6] * y + m[10] * z + m[14]];
}

/**
 * A joint's turn as a matrix: yaw, then pitch, then roll, each with the signs `Turn` describes.
 * `limb` is the side for arms and legs (-1 right, +1 left), whose `x` swings the hanging end forward
 * and whose `z` lifts it outward; the head and body (limb 0) nod and tip.
 */
function joint(turn: Turn | undefined, limb: -1 | 0 | 1): Mat4 {
  const x = turn?.x ?? 0;
  const y = turn?.y ?? 0;
  const z = turn?.z ?? 0;
  // Hanging parts point down, so swinging forward is the opposite turn about x to nodding down.
  const pitch = limb === 0 ? rotX(x) : rotX(-x);
  // The head and body tip toward +x (the player's left); a limb lifts away from the body.
  const roll = limb === 0 ? rotZ(-z) : rotZ(limb * z);
  return multiply(multiply(rotY(y), pitch), roll);
}

function about(pivot: [number, number, number], rotation: Mat4): Mat4 {
  return multiply(multiply(translation(...pivot), rotation), translation(-pivot[0], -pivot[1], -pivot[2]));
}

/** Each part's transform from its standing place to where the pose puts it. */
export function posed(pose: Pose, model: SkinModel): Record<PartName, Mat4> {
  const at = pose.at ?? [0, 0, 0];
  const root = multiply(translation(...at), joint(pose.turn, 0));
  const body = multiply(root, about([0, 12, 0], joint(pose.body, 0)));
  // The game turns arms 1 pixel in from their middle, 2 below the shoulder (2.5 on slim arms).
  const shoulderY = model === "slim" ? 21.5 : 22;
  const rightArm = multiply(body, about([-5, shoulderY, 0], joint(pose.rightArm, -1)));
  const leftArm = multiply(body, about([5, shoulderY, 0], joint(pose.leftArm, 1)));
  const rightLeg = multiply(root, about([-2, 12, 0], joint(pose.rightLeg, -1)));
  const leftLeg = multiply(root, about([2, 12, 0], joint(pose.leftLeg, 1)));
  // Elbows and knees bend about the limb's middle: bent square, the two blocks meet as an L with
  // no gap on the outside.
  const elbow = (degrees = 0) => about([0, 18, 0], rotX(-degrees));
  const knee = (degrees = 0) => about([0, 6, 0], rotX(degrees));
  return {
    body,
    head: multiply(multiply(body, translation(0, pose.neck ?? 0, 0)), about([0, 24, 0], joint(pose.head, 0))),
    rightArm,
    rightForearm: multiply(rightArm, elbow(pose.rightElbow)),
    leftArm,
    leftForearm: multiply(leftArm, elbow(pose.leftElbow)),
    rightLeg,
    rightShin: multiply(rightLeg, knee(pose.rightKnee)),
    leftLeg,
    leftShin: multiply(leftLeg, knee(pose.leftKnee)),
  };
}

/**
 * Where a held item goes: from the item's own space (skin pixels, its picture's bottom left corner at
 * the origin, its thickness from z = 0 up) to the world.
 */
export function heldTransform(pose: Pose, model: SkinModel, item: Item): Mat4 | null {
  const held = pose.held;
  if (!held) return null;
  const forearm = held.hand === "right" ? "rightForearm" : "leftForearm";
  const part = parts(model).find((p) => p.name === forearm) as Part;
  const size = item.sprite.width;
  // The picture's grip (y up), at the middle of its pixel and of the item's thickness.
  const grip: [number, number, number] = [(item.grip[0] + 0.5) * item.pixel, (size - item.grip[1] - 0.5) * item.pixel, (item.depth * item.pixel) / 2];
  const along = [item.tip[0] - item.grip[0], item.grip[1] - item.tip[1]];
  const length = Math.hypot(along[0], along[1]) || 1;
  const [ax, ay] = [along[0] / length, along[1] / length];
  // Turn the picture so its length points out of the fist's front (+z), its flat side faces the
  // arm's outside (-x) and the side across its length goes up the arm (+y).
  const lay = identity();
  // Columns are where the item's x, y and z go: x = a·along + p·across, with across = (-ay, ax).
  lay[0] = 0;
  lay[1] = -ay;
  lay[2] = ax;
  lay[4] = 0;
  lay[5] = ax;
  lay[6] = ay;
  lay[8] = -1;
  lay[9] = 0;
  lay[10] = 0;
  const turn = held.turn;
  const fit = multiply(multiply(rotY(turn?.y ?? 0), rotX(-(turn?.x ?? 0))), rotZ(turn?.z ?? 0));
  // The fist: the middle of the forearm's end, a pixel up inside it.
  const fist = translation(part.min[0] + part.size[0] / 2, part.min[1] + 1, 0);
  const placed = multiply(multiply(fist, fit), multiply(lay, translation(-grip[0], -grip[1], -grip[2])));
  return multiply(posed(pose, model)[forearm], placed);
}

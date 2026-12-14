// The poses Wisp renders players in, each with the camera that frames it. Each was fitted to a
// reference render the user picked: block corners marked on the picture, then the pose and camera
// solved so the model's corners land on them. Units are skin pixels; the player stands or sits on
// the ground at y = 0 and faces +z (the camera's side), so +x is the player's left.

import type { ItemName } from "./items";
import type { Pose } from "./rig";
import type { Camera } from "./render";

export type PoseName = "glance" | "tilt" | "shoulder" | "lounge" | "wave" | "table";

export interface Shot {
  pose: Pose;
  camera: Camera;
  /** Width over height of the reference's frame. */
  aspect: number;
  /** What the pose holds (`pose.held` says how). */
  item?: ItemName;
  /** The table the player sits at: its top's height and its back edge's z, nearest the player. */
  table?: { top: number; edge: number };
  /** How Native's Home shows the pose, standing on or behind its play box. */
  home: HomeShot;
}

export interface HomeShot {
  /** The shot's camera, level, turned and narrowed so the player fills the frame. */
  camera: Camera;
  aspect: number;
  /** How far down the frame (0 top, 1 bottom) the play box's top edge goes. */
  line: number;
  /**
   * The play box as the scene sees it, for a player sitting at it or reaching out over it: a top at
   * this height whose back edge is at this z, hiding what is under it and taking their shadow. Without
   * one the player stands behind the box, which cuts them off at the hips (`line`).
   */
  stand?: { top: number; edge: number };
}

export const SHOTS: Record<PoseName, Shot> = {
  // Head and shoulders from high above: standing upright, head tipped back to look up into the camera.
  glance: {
    pose: {
      turn: { y: -59.6 },
      head: { x: -36.5, y: 29.8, z: -11.8 },
      rightArm: { z: 3.0 },
      leftArm: { x: 7.4, z: 25.9 },
    },
    camera: { eye: [0.77, 96.39, 43.97], target: [-0.24, 26.79, 1.74], fov: 14.7, roll: 1.0 },
    aspect: 1.0,
    home: { camera: { eye: [0.77, 96.39, 43.97], target: [0.58, 27.87, 0.01], fov: 11.72 }, aspect: 0.799, line: 1.0001 },
  },
  // From a little below: body turned to show its right side, head tilted, arms down.
  tilt: {
    pose: {
      turn: { y: 60.1 },
      body: { x: 4.7, z: -9.7 },
      head: { x: -20.2, y: -39.6, z: 3.7 },
      rightArm: { x: -16.8, z: -7.8 },
      leftArm: { z: 3.0 },
    },
    camera: { eye: [-0.36, 26.55, 61.62], target: [-0.36, 23.57, 12.27], fov: 30.0, roll: -1.3 },
    aspect: 1.0,
    home: { camera: { eye: [-0.36, 26.55, 61.62], target: [-0.82, 24.78, 12.21], fov: 19.12 }, aspect: 0.7, line: 1.0001 },
  },
  // Close and wide from chest height: arm out toward the camera, the blade in its fist coming at the lens, head bent to look down at it.
  shoulder: {
    pose: {
      turn: { y: 20.1 },
      body: { x: 0.3, z: 2.6 },
      head: { x: 32.6, y: -8.7, z: 7.6 },
      rightArm: { x: 55.0, y: -12.0, z: 20.0 },
      leftArm: { x: -34.0, z: 36.9 },
      held: { hand: "right", turn: { x: -40.4, y: -41.0, z: -25.1 } },
    },
    camera: { eye: [-7.51, 19.23, 23.64], target: [-7.51, 20.5, 17.69], fov: 75.0, roll: 1.2 },
    aspect: 1.601,
    item: "duskCleaver",
    home: { camera: { eye: [-7.51, 19.23, 23.64], target: [-7.51, 20.5, 17.69], fov: 53.56, shift: [-0.4082, -0.0509] }, aspect: 2.65, line: 0.9458, stand: { top: 14.0, edge: 3.5 } },
  },
  // Sitting on the ground, legs out, leaning back on the right hand.
  lounge: {
    pose: {
      at: [0.0, -10.0, 0.0],
      turn: { y: 40.0 },
      body: { x: -29.6, z: 4.9 },
      head: { x: 8.1, y: 3.0, z: -5.0 },
      rightArm: { x: -39.9, z: -8.7 },
      leftArm: { x: 29.4, z: -11.2 },
      rightLeg: { x: 90.0, z: 2.0 },
      leftLeg: { x: 90.0, z: 2.0 },
    },
    camera: { eye: [8.82, 17.33, 90.31], target: [8.82, 15.45, 1.34], fov: 25.0 },
    aspect: 1.6,
    home: { camera: { eye: [8.82, 17.33, 90.31], target: [0.91, 10.53, 1.94], fov: 16.21 }, aspect: 0.895, line: 0.8681, stand: { top: 0.0, edge: -4.0 } },
  },
  // Shy: body turned away, head turned back to the camera and bowed, one hand up at the side of the head.
  wave: {
    pose: {
      turn: { y: 40.0 },
      body: { x: -1.3, z: -4.6 },
      head: { x: 6.9, y: -44.8, z: 2.3 },
      rightArm: { x: 12.4, z: 6.5 },
      leftArm: { x: 94.1, y: 87.0, z: -28.5 },
      rightElbow: -9.9,
      leftElbow: 99.2,
    },
    camera: { eye: [0.33, 13.62, 125.72], target: [0.33, 16.79, 0.0], fov: 20.0, roll: -5.6 },
    aspect: 1.778,
    home: { camera: { eye: [0.33, 13.62, 125.72], target: [0.11, 23.84, 0.37], fov: 8.98 }, aspect: 0.975, line: 1.0001 },
  },
  // Sitting at a table: one forearm flat on it, the other propping up the head, which slumps onto the fist.
  table: {
    pose: {
      at: [-1.03, 2.03, -5.3],
      body: { x: 1.8, y: 4.6, z: 9.7 },
      head: { x: 21.0, y: -28.3, z: 7.8 },
      rightArm: { x: 51.9, y: -21.1, z: -8.8 },
      leftArm: { x: 81.8, y: -41.3, z: 23.1 },
      rightLeg: { x: 85.0 },
      leftLeg: { x: 85.0 },
      rightElbow: 31.6,
      leftElbow: 100.5,
      rightKnee: 85.0,
      leftKnee: 85.0,
    },
    camera: { eye: [-2.09, 28.24, 37.65], target: [-0.77, 25.7, 2.29], fov: 35.0, roll: -0.6 },
    aspect: 1.0,
    table: { top: 20.0, edge: -2.72 },
    home: { camera: { eye: [-1.43, 28.24, 37.65], target: [-1.43, 27.41, 2.22], fov: 25.25 }, aspect: 1.164, line: 0.9014, stand: { top: 20.0, edge: -2.72 } },
  },
};

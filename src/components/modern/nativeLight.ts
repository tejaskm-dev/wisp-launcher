import type { NativeView } from "../../data/types";
import type { Lighting } from "../../lib/skinRender/render";

// The light each of Native's worlds throws on the player in front of it. The world is behind the
// player, so its sun or moon is behind them too (z below 0) and rims them; the sky at the viewer's
// back fills their front. +x is the picture's right. The surface is the dark play box under them.
const BOX: [number, number, number] = [0.07, 0.075, 0.085];

export const NATIVE_LIGHT: Record<NativeView, Lighting> = {
  // Sunset low over the river, a little left of centre; a pink and lilac sky.
  river: {
    skyTop: [0.42, 0.42, 0.68],
    skyHorizon: [0.95, 0.62, 0.5],
    skyBottom: [0.12, 0.16, 0.07],
    surface: BOX,
    exposure: 1.05,
    lights: [
      { dir: [-0.62, 0.2, -0.76], color: [3.6, 1.7, 0.7], spread: 5 },
      { dir: [0.25, 0.55, 0.8], color: [0.72, 0.56, 0.78], spread: 22 },
    ],
  },
  // A misty sunrise behind the birches: soft, warm behind and lilac in front.
  birch: {
    skyTop: [0.55, 0.52, 0.72],
    skyHorizon: [0.95, 0.78, 0.72],
    skyBottom: [0.16, 0.2, 0.12],
    surface: BOX,
    exposure: 1.0,
    lights: [
      { dir: [0.08, 0.3, -0.95], color: [2.3, 1.7, 1.25], spread: 14 },
      { dir: [-0.2, 0.65, 0.73], color: [1.1, 1.05, 1.15], spread: 25 },
    ],
  },
  // A full moon high over the canyon, and a lantern's warm light from the right.
  mesa: {
    skyTop: [0.05, 0.07, 0.17],
    skyHorizon: [0.12, 0.15, 0.3],
    skyBottom: [0.16, 0.09, 0.05],
    surface: BOX,
    exposure: 1.0,
    lights: [
      { dir: [-0.35, 0.75, -0.55], color: [0.7, 0.85, 1.35], spread: 4 },
      { dir: [0.88, 0.12, 0.45], color: [2.1, 1.0, 0.38], spread: 10 },
      { dir: [-0.3, 0.6, 0.75], color: [0.16, 0.2, 0.4], spread: 25 },
    ],
  },
  // Dusk over the frozen lake: a pink glow behind, cold light in front, the cabin's warmth to the right.
  snow: {
    skyTop: [0.32, 0.27, 0.52],
    skyHorizon: [0.85, 0.62, 0.75],
    skyBottom: [0.55, 0.56, 0.68],
    surface: BOX,
    exposure: 1.05,
    lights: [
      { dir: [0.15, 0.25, -0.95], color: [1.7, 1.1, 1.4], spread: 10 },
      { dir: [-0.4, 0.68, 0.6], color: [0.62, 0.68, 1.05], spread: 22 },
      { dir: [0.85, 0.2, 0.45], color: [1.1, 0.62, 0.26], spread: 12 },
    ],
  },
  // Midday sun high and in front on the left; blue sky above, bright sand below.
  coast: {
    skyTop: [0.38, 0.58, 0.95],
    skyHorizon: [0.72, 0.86, 0.95],
    skyBottom: [0.72, 0.66, 0.5],
    surface: BOX,
    exposure: 1.0,
    lights: [{ dir: [-0.45, 0.8, 0.42], color: [3.2, 3.0, 2.72], spread: 3 }],
  },
};

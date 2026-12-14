// A skin's outer layer as blocks for the renderer: every outer-layer pixel becomes a block half a
// pixel thick standing off its face, as players expect hair, hoods and sleeves to look in renders.
// Each part is a grid of half-pixel cells: its base box fills the middle, and the outer layer is the
// one-cell shell around it. The renderer reads the base box's colours straight from the skin; the
// shell's colours are kept here, packed into one 3D texture for all six parts.

import { parts, type Item, type Part, type PartName, type SkinModel } from "./rig";

export interface ShellAtlas {
  /** RGBA, x fastest: the shell's colours, alpha 255 where there's a block. */
  data: Uint8Array;
  size: [number, number, number];
  /** Where each part's grid starts in the atlas (cells). */
  offsets: Record<PartName, [number, number, number]>;
  /** Where a held item's grid starts, when there is one. */
  item?: [number, number, number];
}

type Face = "top" | "bottom" | "right" | "front" | "left" | "back";

/**
 * The skin pixel a point on a box face shows. `q` is the point in the box's own pixels (0 to size
 * on each axis, from its lowest corner). The layout is the game's: right side, front, left side and
 * back in a row, top and bottom above; the player faces +z, so their right side is the -x face.
 */
export function facePixel(face: Face, [u, v]: [number, number], [w, h, d]: [number, number, number], q: [number, number, number]): [number, number] {
  const cell = (value: number, size: number) => Math.min(size - 1, Math.max(0, Math.floor(value)));
  const x = cell(q[0], w);
  const y = cell(h - q[1], h);
  const z = cell(q[2], d);
  switch (face) {
    case "front":
      return [u + d + x, v + d + y];
    case "back":
      return [u + 2 * d + w + (w - 1 - x), v + d + y];
    case "right":
      return [u + z, v + d + y];
    case "left":
      return [u + d + w + (d - 1 - z), v + d + y];
    case "top":
      return [u + d + x, v + z];
    case "bottom":
      return [u + d + w + x, v + z];
  }
}

/** The grid of one part: its block in pixels, doubled, plus one shell cell each side. */
export function gridSize(part: Part): [number, number, number] {
  return [part.size[0] * 2 + 2, part.size[1] * 2 + 2, part.size[2] * 2 + 2];
}

/** A held item's grid: a cell for each of its picture's pixels, `depth` cells thick. */
export function itemGridSize(item: Item): [number, number, number] {
  return [item.sprite.width, item.sprite.height, item.depth];
}

export function buildShells(skin: ImageData, model: SkinModel, item?: Item): ShellAtlas {
  const list = parts(model);
  const sizes = list.map(gridSize);
  const all = item ? [...sizes, itemGridSize(item)] : sizes;
  const size: [number, number, number] = [all.reduce((sum, s) => sum + s[0], 0), Math.max(...all.map((s) => s[1])), Math.max(...all.map((s) => s[2]))];
  const data = new Uint8Array(size[0] * size[1] * size[2] * 4);
  const offsets = {} as Record<PartName, [number, number, number]>;
  const pixel = (x: number, y: number) => {
    const i = (y * skin.width + x) * 4;
    return [skin.data[i], skin.data[i + 1], skin.data[i + 2], skin.data[i + 3]];
  };

  let start = 0;
  list.forEach((part, index) => {
    const [gx, gy, gz] = sizes[index];
    offsets[part.name] = [start, 0, 0];
    const [w, h, d] = part.size;
    const limb: [number, number, number] = [w, part.limbHeight, d];
    // Where this block sits in its limb, counted up from the limb's bottom.
    const below = part.limbHeight - part.rowStart - h;
    const topIsEnd = part.rowStart === 0;
    const bottomIsEnd = below === 0;
    for (let cz = 0; cz < gz; cz++) {
      for (let cy = 0; cy < gy; cy++) {
        const onTop = cy === gy - 1;
        const onBottom = cy === 0;
        // Past a cut (an elbow or knee) the outer layer carries on in the other block.
        if ((onTop && !topIsEnd) || (onBottom && !bottomIsEnd)) continue;
        for (let cx = 0; cx < gx; cx++) {
          const onX = cx === 0 || cx === gx - 1;
          const onY = onTop || onBottom;
          const onZ = cz === 0 || cz === gz - 1;
          if (!onX && !onY && !onZ) continue;
          // The cell's middle in the limb's own pixels, held inside the limb so edge and corner
          // cells take the nearest face pixel: that wraps the outer layer round the limb's edges.
          const q: [number, number, number] = [
            Math.min(w - 0.25, Math.max(0.25, (cx + 0.5) / 2 - 0.5)),
            Math.min(h - 0.25, Math.max(0.25, (cy + 0.5) / 2 - 0.5)) + below,
            Math.min(d - 0.25, Math.max(0.25, (cz + 0.5) / 2 - 0.5)),
          ];
          const candidates: Face[] = [];
          if (onZ) candidates.push(cz === 0 ? "back" : "front");
          if (onX) candidates.push(cx === 0 ? "right" : "left");
          if (onY) candidates.push(onBottom ? "bottom" : "top");
          for (const face of candidates) {
            const [px, py] = facePixel(face, part.overlayUv, limb, q);
            const [r, g, b, a] = pixel(px, py);
            if (a < 128) continue;
            const at = ((cz * size[1] + cy) * size[0] + start + cx) * 4;
            data[at] = r;
            data[at + 1] = g;
            data[at + 2] = b;
            data[at + 3] = 255;
            break;
          }
        }
      }
    }
    start += gx;
  });

  // The item, its picture's rows from the bottom up, the same all through its thickness.
  let itemAt: [number, number, number] | undefined;
  if (item) {
    const { sprite } = item;
    itemAt = [start, 0, 0];
    for (let y = 0; y < sprite.height; y++) {
      for (let x = 0; x < sprite.width; x++) {
        const from = (y * sprite.width + x) * 4;
        if (sprite.data[from + 3] < 128) continue;
        const cy = sprite.height - 1 - y;
        for (let cz = 0; cz < item.depth; cz++) {
          const at = ((cz * size[1] + cy) * size[0] + start + x) * 4;
          data[at] = sprite.data[from];
          data[at + 1] = sprite.data[from + 1];
          data[at + 2] = sprite.data[from + 2];
          data[at + 3] = 255;
        }
      }
    }
  }
  return { data, size, offsets, item: itemAt };
}

/**
 * A skin as the renderer reads it: 64×64. Old 64×32 skins have no left arm or leg of their own, so
 * the game mirrors the right ones; this does the same, face by face, and leaves the newer outer
 * layers empty.
 */
export function normalizeSkin(source: CanvasImageSource & { width: number; height: number }): ImageData {
  const canvas = document.createElement("canvas");
  canvas.width = 64;
  canvas.height = 64;
  const context = canvas.getContext("2d", { willReadFrequently: true }) as CanvasRenderingContext2D;
  context.imageSmoothingEnabled = false;
  context.drawImage(source, 0, 0);
  if (source.height === 32) {
    const copy = (sx: number, sy: number, w: number, h: number, dx: number, dy: number) => {
      const area = context.getImageData(sx, sy, w, h);
      const flipped = context.createImageData(w, h);
      for (let y = 0; y < h; y++) {
        for (let x = 0; x < w; x++) {
          const from = (y * w + (w - 1 - x)) * 4;
          const to = (y * w + x) * 4;
          for (let c = 0; c < 4; c++) flipped.data[to + c] = area.data[from + c];
        }
      }
      context.putImageData(flipped, dx, dy);
    };
    // Leg (0,16) → (16,48) and arm (40,16) → (32,48): top, bottom, then the sides swapped.
    for (const [from, to] of [
      [0, 16],
      [40, 16],
    ].map(([u, v]) => [[u, v], u === 0 ? [16, 48] : [32, 48]] as const)) {
      const [u, v] = from;
      const [tu, tv] = to;
      copy(u + 4, v, 4, 4, tu + 4, tv);
      copy(u + 8, v, 4, 4, tu + 8, tv);
      copy(u, v + 4, 4, 12, tu + 8, tv + 4);
      copy(u + 4, v + 4, 4, 12, tu + 4, tv + 4);
      copy(u + 8, v + 4, 4, 12, tu, tv + 4);
      copy(u + 12, v + 4, 4, 12, tu + 12, tv + 4);
    }
  }
  return context.getImageData(0, 0, 64, 64);
}

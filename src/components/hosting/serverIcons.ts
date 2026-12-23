import { ICON_COLUMNS, ICON_SHEET } from "../instances/icons";

/** The game's size for a server's icon. */
const SIDE = 64;
const TILE = 128;

let sheet: Promise<HTMLImageElement> | null = null;
const loadSheet = () =>
  (sheet ??= new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => {
      sheet = null;
      reject(new Error("Wisp's icons couldn't be read."));
    };
    image.src = ICON_SHEET;
  }));

/** One of Wisp's own icons as a server's: a 64 by 64 PNG data URL. */
export async function builtinServerIcon(index: number): Promise<string> {
  const image = await loadSheet();
  const canvas = document.createElement("canvas");
  canvas.width = SIDE;
  canvas.height = SIDE;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Wisp's icons couldn't be read.");
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(image, (index % ICON_COLUMNS) * TILE, Math.floor(index / ICON_COLUMNS) * TILE, TILE, TILE, 0, 0, SIDE, SIDE);
  return canvas.toDataURL("image/png");
}

import stampArt from "../../../assets/journal/stamp.webp";
import { albumBytes, copyPicture, getScreenshotBytes } from "../../../data/api";
import type { Card } from "../../../state/albumCards";
import { factsOf, shortDate } from "./words";

const WIDTH = 1600;
const PICTURE = 900;
const BAND = 220;
const EDGE = 36;

function load(url: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error("The picture isn't there any more."));
    image.src = url;
  });
}

/** Which drawn picture a path leads to. Windows writes its paths with backslashes. */
export function drawnAt(path: string): { entry: string; kind: "spot" | "home" } | null {
  const found = /([^/\\]+)\.(spot|home)\.jpg$/.exec(path);
  return found && { entry: found[1], kind: found[2] as "spot" | "home" };
}

/** The picture itself: read by its bytes, since a canvas may not copy what came from the data folder. */
async function pictureOf(card: Card, path: string): Promise<HTMLImageElement> {
  if (/^(\/|https?:|data:)/.test(path)) return load(path);
  const shot = card.pictures.find((picture) => picture.path === path && picture.kind === "shot");
  const drawn = drawnAt(path);
  const owner = /^instances\/([^/]+)\//.exec(path)?.[1];
  let bytes: ArrayBuffer;
  if (shot?.file && owner) bytes = await getScreenshotBytes(owner, shot.file);
  else if (drawn) bytes = await albumBytes(drawn.entry, drawn.kind);
  else throw new Error("The picture isn't there any more.");
  const url = URL.createObjectURL(new Blob([bytes]));
  try {
    return await load(url);
  } finally {
    URL.revokeObjectURL(url);
  }
}

async function draw(card: Card, path: string | null, caption: string): Promise<Blob> {
  const canvas = document.createElement("canvas");
  const height = EDGE + (path ? PICTURE : 0) + BAND;
  canvas.width = WIDTH;
  canvas.height = height;
  const to = canvas.getContext("2d");
  if (!to) throw new Error("There's no memory left for the card.");
  to.fillStyle = "#f0e2c8";
  to.fillRect(0, 0, WIDTH, height);
  if (path) {
    const picture = await pictureOf(card, path);
    const [w, h] = [WIDTH - EDGE * 2, PICTURE];
    const scale = Math.max(w / picture.naturalWidth, h / picture.naturalHeight);
    const [from, down] = [w / scale, h / scale];
    to.drawImage(picture, (picture.naturalWidth - from) / 2, (picture.naturalHeight - down) / 2, from, down, EDGE, EDGE, w, h);
  }
  const style = getComputedStyle(document.documentElement);
  const display = style.getPropertyValue("--font-pixel") || "sans-serif";
  const text = style.getPropertyValue("--font-sans") || "sans-serif";
  const top = height - BAND;
  to.fillStyle = "#2f1d14";
  to.textBaseline = "alphabetic";
  to.font = `600 64px ${display}`;
  to.fillText(card.title, EDGE + 8, top + 98, 1060);
  to.font = `500 32px ${text}`;
  to.fillStyle = "#6b4f3c";
  to.fillText([caption, ...factsOf(card).map((fact) => fact.line)].join("   "), EDGE + 8, top + 156, 1080);
  const stamp = await load(stampArt);
  const wide = 292;
  const tall = (wide * stamp.naturalHeight) / stamp.naturalWidth;
  const [left, high] = [WIDTH - EDGE - wide, top + (BAND - tall) / 2 + 4];
  to.drawImage(stamp, left, high, wide, tall);
  to.save();
  to.translate(left + wide * 0.23, high + tall * 0.636);
  to.rotate(-0.09);
  to.textAlign = "center";
  to.fillStyle = "#4a3a32";
  to.font = `700 19px ${text}`;
  to.fillText(shortDate(card.at, card.at), 0, 7, 58);
  to.restore();
  return new Promise((resolve, reject) => canvas.toBlob((png) => (png ? resolve(png) : reject(new Error("The card couldn't be drawn."))), "image/png"));
}

/** Puts the card on the clipboard as a picture. */
export function copyCard(card: Card, path: string | null, caption: string): Promise<void> {
  return copyPicture(draw(card, path, caption));
}

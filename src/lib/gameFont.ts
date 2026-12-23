import { useEffect, useState } from "react";
import { getGameLetters } from "../data/api";
import type { GameLetters, LetterSheet } from "../data/types";
import { colorOf, type Letter, type Measure } from "./motd";

/**
 * Minecraft's own writing, drawn on a canvas the way the game draws it: letter widths, drop shadow,
 * bold, slant, bars. The letters come from the copy of the game on this computer; until there is
 * one, Wisp's pixel font stands in, spaced by the same widths.
 */
export interface GameFont {
  measure: Measure;
  /** Draws letters with their top left at (x, y), in the game's pixels, each `scale` real ones big. */
  draw: (ctx: CanvasRenderingContext2D, letters: Letter[], x: number, y: number, scale: number) => void;
  /** Whether these are the game's own letters. */
  real: boolean;
  /** The picture the game shows for a server without one. */
  noIcon: string | null;
}

// Widths in the game's pixels, the gap after the letter included. Most letters are 6.
const WIDTHS: Record<string, number> = {};
for (const [width, chars] of [
  [2, "!',.:;i|"],
  [3, "`l"],
  [4, " \"()*I[]t{}"],
  [5, "<>fk"],
  [7, "@~"],
] as const)
  for (const char of chars) WIDTHS[char] = width;

/** A letter the game takes from its big fallback font, which is drawn at half size. */
function fallbackWidth(char: string): number {
  const code = char.codePointAt(0) ?? 0;
  if (code >= 0x2e80) return 9;
  if (code >= 0x2100) return 8;
  return 6;
}

interface Glyph {
  sheet: number;
  sx: number;
  sy: number;
  width: number;
  height: number;
  /** Game pixels per square of the picture. */
  size: number;
  ascent: number;
  advance: number;
}

const load = (src: string) =>
  new Promise<HTMLImageElement>((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error("The game's letters couldn't be read."));
    image.src = src;
  });

function canvasOf(width: number, height: number): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) throw new Error("No canvas here.");
  return [canvas, ctx];
}

async function readSheet(sheet: LetterSheet, index: number, glyphs: Map<string, Glyph>): Promise<HTMLCanvasElement> {
  const image = await load(sheet.png);
  const [canvas, ctx] = canvasOf(image.width, image.height);
  ctx.drawImage(image, 0, 0);
  const { data } = ctx.getImageData(0, 0, image.width, image.height);
  const rows = sheet.rows.map((row) => [...row]);
  const width = Math.floor(image.width / Math.max(1, ...rows.map((row) => row.length)));
  const height = Math.floor(image.height / rows.length);
  const size = sheet.height / height;
  rows.forEach((row, y) =>
    row.forEach((char, x) => {
      // The first picture with a letter is the one the game uses.
      if (char === "\0" || char === " " || glyphs.has(char)) return;
      const [sx, sy] = [x * width, y * height];
      let used = 0;
      for (let column = width - 1; column >= 0 && used === 0; column -= 1)
        for (let line = 0; line < height; line += 1)
          if (data[((sy + line) * image.width + sx + column) * 4 + 3] !== 0) {
            used = column + 1;
            break;
          }
      glyphs.set(char, { sheet: index, sx, sy, width, height, size, ascent: sheet.ascent, advance: Math.floor(0.5 + used * size) + 1 });
    }),
  );
  return canvas;
}

async function build(letters: GameLetters | null): Promise<GameFont> {
  const glyphs = new Map<string, Glyph>();
  let sheets: HTMLCanvasElement[] = [];
  if (letters) {
    try {
      sheets = [];
      for (const [index, sheet] of letters.sheets.entries()) sheets.push(await readSheet(sheet, index, glyphs));
    } catch {
      glyphs.clear();
    }
  }
  const real = glyphs.size > 0;
  if (!real) await document.fonts.load('16px "Pixelify Sans Variable"').catch(() => undefined);

  const advanceOf = (char: string) => (char === " " ? 4 : (glyphs.get(char)?.advance ?? WIDTHS[char] ?? fallbackWidth(char)));
  const measure: Measure = (char, bold) => advanceOf(char) + (bold ? 1 : 0);

  // Ever-changing letters swap with others as wide, so the words around them stay put.
  const byWidth = new Map<number, string[]>();
  for (const char of real ? glyphs.keys() : "ABCDEFGHJKLMNOPQRSTUVWXYZabcdefghjmnopqrsuvwxyz0123456789") {
    const code = char.codePointAt(0) ?? 0;
    if (code < 0x21 || code > 0x7e) continue;
    const width = advanceOf(char);
    byWidth.set(width, [...(byWidth.get(width) ?? []), char]);
  }
  const another = (char: string) => {
    const others = byWidth.get(advanceOf(char));
    return char === " " || !others ? char : others[Math.floor(Math.random() * others.length)];
  };

  // Each picture of letters, once per colour it's needed in.
  const inks = new Map<string, HTMLCanvasElement>();
  const ink = (sheet: number, color: string) => {
    const key = `${sheet}${color}`;
    const had = inks.get(key);
    if (had) return had;
    const [canvas, ctx] = canvasOf(sheets[sheet].width, sheets[sheet].height);
    ctx.drawImage(sheets[sheet], 0, 0);
    ctx.globalCompositeOperation = "source-in";
    ctx.fillStyle = color;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    inks.set(key, canvas);
    return canvas;
  };

  const stamp = (ctx: CanvasRenderingContext2D, char: string, x: number, y: number, italic: boolean, color: string) => {
    const glyph = glyphs.get(char);
    ctx.save();
    ctx.translate(x, y);
    // The game slants a letter about its line: a pixel right at the top, a pixel left at the bottom.
    if (italic) ctx.transform(1, 0, -0.25, 1, 1, 0);
    if (glyph) {
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(ink(glyph.sheet, color), glyph.sx, glyph.sy, glyph.width, glyph.height, 0, 7 - glyph.ascent, glyph.width * glyph.size, glyph.height * glyph.size);
    } else {
      ctx.fillStyle = color;
      ctx.font = `${real ? 8 : 9}px "Pixelify Sans Variable", ui-sans-serif, system-ui, sans-serif`;
      ctx.textBaseline = "alphabetic";
      ctx.fillText(char, 0, 7, advanceOf(char) - 0.5);
    }
    ctx.restore();
  };

  return {
    measure,
    real,
    noIcon: letters?.noIcon ?? null,
    draw(ctx, line, x, y, scale) {
      ctx.save();
      ctx.scale(scale, scale);
      let at = x;
      for (const { char: written, style } of line) {
        const char = style.magic ? another(written) : written;
        const color = colorOf(style);
        const advance = measure(written, style.bold);
        for (const [offset, shade] of [
          [1, color.shadow],
          [0, color.hex],
        ] as const) {
          if (char !== " ") {
            stamp(ctx, char, at + offset, y + offset, style.italic, shade);
            if (style.bold) stamp(ctx, char, at + offset + 1, y + offset, style.italic, shade);
          }
          ctx.fillStyle = shade;
          if (style.strike) ctx.fillRect(at + offset - 1, y + offset + 3.5, advance + 1, 1);
          if (style.underline) ctx.fillRect(at + offset - 1, y + offset + 8, advance + 1, 1);
        }
        at += advance;
      }
      ctx.restore();
    },
  };
}

const fonts = new Map<string, Promise<GameFont>>();
export function loadGameFont(version: string | null): Promise<GameFont> {
  const key = version ?? "";
  let font = fonts.get(key);
  if (!font) {
    font = getGameLetters(version).catch(() => null).then(build);
    fonts.set(key, font);
    // Without the game's letters, look again next time: it may have been installed since.
    void font.then((made) => !made.real && fonts.delete(key), () => fonts.delete(key));
  }
  return font;
}

/** The game's letters, for the version a server runs when it's here. Null while they load. */
export function useGameFont(version: string | null): GameFont | null {
  const [font, setFont] = useState<GameFont | null>(null);
  useEffect(() => {
    let active = true;
    void loadGameFont(version).then((made) => active && setFont(made), () => undefined);
    return () => {
      active = false;
    };
  }, [version]);
  return font;
}

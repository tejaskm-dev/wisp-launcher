import { ImagePlus } from "lucide-react";
import { m, useReducedMotion } from "motion/react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import classicView from "../../assets/art/hero-moon-shrine.jpg";
import { cn } from "../../lib/cn";
import { useGameFont, type GameFont } from "../../lib/gameFont";
import { useLatest } from "../../lib/hooks";
import { useLook } from "../../lib/look";
import { PLAIN, lettersOf, plainText, rowsShown, widthOf, type Letter, type Message } from "../../lib/motd";
import { useApp } from "../../state/AppContext";
import { useLookArt } from "../modern/art";
import { nativeView } from "../modern/NativeWorld";

// The game's own measures for the list, in its pixels (26.3): a row is 305 by 36 with 2 kept free
// around it, the icon 32 square, the words 35 in from it.
const ROW = { width: 305, height: 36, inset: 2, icon: 32, words: 35 };
const HEADER = 27;
const SCAN = 34;
const EDGE = 7;

const say = (text: string, color: string | null): Letter[] => lettersOf(text, { ...PLAIN, color });
const DOTS = ["O o o", "o O o", "o o O", "o O o"];

function usePicture(src: string | null): HTMLImageElement | null {
  const [picture, setPicture] = useState<HTMLImageElement | null>(null);
  useEffect(() => {
    if (!src) return setPicture(null);
    let active = true;
    const image = new Image();
    image.onload = () => active && setPicture(image);
    image.onerror = () => active && setPicture(null);
    image.src = src;
    return () => {
      active = false;
    };
  }, [src]);
  return picture;
}

/** What's behind the list: the look's own world, softened the way the game softens what's behind its menus. */
function useScenery(): string {
  const look = useLook();
  const art = useLookArt();
  const { settings } = useApp();
  return look === "classic" ? classicView : look === "native" ? nativeView(settings?.nativeView ?? "river").thumb : art.scene;
}

export type PreviewSpot = "icon" | 0 | 1;

/**
 * The server as every player's Multiplayer list shows it, drawn with the game's own letters and
 * measures, so what's here is what they get. Point at its parts to change them.
 */
export function ServerListPreview({
  name,
  message,
  icon,
  players,
  maxPlayers,
  version,
  compact = false,
  sweep = 0,
  onSpot,
}: {
  name: string;
  message: Message;
  icon: string | null;
  players: number;
  maxPlayers: number;
  version: string | null;
  /** Only the server's row, for small places. */
  compact?: boolean;
  /** Counts up to send a light across the row, when a whole style lands on it. */
  sweep?: number;
  onSpot?: (spot: PreviewSpot) => void;
}) {
  const frame = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const calm = useReducedMotion();
  const font = useGameFont(version);
  const scenery = useScenery();
  const picture = usePicture(icon ?? font?.noIcon ?? null);
  const [size, setSize] = useState<{ width: number; ratio: number } | null>(null);

  useLayoutEffect(() => {
    const element = frame.current;
    if (!element) return;
    const measure = () => setSize({ width: element.clientWidth, ratio: window.devicePixelRatio || 1 });
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  // One of the game's pixels is a whole number of real ones, or its letters would come out uneven.
  const scale = size ? Math.max(1, Math.min(Math.floor(3 * size.ratio), Math.floor((size.width * size.ratio) / (ROW.width + 10)))) : 1;
  const width = size ? Math.floor((size.width * size.ratio) / scale) : 0;
  const top = compact ? EDGE : HEADER + EDGE;
  const height = top + ROW.height + (compact ? EDGE : SCAN + EDGE);
  const left = Math.floor((width - ROW.width) / 2);
  /** The game's pixels in the page's. */
  const css = size ? scale / size.ratio : 1;

  const shown = useMemo(() => (font ? rowsShown(message, font.measure) : null), [font, message]);
  const moving = message.some((line) => line.letters.some((letter) => letter.style.magic));

  const paint = useLatest(() => {
    const ctx = canvas.current?.getContext("2d");
    if (!ctx || !font || !shown) return;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
    draw(ctx, font, { scale, width, left, top, compact, name, rows: shown.rows, players, maxPlayers, picture });
  });
  useLayoutEffect(() => paint.current());
  // Only what moves in the game moves here, and not while Wisp is in the background.
  useEffect(() => {
    if (calm || (!moving && compact)) return;
    const id = window.setInterval(() => !document.hidden && document.hasFocus() && paint.current(), moving ? 50 : 300);
    return () => window.clearInterval(id);
  }, [calm, moving, compact, paint]);

  const spot = (at: PreviewSpot, x: number, y: number, w: number, h: number, label: string) => (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={() => onSpot?.(at)}
      style={{ left: (left + x) * css, top: (top + y) * css, width: w * css, height: h * css }}
      className={cn(
        "group/spot absolute z-[1] grid place-items-center outline-offset-1 transition-[background-color,box-shadow] duration-150 focus-visible:outline-2 focus-visible:outline-white",
        at === "icon" ? "hover:bg-black/55" : "hover:bg-white/8 hover:shadow-[inset_0_-2px_0_rgb(255_255_255/0.5)]",
      )}
    >
      {at === "icon" && <ImagePlus size={Math.max(16, 11 * css)} className="text-white opacity-0 transition-opacity duration-150 group-hover/spot:opacity-100 group-focus-visible/spot:opacity-100" aria-hidden="true" />}
    </button>
  );

  return (
    <div className={cn("ui-stage relative isolate overflow-hidden border border-cream/10 bg-black", compact ? "rounded-[18px]" : "rounded-[24px]")}>
      <img src={scenery} alt="" draggable={false} className="pointer-events-none absolute inset-0 -z-10 size-full scale-105 object-cover object-[50%_42%] blur-[5px]" />
      <div aria-hidden="true" className="pointer-events-none absolute inset-0 -z-10 bg-black/30" />
      <div ref={frame} className="relative mx-2.5 my-2" style={{ height: height * css }}>
        {!compact && (
          // The list's own darker band, with the thin lines the game puts around it.
          <div
            aria-hidden="true"
            className="absolute -inset-x-2.5 -bottom-2 -z-[1] bg-black/50 shadow-[inset_0_2px_0_rgb(0_0_0/0.55),inset_0_3px_0_rgb(255_255_255/0.14)]"
            style={{ top: HEADER * css }}
          />
        )}
        {size && (
          <canvas
            ref={canvas}
            role="img"
            aria-label={`${name} in Minecraft's server list. It says: ${message.map(plainText).filter(Boolean).join(", ") || "nothing"}.`}
            width={Math.round(size.width * size.ratio)}
            height={height * scale}
            className={cn("absolute left-0 top-0 transition-opacity duration-300", shown ? "opacity-100" : "opacity-0")}
            style={{ width: Math.round(size.width * size.ratio) / size.ratio, height: height * css }}
          />
        )}
        {sweep > 0 && !calm && (
          <span key={sweep} aria-hidden="true" className="pointer-events-none absolute overflow-hidden" style={{ left: left * css, top: top * css, width: ROW.width * css, height: ROW.height * css }}>
            <m.span
              initial={{ x: "-120%", opacity: 0 }}
              animate={{ x: "330%", opacity: [0, 1, 1, 0] }}
              transition={{ duration: 0.75, ease: [0.4, 0, 0.3, 1] }}
              className="absolute inset-y-0 left-0 w-1/3 -skew-x-12 bg-linear-to-r from-transparent via-white/40 to-transparent"
            />
          </span>
        )}
        {onSpot && shown && (
          <>
            {spot("icon", ROW.inset, ROW.inset, ROW.icon, ROW.icon, "Change the icon")}
            {spot(0, ROW.inset + ROW.words - 1, ROW.inset + 11, ROW.width - ROW.words - ROW.inset * 2, 10, "Change the first line")}
            {spot(1, ROW.inset + ROW.words - 1, ROW.inset + 21, ROW.width - ROW.words - ROW.inset * 2, 10, "Change the second line")}
          </>
        )}
      </div>
    </div>
  );
}

interface Scene {
  scale: number;
  width: number;
  left: number;
  top: number;
  compact: boolean;
  name: string;
  rows: Letter[][];
  players: number;
  maxPlayers: number;
  picture: HTMLImageElement | null;
}

function draw(ctx: CanvasRenderingContext2D, font: GameFont, { scale, width, left, top, compact, name, rows, players, maxPlayers, picture }: Scene) {
  const text = (letters: Letter[], x: number, y: number) => font.draw(ctx, letters, x, y, scale);
  const middle = (letters: Letter[], y: number) => text(letters, Math.floor((width - widthOf(letters, font.measure)) / 2), y);
  const box = (x: number, y: number, w: number, h: number, color: string) => {
    ctx.fillStyle = color;
    ctx.fillRect(x * scale, y * scale, w * scale, h * scale);
  };
  if (!compact) middle(say("Play Multiplayer", "f"), 10);

  const [x, y] = [left + ROW.inset, top + ROW.inset];
  ctx.imageSmoothingEnabled = false;
  if (picture) ctx.drawImage(picture, x * scale, y * scale, ROW.icon * scale, ROW.icon * scale);
  else box(x, y, ROW.icon, ROW.icon, "#4a4a4a");

  // The players and the bars, at the right.
  const right = x + ROW.width - ROW.inset * 2 - 5;
  for (let bar = 0; bar < 5; bar += 1) {
    const tall = 3 + bar;
    box(right - 10 + bar * 2, y + 8 - tall, 1, tall, "#3fe03f");
    box(right - 9 + bar * 2, y + 9 - tall, 1, tall - 1, "#0d4a12");
  }
  const count = [...say(String(players), "7"), ...say("/", "8"), ...say(String(maxPlayers), "7")];
  text(count, right - 15 - widthOf(count, font.measure), y + 1);

  text(say(name, "f"), x + ROW.words, y + 1);
  rows.forEach((row, at) => text(row, x + ROW.words, y + 12 + 9 * at));

  if (compact) return;
  const scan = top + ROW.height + Math.floor(ROW.height / 2) - 9;
  middle(say("Scanning for games on your local network", "f"), scan);
  middle(say(DOTS[Math.floor(Date.now() / 300) % 4], null), scan + 9);
}

import { m, useAnimate, useMotionValue, useTransform, animate as animateValue } from "motion/react";
import { useCallback, useEffect, useRef, useState, type CSSProperties } from "react";
import type { Look } from "../../data/types";
import { easeOutExpo } from "../../lib/motion";
import { useApp } from "../../state/AppContext";
import { KIT_ART, MODERN_ART } from "./art";
import { nativeView } from "./NativeWorld";
import { EYE_HEIGHT, EYES } from "./SceneGhost";

/*
 * The startups of Wisp, Azure and Native (storyboards in design/theme-prompts.md, sections 1.1, 2.6 and
 * 3.4): short motion pieces made from the generated layers, moved in code. Each builds the wordmark
 * from its pieces over its own stage; then the stage falls away into the app as the wordmark flies to
 * its place in the sidebar, where the sidebar's own entrance picks up. Any key or click skips to that.
 */

export type KitLook = Exclude<Look, "classic">;

const WISP_FILES = import.meta.glob<string>("../../assets/modern/intro/*.webp", { eager: true, import: "default" });
const AZURE_FILES = import.meta.glob<string>("../../assets/azure/{logo,fx}/*.webp", { eager: true, import: "default" });
const AZURE_PETALS = import.meta.glob<string>("../../assets/azure/petal*.webp", { eager: true, import: "default" });
const AZURE_BACKDROP = import.meta.glob<string>("../../assets/azure/backdrop.webp", { eager: true, import: "default" });
const NATIVE_FILES = import.meta.glob<string>("../../assets/native/intro/*.webp", { eager: true, import: "default" });

const pick = (files: Record<string, string>, dir: string) => (name: string) => files[`../../assets/${dir}/${name}.webp`];
const wisp = pick(WISP_FILES, "modern/intro");
const azure = (name: string) => AZURE_FILES[`../../assets/azure/logo/${name}.webp`] ?? AZURE_FILES[`../../assets/azure/fx/${name}.webp`];
const native = pick(NATIVE_FILES, "native/intro");
const frames = (get: (name: string) => string, name: string, count: number) => Array.from({ length: count }, (_, index) => get(`${name}${index + 1}`));

const WISP_DUST = frames(wisp, "dust", 4);
const NATIVE_DUST = frames(native, "dust", 4);
const FLAME = frames(azure, "flame", 6);
const SHIMMER = frames(azure, "sparkle", 4);

interface Plan {
  /** When the stage hands over to the app, in seconds at full pace. */
  handOff: number;
  /** How much of the sidebar wordmark's width the letters take, and where their middle sits (0 to 1, from the top). */
  letters: { share: number; middle: number };
  /** The stage leaves by falling away into the scene (a push forward), or by a plain fade. */
  push: boolean;
}
const PLANS: Record<KitLook, Plan> = {
  modern: { handOff: 1.95, letters: { share: 0.82, middle: 0.62 }, push: true },
  azure: { handOff: 1.95, letters: { share: 0.8, middle: 0.6 }, push: true },
  native: { handOff: 1.85, letters: { share: 0.7, middle: 0.56 }, push: false },
};

const flight: [number, number, number, number] = [0.65, 0, 0.35, 1];
const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

/** Where an element sits once its parents' entrances have settled: its layout box, ignoring transforms. */
function restingBox(element: HTMLElement) {
  let left = 0;
  let top = 0;
  for (let node: HTMLElement | null = element; node; node = node.offsetParent as HTMLElement | null) {
    left += node.offsetLeft + node.clientLeft;
    top += node.offsetTop + node.clientTop;
  }
  return { left, top, width: element.offsetWidth, height: element.offsetHeight };
}

/** Waits for every picture to be decoded (at most a moment), so nothing pops in half-drawn. */
function usePreloaded(sources: string[]) {
  const [ready, setReady] = useState(false);
  useEffect(() => {
    let live = true;
    const done = () => live && setReady(true);
    const timer = window.setTimeout(done, 600);
    Promise.all(
      sources.map((src) => {
        const image = new Image();
        image.src = src;
        return image.decode().catch(() => undefined);
      }),
    ).then(done);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
    // The sources are fixed for a startup.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return ready;
}

export function LookStartup({ look, quick, onHandOff, onDone }: { look: KitLook; quick: boolean; onHandOff: () => void; onDone: () => void }) {
  const { settings } = useApp();
  const pace = quick ? 0.55 : 1;
  const plan = PLANS[look];
  const view = nativeView(settings?.nativeView ?? "river");
  const sources = look === "modern" ? [...Object.values(WISP_FILES), MODERN_ART.scene, MODERN_ART.ghost, KIT_ART.lanternOff, KIT_ART.lanternOn] : look === "azure" ? [...Object.values(AZURE_FILES), ...Object.values(AZURE_PETALS)] : [...Object.values(NATIVE_FILES), view.full];
  const ready = usePreloaded(sources);
  const [handedOff, setHandedOff] = useState<null | "played" | "skipped">(null);
  const [scope, animate] = useAnimate<HTMLDivElement>();
  const wordmarkRef = useRef<HTMLDivElement>(null);
  const handOffRef = useRef(onHandOff);
  handOffRef.current = onHandOff;
  const doneRef = useRef(onDone);
  doneRef.current = onDone;

  // The timeline runs from the moment the pictures are ready.
  useEffect(() => {
    if (!ready || handedOff) return;
    const id = window.setTimeout(() => setHandedOff("played"), plan.handOff * pace * 1000);
    return () => window.clearTimeout(id);
  }, [ready, handedOff, plan.handOff, pace]);

  // Any key or click skips to the hand-over.
  useEffect(() => {
    if (handedOff) return;
    // The key or click only skips: it doesn't also reach the app underneath.
    const skip = (event: Event) => {
      event.preventDefault();
      event.stopPropagation();
      setHandedOff("skipped");
    };
    window.addEventListener("keydown", skip, true);
    window.addEventListener("pointerdown", skip, true);
    return () => {
      window.removeEventListener("keydown", skip, true);
      window.removeEventListener("pointerdown", skip, true);
    };
  }, [handedOff]);

  // The hand-over: the app mounts with its entrance under the stage, the stage falls away, and the
  // wordmark flies to the sidebar's wordmark and dissolves into it.
  useEffect(() => {
    if (!handedOff) return;
    let live = true;
    handOffRef.current();
    const run = async () => {
      await nextFrame();
      await nextFrame();
      if (!live || !scope.current) return;
      const fast = handedOff === "skipped";
      const stage = animate(
        ".startup-stage",
        plan.push && !fast ? { opacity: 0, scale: 1.14 } : { opacity: 0 },
        { duration: fast ? 0.35 : 0.8, ease: fast ? "easeOut" : [0.4, 0, 0.2, 1] },
      );
      const wordmark = wordmarkRef.current;
      const target = (document.querySelector<HTMLElement>("[data-wordmark-landing]") ?? document.querySelector<HTMLElement>('aside a[aria-label="Wisp home"] img'));
      if (wordmark && target && !fast) {
        const to = restingBox(target);
        const from = wordmark.getBoundingClientRect();
        const scale = (to.width * plan.letters.share) / from.width;
        const x = to.left + to.width / 2 - (from.left + from.width / 2);
        const y = to.top + to.height * plan.letters.middle - (from.top + from.height / 2);
        await animate(wordmark, { x, y, scale }, { duration: 0.8, ease: flight });
        if (!live) return;
        await animate(wordmark, { opacity: 0 }, { duration: 0.25 });
      } else if (wordmark) {
        await animate(wordmark, { opacity: 0 }, { duration: 0.3 });
      }
      await stage;
      if (live) doneRef.current();
    };
    run();
    return () => {
      live = false;
    };
    // Runs once, at the hand-over.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [handedOff]);

  const t = useCallback((seconds: number) => seconds * pace, [pace]);
  return (
    <div ref={scope} aria-hidden="true" className="fixed inset-0 z-[200] overflow-hidden" style={{ pointerEvents: handedOff ? "none" : "auto" }}>
      <div className="startup-stage absolute inset-0" style={{ background: look === "azure" ? "#05071a" : look === "native" ? "#000" : "#0c0a09" }}>
        {ready && (look === "modern" ? <WispStage t={t} /> : look === "azure" ? <AzureStage t={t} pace={pace} /> : <NativeStage t={t} picture={view.full} />)}
      </div>
      {ready && (
        <div className="pointer-events-none absolute inset-x-0 flex justify-center" style={{ top: look === "native" ? "40%" : "56%" }}>
          <div ref={wordmarkRef} className="relative isolate flex items-end" style={{ transformOrigin: "50% 50%" }}>
            {look === "modern" ? <WispWordmark t={t} /> : look === "azure" ? <AzureWordmark t={t} /> : <NativeWordmark t={t} />}
          </div>
        </div>
      )}
    </div>
  );
}

// ── Shared pieces ──

/** A short run of frames (a dust puff, a sparkle burst), once or on a loop, after a delay. */
function Frames({ sources, fps, delay = 0, loop = false, className, style }: { sources: string[]; fps: number; delay?: number; loop?: boolean; className?: string; style?: CSSProperties }) {
  const [frame, setFrame] = useState(-1);
  useEffect(() => {
    let interval = 0;
    const start = window.setTimeout(() => {
      setFrame(0);
      interval = window.setInterval(() => {
        setFrame((current) => {
          const next = current + 1;
          if (next < sources.length) return next;
          if (loop) return 0;
          window.clearInterval(interval);
          return sources.length;
        });
      }, 1000 / fps);
    }, delay * 1000);
    return () => {
      window.clearTimeout(start);
      window.clearInterval(interval);
    };
  }, [sources, fps, delay, loop]);
  if (frame < 0 || frame >= sources.length) return null;
  return <img src={sources[frame]} alt="" draggable={false} className={className} style={style} />;
}

/** One letter that drops in like a block being placed: a fall, a small squash on landing, a dust puff. */
function DroppedLetter({ src, at, dust, dustWidth }: { src: string; at: number; dust: string[]; dustWidth: number }) {
  return (
    <span className="relative block">
      <m.img
        src={src}
        alt=""
        draggable={false}
        className="relative block"
        style={{ originY: 1 }}
        initial={{ opacity: 0, y: -150, scaleY: 1, scaleX: 1 }}
        animate={{ opacity: 1, y: [-150, 0, -12, 0], scaleY: [1.08, 0.8, 1.05, 1], scaleX: [0.94, 1.16, 0.98, 1] }}
        transition={{
          opacity: { duration: 0.1, delay: at },
          y: { duration: 0.55, delay: at, times: [0, 0.45, 0.72, 1], ease: ["easeIn", "easeOut", "easeIn"] },
          scaleY: { duration: 0.55, delay: at, times: [0, 0.45, 0.72, 1] },
          scaleX: { duration: 0.55, delay: at, times: [0, 0.45, 0.72, 1] },
        }}
      />
      <Frames sources={dust} fps={14} delay={at + 0.24} className="absolute left-1/2 max-w-none -translate-x-1/2" style={{ width: dustWidth, bottom: -dustWidth * 0.2 }} />
    </span>
  );
}

/** A piece of the wordmark that appears in place: rises, pops or fades up, behind or beside the letters. */
function Piece({ src, at, from, style, className, duration = 0.7 }: { src: string; at: number; from: Record<string, number>; style: CSSProperties; className?: string; duration?: number }) {
  return (
    <m.img
      src={src}
      alt=""
      draggable={false}
      className={`absolute block max-w-none ${className ?? ""}`}
      style={style}
      initial={{ opacity: 0, ...from }}
      animate={{ opacity: 1, x: 0, y: 0, scale: 1, rotate: 0 }}
      transition={{ duration, delay: at, ease: easeOutExpo, scale: { type: "spring", stiffness: 420, damping: 14, delay: at } }}
    />
  );
}

/** Petals or leaves drifting across the stage. */
function Drift({ sources, at, count, fall }: { sources: string[]; at: number; count: number; fall: "across" | "down" }) {
  return (
    <>
      {Array.from({ length: count }, (_, index) => {
        const lane = (index * 37) % 100;
        const size = 18 + ((index * 13) % 14);
        const delay = at + index * 0.12;
        return (
          <m.img
            key={index}
            src={sources[index % sources.length]}
            alt=""
            draggable={false}
            className="absolute block"
            style={fall === "across" ? { left: "-4%", top: `${8 + lane * 0.6}%`, width: size } : { top: "-6%", left: `${6 + lane * 0.88}%`, width: size }}
            initial={{ opacity: 0 }}
            animate={
              fall === "across"
                ? { opacity: [0, 1, 1, 0], x: ["0vw", "60vw", "112vw"], y: ["0vh", "14vh", "30vh"], rotate: [0, 220, 420] }
                : { opacity: [0, 1, 1, 0], y: ["0vh", "55vh", "112vh"], x: ["0vw", "4vw", "-3vw"], rotate: [0, 160, 330] }
            }
            transition={{ duration: 3.2, delay, ease: "linear" }}
          />
        );
      })}
    </>
  );
}

// ── Wisp: a lantern swings down and lights the shrine; the ghost comes to see; the letters are placed ──

function WispStage({ t }: { t: (seconds: number) => number }) {
  // The light's reach: the shrine shows only where it has spread.
  const reach = useMotionValue(0);
  const mask = useTransform(reach, (value) => `radial-gradient(circle at 50% 30%, #000 ${value * 0.45}px, transparent ${value}px)`);
  useEffect(() => {
    const controls = animateValue(reach, 1700, { duration: t(1.3), delay: t(0.42), ease: [0.3, 0, 0.2, 1] });
    return () => controls.stop();
  }, [reach, t]);
  const [blink, setBlink] = useState(false);
  useEffect(() => {
    const shut = window.setTimeout(() => setBlink(true), t(1.25) * 1000);
    const open = window.setTimeout(() => setBlink(false), t(1.25) * 1000 + 150);
    return () => {
      window.clearTimeout(shut);
      window.clearTimeout(open);
    };
  }, [t]);
  return (
    <>
      <m.img
        src={MODERN_ART.scene}
        alt=""
        draggable={false}
        className="absolute inset-0 size-full object-cover object-[50%_30%]"
        style={{ maskImage: mask, WebkitMaskImage: mask, opacity: 0.7 }}
      />
      <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_50%_35%,transparent_20%,rgb(8_6_5/0.75)_80%)]" />
      {/* The lantern's warm light, blooming out as it lights. */}
      <m.div
        className="absolute left-1/2 top-[30%] size-[720px] -translate-x-1/2 -translate-y-1/2 rounded-full bg-[radial-gradient(closest-side,rgb(255_190_110/0.55),rgb(240_160_75/0.18)_45%,transparent)]"
        initial={{ opacity: 0, scale: 0.2 }}
        animate={{ opacity: [0, 1, 0.8, 1], scale: 1 }}
        transition={{ duration: t(1.1), delay: t(0.42), ease: easeOutExpo }}
      />
      {/* The lantern on its cord, swinging down into the middle and settling. */}
      <m.div
        className="absolute left-1/2 top-0 flex -translate-x-1/2 flex-col items-center"
        style={{ originY: 0 }}
        initial={{ y: "-48vh", rotate: -16 }}
        animate={{ y: 0, rotate: [-16, 10, -6, 3, -1, 0] }}
        transition={{ y: { type: "spring", stiffness: 120, damping: 14 }, rotate: { duration: t(1.6), ease: "easeOut" } }}
      >
        <span className="block h-[23vh] w-[2px] bg-linear-to-b from-cream/10 to-cream/45" />
        <span className="relative block h-[94px] w-[66px]">
          <img src={KIT_ART.lanternOff} alt="" draggable={false} className="absolute inset-0 size-full" />
          <m.img
            src={KIT_ART.lanternOn}
            alt=""
            draggable={false}
            className="absolute inset-0 size-full drop-shadow-[0_0_18px_rgba(255,184,96,0.9)]"
            initial={{ opacity: 0 }}
            animate={{ opacity: [0, 1, 0.45, 1, 0.8, 1] }}
            transition={{ duration: t(0.5), delay: t(0.4), times: [0, 0.2, 0.35, 0.55, 0.75, 1] }}
          />
        </span>
      </m.div>
      {/* The ghost floats up beside it, blinks, and stays to watch. */}
      <m.div
        className="absolute top-[calc(23vh-12px)] w-[150px]"
        style={{ left: "calc(50% - 205px)", aspectRatio: "696 / 563" }}
        initial={{ opacity: 0, y: 70 }}
        animate={{ opacity: 1, y: [70, -6, 0] }}
        transition={{ duration: t(0.8), delay: t(0.8), ease: easeOutExpo }}
      >
        <img src={MODERN_ART.ghost} alt="" draggable={false} className="absolute inset-0 size-full" />
        {EYES.map((eye) => (
          <span key={eye.x}>
            <img
              src={eye.open}
              alt=""
              draggable={false}
              className="absolute -translate-x-1/2 -translate-y-1/2"
              style={{ left: `${eye.x + 1.5}%`, top: `${eye.y}%`, width: `${eye.width}%`, height: `${EYE_HEIGHT}%`, opacity: blink ? 0 : 1 }}
            />
            <img
              src={eye.shut}
              alt=""
              draggable={false}
              className="absolute -translate-x-1/2 -translate-y-1/2"
              style={{ left: `${eye.x + 1.5}%`, top: `${eye.y + 2}%`, width: `${eye.shutWidth}%`, opacity: blink ? 1 : 0 }}
            />
          </span>
        ))}
      </m.div>
      {/* Cloud puffs drift in low behind the name. */}
      <Piece src={wisp("cloud1")} at={t(1.3)} from={{ x: -40 }} style={{ left: "calc(50% - 360px)", top: "calc(56% + 40px)", width: 150 }} duration={1.6} />
      <Piece src={wisp("cloud2")} at={t(1.4)} from={{ x: 40 }} style={{ left: "calc(50% + 250px)", top: "calc(56% - 70px)", width: 96 }} duration={1.6} />
      <Piece src={wisp("cloud3")} at={t(1.5)} from={{ x: 30 }} style={{ left: "calc(50% + 300px)", top: "calc(56% + 56px)", width: 54 }} duration={1.6} />
      <Drift sources={MODERN_ART.petals} at={t(1.5)} count={9} fall="across" />
    </>
  );
}

function WispWordmark({ t }: { t: (seconds: number) => number }) {
  const letters = ["w", "i", "s", "p"];
  return (
    <>
      {/* Behind the letters: the moon rises, and the torii fades up behind S and P. */}
      <Piece src={wisp("moon")} at={t(1.15)} from={{ y: 80 }} style={{ left: 40, top: -92, width: 200, zIndex: -1 }} duration={1} />
      <Piece src={wisp("torii")} at={t(1.4)} from={{ y: 18 }} style={{ right: 6, top: -96, width: 134, zIndex: -1 }} duration={0.8} />
      <span className="flex items-end gap-1.5">
        {letters.map((letter, index) => (
          <DroppedLetter key={letter} src={wisp(letter)} at={t(1.1 + index * 0.15)} dust={WISP_DUST} dustWidth={118} />
        ))}
      </span>
      {/* The red sparkle lands on the I; leaves and a blossom settle at the ends. */}
      <Piece
        src={wisp("sparkle")}
        at={t(1.7)}
        from={{ y: -90, rotate: -200, scale: 0.3 }}
        style={{ left: 262, top: -26, width: 46, filter: "drop-shadow(0 0 10px rgba(229,72,77,0.8))" }}
      />
      <Piece src={wisp("leaf1")} at={t(1.72)} from={{ scale: 0, rotate: -60 }} style={{ left: -44, bottom: 8, width: 50 }} />
      <Piece src={wisp("leaf3")} at={t(1.78)} from={{ scale: 0, rotate: 60 }} style={{ left: -18, top: -14, width: 34 }} />
      <Piece src={wisp("blossom")} at={t(1.8)} from={{ scale: 0, rotate: 40 }} style={{ right: -44, bottom: 2, width: 50 }} />
      <Piece src={wisp("leaf2")} at={t(1.84)} from={{ scale: 0, rotate: -40 }} style={{ right: -30, top: -6, width: 42 }} />
    </>
  );
}

// ── Azure: three spirit flames circle; where they pass, the letters shimmer into being under the moon ──

/** One flame's path: in from an edge, round the name faster and tighter, then off into the night. */
function flamePath(index: number) {
  const starts = [
    [-0.55, -0.05],
    [0.55, -0.22],
    [0.05, 0.62],
  ];
  const [sx, sy] = starts[index];
  const xs: string[] = [`${sx * 100}vw`];
  const ys: string[] = [`${sy * 100}vh`];
  const times = [0];
  const phase = (index * Math.PI * 2) / 3;
  const steps = 22;
  for (let step = 0; step <= steps; step++) {
    const progress = step / steps;
    // Speeds up: the angle grows with the square of time; the circle tightens.
    const angle = phase + Math.PI * 2 * 2.1 * progress * progress;
    const radius = 1 - progress * 0.38;
    xs.push(`${Math.cos(angle) * 300 * radius}px`);
    ys.push(`${Math.sin(angle) * 120 * radius}px`);
    times.push(0.24 + progress * 0.52);
  }
  // Scatter: out past its last direction, off the screen.
  const last = phase + Math.PI * 2 * 2.1;
  xs.push(`${Math.cos(last) * 70}vw`);
  ys.push(`${Math.sin(last) * 70}vh`);
  times.push(1);
  return { xs, ys, times };
}

function AzureStage({ t, pace }: { t: (seconds: number) => number; pace: number }) {
  const backdrop = Object.values(AZURE_BACKDROP)[0];
  const petals = Object.values(AZURE_PETALS);
  return (
    <>
      <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_50%_52%,#1a2462_0%,#0b1030_45%,#04061a_100%)]" />
      <m.img
        src={backdrop}
        alt=""
        draggable={false}
        className="absolute inset-0 size-full object-cover object-[38%_30%]"
        initial={{ opacity: 0 }}
        animate={{ opacity: 0.5 }}
        transition={{ duration: t(1), delay: t(1.3) }}
      />
      <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_50%_55%,transparent_25%,rgb(4_6_20/0.7)_85%)]" />
      {[0, 1, 2].map((index) => {
        const path = flamePath(index);
        return (
          <m.div
            key={index}
            className="absolute left-1/2 top-[56%] -ml-[30px] -mt-[44px] w-[60px]"
            initial={{ x: path.xs[0], y: path.ys[0], opacity: 0 }}
            animate={{ x: path.xs, y: path.ys, opacity: path.times.map((time) => (time === 0 ? 0 : time === 1 ? 0 : 1)) }}
            transition={{ duration: 2.5 * pace, times: path.times, ease: "linear" }}
          >
            <Frames sources={FLAME} fps={10} loop className="block w-full drop-shadow-[0_0_14px_rgba(127,211,255,0.95)]" />
          </m.div>
        );
      })}
      <Drift sources={petals} at={t(1.3)} count={12} fall="down" />
    </>
  );
}

function AzureWordmark({ t }: { t: (seconds: number) => number }) {
  const letters: [string, number][] = [
    ["w", 218],
    ["i", 92],
    ["s", 141],
    ["p", 146],
  ];
  return (
    <>
      <m.img
        src={azure("halo")}
        alt=""
        draggable={false}
        className="absolute block max-w-none"
        style={{ left: "calc(50% - 250px)", top: -190, width: 400, zIndex: -2 }}
        initial={{ opacity: 0, scale: 0.4 }}
        animate={{ opacity: 0.9, scale: 1 }}
        transition={{ duration: t(1.1), delay: t(1.35), ease: easeOutExpo }}
      />
      <Piece src={azure("moon")} at={t(1.3)} from={{ y: 110 }} style={{ left: "calc(50% - 130px)", top: -128, width: 160, zIndex: -1 }} duration={1.1} />
      <Piece src={azure("torii")} at={t(1.5)} from={{ y: 16 }} style={{ right: -4, top: -116, width: 180, zIndex: -1 }} duration={0.9} />
      <span className="flex items-end gap-2">
        {letters.map(([letter, width], index) => (
          <span key={letter} className="relative block">
            <m.img
              src={azure(letter)}
              alt=""
              draggable={false}
              className="relative block max-w-none"
              style={{ width }}
              initial={{ opacity: 0, scale: 1.3, filter: "blur(10px) brightness(2.4)" }}
              animate={{ opacity: 1, scale: 1, filter: "blur(0px) brightness(1)" }}
              transition={{ duration: t(0.6), delay: t(0.72 + index * 0.17), ease: easeOutExpo }}
            />
            <Frames sources={SHIMMER} fps={12} delay={t(0.72 + index * 0.17)} className="absolute left-1/2 top-1/2 w-[210px] max-w-none -translate-x-1/2 -translate-y-1/2" />
          </span>
        ))}
      </span>
      <Piece
        src={azure("sparkle")}
        at={t(1.65)}
        from={{ y: -70, rotate: -180, scale: 0.3 }}
        style={{ left: 252, top: -30, width: 56, filter: "drop-shadow(0 0 10px rgba(127,211,255,0.9))" }}
      />
    </>
  );
}

// ── Native: the world fades in; blocks fly up and become the letters; the sun comes up ──

function NativeStage({ t, picture }: { t: (seconds: number) => number; picture: string }) {
  return (
    <>
      <m.img
        src={picture}
        alt=""
        draggable={false}
        className="absolute inset-y-0 left-0 h-full w-auto max-w-none object-cover"
        style={{ minWidth: "112%" }}
        initial={{ opacity: 0, scale: 1.14 }}
        animate={{ opacity: 1, scale: 1 }}
        transition={{ opacity: { duration: t(0.6) }, scale: { duration: t(1.8), ease: easeOutExpo } }}
      />
      <m.div
        className="absolute inset-0 bg-[radial-gradient(ellipse_at_50%_42%,rgb(0_0_0/0.15),rgb(0_0_0/0.55)_75%)]"
        initial={{ opacity: 1 }}
        animate={{ opacity: 0.85 }}
        transition={{ duration: t(1.4) }}
      />
      <Piece src={native("cloud1")} at={t(1.45)} from={{ x: -60 }} style={{ left: "calc(50% - 380px)", top: "calc(40% + 56px)", width: 170 }} duration={1.4} />
      <Piece src={native("cloud2")} at={t(1.5)} from={{ x: 60 }} style={{ left: "calc(50% + 230px)", top: "calc(40% + 70px)", width: 130 }} duration={1.4} />
    </>
  );
}

function NativeWordmark({ t }: { t: (seconds: number) => number }) {
  const letters: [string, string][] = [
    ["w", "grass"],
    ["i", "oak"],
    ["s", "birch"],
    ["p", "blossom-block"],
  ];
  return (
    <>
      {/* Behind the letters: the sun comes up with its glow, and the torii behind S and P. */}
      <m.span
        className="absolute block size-[300px] rounded-full bg-[radial-gradient(closest-side,rgb(255_214_110/0.75),rgb(255_190_80/0.25)_55%,transparent)]"
        style={{ left: -40, top: -190, zIndex: -2 }}
        initial={{ opacity: 0, scale: 0.4 }}
        animate={{ opacity: 1, scale: 1 }}
        transition={{ duration: t(1), delay: t(1.4), ease: easeOutExpo }}
      />
      <Piece src={native("sun")} at={t(1.4)} from={{ y: 90 }} style={{ left: 40, top: -104, width: 140, zIndex: -1 }} duration={1} />
      <Piece src={native("torii")} at={t(1.5)} from={{ y: 16 }} style={{ right: -10, top: -92, width: 180, zIndex: -1 }} duration={0.9} />
      <span className="flex items-end gap-1">
        {letters.map(([letter, block], index) => {
          const at = t(0.5 + index * 0.2);
          const land = at + t(0.36);
          return (
            <span key={letter} className="relative block">
              {/* A block flies up from below, turning, and becomes the letter where it lands. */}
              <m.img
                src={native(block)}
                alt=""
                draggable={false}
                className="absolute bottom-2 left-1/2 -ml-[38px] block w-[76px] max-w-none"
                initial={{ opacity: 0, y: "60vh", rotate: -160 + index * 70, scale: 0.8 }}
                animate={{ opacity: [0, 1, 1, 0], y: ["60vh", "0vh", "0vh", "0vh"], rotate: [-160 + index * 70, 0, 0, 0], scale: [0.8, 1, 1.25, 0.2] }}
                transition={{ duration: t(0.46), delay: at, times: [0, 0.78, 0.86, 1], ease: "easeOut" }}
              />
              <m.img
                src={native(letter)}
                alt=""
                draggable={false}
                className="relative block"
                style={{ originY: 1 }}
                initial={{ opacity: 0, scaleY: 0.3, scaleX: 1.4 }}
                animate={{ opacity: 1, scaleY: [0.3, 1.14, 0.92, 1], scaleX: [1.4, 0.9, 1.04, 1] }}
                transition={{ opacity: { duration: 0.05, delay: land }, scaleY: { duration: t(0.42), delay: land }, scaleX: { duration: t(0.42), delay: land } }}
              />
              <Frames sources={NATIVE_DUST} fps={14} delay={land} className="absolute left-1/2 w-[150px] max-w-none -translate-x-1/2" style={{ bottom: -26 }} />
            </span>
          );
        })}
      </span>
      <Piece
        src={native("sparkle")}
        at={t(1.5)}
        from={{ scale: 0, rotate: -120 }}
        style={{ left: 232, top: -34, width: 52, filter: "drop-shadow(0 0 10px rgba(229,72,77,0.8))" }}
      />
      <Piece src={native("leaf1")} at={t(1.58)} from={{ scale: 0, rotate: -50 }} style={{ left: -58, bottom: 16, width: 64 }} />
      <Piece src={native("blossom")} at={t(1.64)} from={{ scale: 0, rotate: 50 }} style={{ right: -56, top: -2, width: 58 }} />
      <Piece src={native("leaf2")} at={t(1.7)} from={{ scale: 0, rotate: 40 }} style={{ right: -48, bottom: 4, width: 52 }} />
    </>
  );
}


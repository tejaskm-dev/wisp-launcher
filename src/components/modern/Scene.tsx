import { m, useMotionValue, useReducedMotionConfig, useSpring, useTransform, type MotionValue } from "motion/react";
import { useEffect } from "react";
import { easeOutExpo } from "../../lib/motion";
import { useLookArt } from "./art";
import { LANDINGS, useSceneCue } from "./sceneCues";
import { SceneGhost } from "./SceneGhost";
import "./modern.css";

/** How the scene arrives: the full or quick opening when Wisp starts, or a plain fade (null). */
export type Entrance = "full" | "quick" | null;

/** Lantern light, placed on the lanterns in the picture (percentages of it), lit one by one. */
const LANTERNS = [
  { x: 17.8, y: 38.9, size: 8, flicker: "flicker-b" },
  { x: 24.0, y: 32.3, size: 7.5, flicker: "flicker-a" },
  { x: 32.5, y: 43.4, size: 7, flicker: "flicker-c" },
  { x: 37.9, y: 49.2, size: 4.5, flicker: "flicker-a" },
  { x: 32.8, y: 60.5, size: 12.5, flicker: "flicker-b" },
  { x: 44.5, y: 36.9, size: 7.5, flicker: "flicker-c" },
  { x: 49.2, y: 47.6, size: 9.5, flicker: "flicker-a" },
  { x: 62.2, y: 74.4, size: 9, flicker: "flicker-b" },
];

/** Blossom falling from the tree at the top left: where each starts, how big, and which drift. */
const PETALS = [
  { left: 6, top: 4, size: 15, drift: "petal-a", delay: -1 },
  { left: 14, top: -3, size: 11, drift: "petal-c", delay: -6 },
  { left: 21, top: 10, size: 13, drift: "petal-b", delay: -3 },
  { left: 29, top: 1, size: 10, drift: "petal-d", delay: -11 },
  { left: 35, top: 14, size: 14, drift: "petal-a", delay: -8 },
  { left: 11, top: 20, size: 9, drift: "petal-b", delay: -13 },
  { left: 41, top: 3, size: 12, drift: "petal-c", delay: -4 },
  { left: 25, top: 24, size: 10, drift: "petal-d", delay: -2 },
  { left: 47, top: 9, size: 9, drift: "petal-b", delay: -9 },
];

/**
 * The Modern home's living backdrop: the shrine at night, clouds sliding past the moon, lanterns
 * flickering, blossom falling and Wisp's ghost on its stone. It fills the window behind everything
 * and leans gently against the pointer for depth.
 */
export function Scene({ entrance }: { entrance: Entrance }) {
  const art = useLookArt();
  const calm = useReducedMotionConfig() ?? false;
  const pace = entrance === "full" ? 1 : entrance === "quick" ? 0.45 : 0;
  // During the welcome the lanterns wait: two are lit for each part that's done.
  const climb = useSceneCue((cues) => cues.climb);
  const lit = climb < 0 ? LANTERNS.length : Math.max(0, climb - 1) * 2;

  // Depth: the picture moves a little against the pointer, the clouds less, the blossom more.
  const pointerX = useMotionValue(0);
  const pointerY = useMotionValue(0);
  const x = useSpring(pointerX, { stiffness: 38, damping: 16 });
  const y = useSpring(pointerY, { stiffness: 38, damping: 16 });
  const stageX = useTransform(x, (value) => value * -14);
  const stageY = useTransform(y, (value) => value * -8);
  const cloudX = useTransform(x, (value) => value * 7);
  const petalX = useTransform(x, (value) => value * -24);
  const petalY = useTransform(y, (value) => value * -12);

  useEffect(() => {
    if (calm) return;
    const onMove = (event: PointerEvent) => {
      pointerX.set(event.clientX / window.innerWidth - 0.5);
      pointerY.set(event.clientY / window.innerHeight - 0.5);
    };
    window.addEventListener("pointermove", onMove, { passive: true });
    return () => window.removeEventListener("pointermove", onMove);
  }, [calm, pointerX, pointerY]);

  return (
    <m.div
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 overflow-hidden bg-ink-950"
      initial={{ opacity: entrance ? 1 : 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0, transition: { duration: 0.3 } }}
      transition={{ duration: 0.4 }}
    >
      <m.div className="scene-stage" style={{ x: stageX, y: stageY, scale: 1.045 }}>
        <m.div className="absolute inset-0" style={{ originX: 0.36, originY: 0.5 }} initial={false} animate={{ scale: climb > 0 ? 1 + Math.min(climb, LANDINGS) * 0.022 : 1 }} transition={{ duration: 1.5, ease: easeOutExpo }}>
        <m.img
          src={art.scene}
          alt=""
          draggable={false}
          decoding="async"
          fetchPriority="high"
          className="absolute inset-0 size-full"
          initial={entrance ? { scale: 1.07 } : false}
          animate={{ scale: 1 }}
          transition={{ duration: 2.6 * pace, ease: easeOutExpo }}
        />
        <Clouds x={cloudX} src={art.clouds} />
        <span className="lantern-glow moon-breathe absolute -translate-x-1/2 -translate-y-1/2" style={{ left: "49.5%", top: "17.7%", width: "17%", opacity: 0.6 }} />
        {LANTERNS.map((lantern, index) => (
          <m.span
            key={index}
            className="absolute aspect-square -translate-x-1/2 -translate-y-1/2"
            style={{ left: `${lantern.x}%`, top: `${lantern.y}%`, width: `${lantern.size}%` }}
            initial={entrance ? { opacity: 0, scale: 0.4 } : false}
            animate={index < lit ? { opacity: 1, scale: 1 } : { opacity: 0, scale: 0.4 }}
            transition={climb < 0 ? { duration: 0.9 * pace, delay: (0.35 + index * 0.13) * pace, ease: easeOutExpo } : { duration: 0.9, delay: (index % 2) * 0.18, ease: easeOutExpo }}
          >
            <span className={`lantern-glow ${lantern.flicker} absolute inset-0`} style={{ animationDelay: `${-index * 0.7}s` }} />
          </m.span>
        ))}
        <SceneGhost entrance={entrance} />
        </m.div>
      </m.div>

      <m.div className="absolute inset-0" style={{ x: petalX, y: petalY }}>
        {PETALS.map((petal, index) => (
          <img
            key={index}
            src={art.petals[index % art.petals.length]}
            alt=""
            draggable={false}
            className={`petal ${petal.drift}`}
            style={{ left: `${petal.left}%`, top: `${petal.top}%`, width: petal.size, animationDelay: `${petal.delay}s` }}
          />
        ))}
      </m.div>

      <div className="scene-scrims" />
      <Dim />
      <m.div className="absolute inset-0 bg-ink-950" initial={false} animate={{ opacity: climb < 0 ? 0 : Math.max(0, 0.4 - climb * 0.1) }} transition={{ duration: 1.4, ease: "easeOut" }} />
      {entrance && (
        <m.div
          className="absolute inset-0 bg-ink-950"
          initial={{ opacity: 1 }}
          animate={{ opacity: 0 }}
          transition={{ duration: 1.5 * pace, delay: 0.1 * pace, ease: "easeOut" }}
        />
      )}
    </m.div>
  );
}

/** Scrolling down Home dims the scene under the panel that rises over it. */
function Dim() {
  const dim = useSceneCue((cues) => cues.dim);
  return <div className="absolute inset-0 bg-ink-950 transition-opacity duration-150" style={{ opacity: dim * 0.78 }} />;
}

function Clouds({ x, src }: { x: MotionValue<number>; src: string }) {
  return (
    <m.div className="scene-clouds" style={{ x }}>
      <div className="scene-clouds-track">
        <img src={src} alt="" draggable={false} />
        <img src={src} alt="" draggable={false} />
      </div>
    </m.div>
  );
}

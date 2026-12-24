import { m, useAnimate, useMotionValue, useSpring, useTransform } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { MODERN_ART, useLookArt } from "./art";
import { useSceneCue } from "./sceneCues";
import type { Entrance } from "./Scene";

/** Where the ghost sits: on the stone terrace left of the steps, in percentages of the scene. */
const HOME = { left: "25.6%", bottom: "28.6%", scale: 1, opacity: 1 };
/** Up the steps, through the torii and into the shrine. */
const AWAY = {
  left: ["25.6%", "30%", "34.4%", "35.6%"],
  bottom: ["28.6%", "36%", "47%", "55%"],
  scale: [1, 0.86, 0.6, 0.32],
  opacity: [1, 1, 0.85, 0],
};

/** The landings the welcome climbs, one for each part that's done; after the last, the gate (AWAY's end). */
const CLIMB = [
  HOME,
  HOME,
  // On the wall by the big lantern, then two steps of the stairs, each a real edge in the picture.
  { left: "34.4%", bottom: "27.6%", scale: 0.84, opacity: 1 },
  { left: "37.6%", bottom: "36.6%", scale: 0.68, opacity: 1 },
  { left: "36.8%", bottom: "45%", scale: 0.5, opacity: 1 },
  { left: "35.8%", bottom: "53%", scale: 0.26, opacity: 0 },
];

/** Each eye's centre and size, in percentages of the ghost picture (see the art notes). */
export const EYES = [
  { x: 60.8, y: 41.2, width: 5.5, shutWidth: 8.8, open: MODERN_ART.eyeL, shut: MODERN_ART.shutL },
  { x: 77.6, y: 39.9, width: 5.7, shutWidth: 8.8, open: MODERN_ART.eyeR, shut: MODERN_ART.shutR },
];
export const EYE_HEIGHT = 17.6;

const DOZE_AFTER_MS = 45_000;

/**
 * Wisp's ghost in the scene. It floats on its stone, blinks now and then, watches the pointer, looks
 * over when you point at Play, hops when you press it, flies through the gate while a game runs,
 * and dozes off if you leave it alone for a while.
 */
export function SceneGhost({ entrance }: { entrance: Entrance }) {
  const art = useLookArt();
  const lookAtPlay = useSceneCue((cues) => cues.lookAtPlay);
  const hops = useSceneCue((cues) => cues.hops);
  const away = useSceneCue((cues) => cues.away);
  const climb = useSceneCue((cues) => cues.climb);
  const ref = useRef<HTMLDivElement>(null);
  const [shut, setShut] = useState(false);
  const [dozing, setDozing] = useState(false);
  const [hopScope, animateHop] = useAnimate<HTMLDivElement>();
  const firstShow = useRef(entrance !== null);

  // Where the eyes look: toward the pointer, or at Play. In percentages of the ghost picture.
  const lookX = useMotionValue(0);
  const lookY = useMotionValue(0);
  const eyeX = useTransform(useSpring(lookX, { stiffness: 140, damping: 18 }), (value) => `${value}%`);
  const eyeY = useTransform(useSpring(lookY, { stiffness: 140, damping: 18 }), (value) => `${value}%`);

  useEffect(() => {
    if (lookAtPlay) {
      lookX.set(2.6);
      lookY.set(-1.2);
    }
  }, [lookAtPlay, lookX, lookY]);

  // Watching the pointer, and waking up when it moves.
  useEffect(() => {
    let dozeTimer = window.setTimeout(() => setDozing(true), DOZE_AFTER_MS);
    let frame = 0;
    const onMove = (event: PointerEvent) => {
      window.clearTimeout(dozeTimer);
      dozeTimer = window.setTimeout(() => setDozing(true), DOZE_AFTER_MS);
      setDozing(false);
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        const box = ref.current?.getBoundingClientRect();
        if (!box) return;
        const dx = event.clientX - (box.left + box.width * 0.69);
        const dy = event.clientY - (box.top + box.height * 0.4);
        const reach = Math.hypot(dx, dy) || 1;
        // Further away, the eyes go further over, up to the edge of the face.
        const pull = Math.min(1, reach / 360);
        lookX.set((dx / reach) * 2.6 * pull);
        lookY.set((dy / reach) * 1.6 * pull);
      });
    };
    window.addEventListener("pointermove", onMove, { passive: true });
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.clearTimeout(dozeTimer);
      cancelAnimationFrame(frame);
    };
  }, [lookX, lookY]);

  // Blinking, at uneven gaps, sometimes twice. Not while dozing (the eyes are shut) or unfocused.
  useEffect(() => {
    if (dozing) return;
    let timer = 0;
    const blink = (twice: boolean) => {
      setShut(true);
      timer = window.setTimeout(() => {
        setShut(false);
        if (twice) timer = window.setTimeout(() => blink(false), 160);
        else schedule();
      }, 130);
    };
    const schedule = () => {
      timer = window.setTimeout(
        () => (document.hasFocus() ? blink(Math.random() < 0.22) : schedule()),
        2400 + Math.random() * 4200,
      );
    };
    schedule();
    return () => window.clearTimeout(timer);
  }, [dozing]);

  useEffect(() => {
    if (hops === 0 || !hopScope.current) return;
    void animateHop(hopScope.current, { y: ["0%", "-14%", "0%"], scaleY: [1, 1.05, 0.96, 1] }, { duration: 0.5, ease: "easeOut" });
  }, [hops, animateHop, hopScope]);

  const eyesShut = shut || dozing;
  const delay = firstShow.current ? (entrance === "quick" ? 0.45 : 1.15) : 0;

  return (
    <m.div
      ref={ref}
      aria-hidden="true"
      className="absolute w-[9%] -translate-x-1/2"
      style={{ aspectRatio: "696 / 563", originY: 1 }}
      initial={firstShow.current ? { ...HOME, opacity: 0, scale: 0.55 } : false}
      animate={away ? AWAY : climb >= 0 ? CLIMB[Math.min(climb, CLIMB.length - 1)] : HOME}
      transition={
        away
          ? { duration: 1.7, times: [0, 0.32, 0.72, 1], ease: "easeInOut" }
          : { duration: 1.1, delay, ease: [0.16, 1, 0.3, 1], scale: { type: "spring", stiffness: 260, damping: 16, delay } }
      }
      onAnimationComplete={() => {
        firstShow.current = false;
      }}
    >
      <div className="ghost-halo" />
      <div className="ghost-contact" />
      <div ref={hopScope} className="absolute inset-0" style={{ transformOrigin: "50% 100%" }}>
        <div className="ghost-bob absolute inset-0" data-dozing={dozing ? "" : undefined}>
          <img src={art.ghost} alt="" draggable={false} className="absolute inset-0 size-full" />
          <m.div className="absolute inset-0" style={{ x: eyeX, y: eyeY }}>
            {EYES.map((eye) => (
              <span key={eye.x}>
                <img
                  src={eye.open}
                  alt=""
                  draggable={false}
                  className="absolute -translate-x-1/2 -translate-y-1/2"
                  style={{ left: `${eye.x}%`, top: `${eye.y}%`, width: `${eye.width}%`, height: `${EYE_HEIGHT}%`, opacity: eyesShut ? 0 : 1 }}
                />
                <img
                  src={eye.shut}
                  alt=""
                  draggable={false}
                  className="absolute -translate-x-1/2 -translate-y-1/2"
                  style={{ left: `${eye.x}%`, top: `${eye.y + 2}%`, width: `${eye.shutWidth}%`, opacity: eyesShut ? 1 : 0 }}
                />
              </span>
            ))}
          </m.div>
        </div>
      </div>
    </m.div>
  );
}

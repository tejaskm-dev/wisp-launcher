import { flushSync } from "react-dom";
import type { Look } from "../data/types";
import "./lookSwitch.css";

/** The dark each look opens on, for the veil where view transitions aren't available. */
const VEIL: Record<Look, string> = { classic: "#0e0d0c", modern: "#0e0d0c", azure: "#070a1f", native: "#0b0d10" };

/** Settings → Appearance → Motion: Reduced always calms it, Full never does, otherwise the computer decides. */
const calm = () => {
  const motion = document.documentElement.dataset.motion;
  return motion === "reduced" || (motion !== "full" && matchMedia("(prefers-reduced-motion: reduce)").matches);
};

type ViewTransitionDocument = Document & { startViewTransition?: (update: () => void) => { finished: Promise<void> } };

/**
 * Switches the interface to another look with a reveal: the new look opens out of `origin` (the card
 * you picked) as a widening circle while the old one sinks back. `apply` makes the change (a settings
 * update); it runs inside the transition, synchronously, so the new look is what the circle shows.
 */
export function switchLook(look: Look, apply: () => void, origin?: { x: number; y: number }) {
  const root = document.documentElement;
  const run = () => {
    flushSync(apply);
    // The app sets these in an effect too; set them now so the new look's sheets apply this frame.
    root.dataset.look = look === "classic" ? "classic" : "modern";
    root.dataset.skin = look;
  };
  if (calm()) {
    apply();
    return;
  }
  const doc = document as ViewTransitionDocument;
  if (!doc.startViewTransition) {
    veil(VEIL[look], run);
    return;
  }
  root.style.setProperty("--look-x", origin ? `${origin.x}px` : "50%");
  root.style.setProperty("--look-y", origin ? `${origin.y}px` : "50%");
  const clear = mark("lookSwitch");
  doc.startViewTransition(run).finished.finally(clear);
}

/** Counts transitions, so one that's cut short doesn't clear the mark of the one replacing it. */
let turns = 0;

/** Marks the root for one kind of transition (its CSS keys off it) and returns what clears it again. */
function mark(kind: "lookSwitch" | "lookBlend") {
  const root = document.documentElement;
  delete root.dataset.lookSwitch;
  delete root.dataset.lookBlend;
  root.dataset[kind] = "";
  const turn = ++turns;
  return () => {
    if (turn === turns) delete root.dataset[kind];
  };
}

/** A small change inside a look (Native's button style or world): a short crossfade. */
export function blendLook(apply: () => void) {
  const doc = document as ViewTransitionDocument;
  if (calm() || !doc.startViewTransition) {
    apply();
    return;
  }
  const clear = mark("lookBlend");
  doc.startViewTransition(() => flushSync(apply)).finished.finally(clear);
}

function veil(color: string, change: () => void) {
  const cover = document.createElement("div");
  cover.className = "look-veil";
  cover.style.background = color;
  document.body.append(cover);
  cover.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 220, easing: "ease-in", fill: "forwards" }).finished.then(() => {
    change();
    cover.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 520, delay: 60, easing: "ease-out", fill: "forwards" }).finished.then(() => cover.remove());
  });
}

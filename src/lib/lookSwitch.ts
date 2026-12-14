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
  doc
    .startViewTransition(async () => {
      run();
      await picturesReady();
    })
    .finished.finally(clear);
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
  doc
    .startViewTransition(async () => {
      flushSync(apply);
      await picturesReady();
    })
    .finished.finally(clear);
}

/** The longest the reveal waits for the new look's pictures; past it, it opens with what's there. */
const PICTURES_CAP_MS = 350;

/** Pictures already loaded and decoded, by address. */
const ready = new Set<string>();

/**
 * Waits for the pictures the page now shows to be loaded and decoded (at most PICTURES_CAP_MS).
 * Each look's pictures only load once it's on, so without this they arrived during the reveal and
 * popped in one by one while the circle opened. The transition holds its first frame while this
 * runs, which for pictures on the local disk is a few tens of milliseconds.
 */
async function picturesReady() {
  const waits: Promise<unknown>[] = [];
  for (const image of document.images) {
    if (image.loading === "lazy" || !image.currentSrc || ready.has(image.currentSrc)) continue;
    const address = image.currentSrc;
    waits.push(image.decode().then(() => ready.add(address), () => {}));
  }
  for (const address of cssPictures()) {
    if (ready.has(address)) continue;
    const image = new Image();
    image.src = address;
    waits.push(image.decode().then(() => ready.add(address), () => {}));
  }
  if (!waits.length) return;
  await Promise.race([Promise.allSettled(waits), new Promise((done) => setTimeout(done, PICTURES_CAP_MS))]);
}

/** The stylesheets' look-specific rules that hold pictures: found once, as the sheets don't change. */
let pictureRules: { selector: string; addresses: string[] }[] | undefined;

/** Hover, press and focus pictures can wait for the pointer. */
const LATER = /:(hover|active|focus|focus-visible|focus-within)\b/;
/** What querySelector can't match: pseudo-elements, which draw for the element they're on. */
const PSEUDO = /::?(before|after|placeholder|selection|backdrop|marker|-webkit-[\w-]+)(\([^)]*\))?/g;
const URL_IN = /url\(\s*(['"]?)([^'")]+)\1\s*\)/g;

/** The CSS pictures of rules that apply now: a look's own art, from its sheet (azure.css, native.css...). */
function cssPictures(): string[] {
  pictureRules ??= collectPictureRules();
  const found: string[] = [];
  for (const { selector, addresses } of pictureRules) {
    try {
      if (document.querySelector(selector)) found.push(...addresses);
    } catch {
      // A selector this browser can't match: its pictures simply aren't waited for.
    }
  }
  return found;
}

function collectPictureRules() {
  const rules: { selector: string; addresses: string[] }[] = [];
  const visit = (list: CSSRuleList, base: string) => {
    for (const rule of list) {
      if (rule instanceof CSSStyleRule) {
        const selector = rule.selectorText;
        if (!/data-(look|skin|material)/.test(selector) || LATER.test(selector)) continue;
        const text = rule.style.cssText;
        if (!text.includes("url(")) continue;
        const addresses = [...text.matchAll(URL_IN)].map((match) => new URL(match[2], base).href);
        const matchable = topLevel(selector)
          .map((part) => part.replace(PSEUDO, "").replace(/[\s>+~]+$/, "").trim() || ":root")
          .join(",");
        rules.push({ selector: matchable, addresses });
      } else if ("cssRules" in rule) {
        visit((rule as CSSGroupingRule).cssRules, base);
      }
    }
  };
  for (const sheet of document.styleSheets) {
    try {
      visit(sheet.cssRules, sheet.href ?? location.href);
    } catch {
      // A sheet from another origin can't be read; Wisp's own all can.
    }
  }
  return rules;
}

/** A selector list's selectors, split at its own commas (not those inside :is() and the like). */
function topLevel(selector: string) {
  const parts: string[] = [];
  let depth = 0;
  let start = 0;
  for (let index = 0; index < selector.length; index++) {
    const char = selector[index];
    if (char === "(" || char === "[") depth++;
    else if (char === ")" || char === "]") depth--;
    else if (char === "," && depth === 0) {
      parts.push(selector.slice(start, index));
      start = index + 1;
    }
  }
  parts.push(selector.slice(start));
  return parts;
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

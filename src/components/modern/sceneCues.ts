import { useSyncExternalStore } from "react";

/**
 * What the Modern home tells the scene behind it: the scene lives outside the page (it fills the
 * whole window, under the banner and the top bar), so the page passes it cues here.
 */
export interface SceneCues {
  /** The pointer is on Play: the ghost looks over at it. */
  lookAtPlay: boolean;
  /** Counts up each time Play is pressed: the ghost hops. */
  hops: number;
  /** A game is starting or running: the ghost has flown up the steps and through the gate. */
  away: boolean;
  /** 0 to 1: how far Home has scrolled down, which dims the scene under the panel. */
  dim: number;
  /**
   * During the welcome, how far up the steps you are: 0 at the foot, one landing for each part
   * that's done, and LANDINGS through the gate. -1 the rest of the time.
   */
  climb: number;
}

/** The welcome's landings (its four parts), and one more: through the gate. */
export const LANDINGS = 5;

let cues: SceneCues = { lookAtPlay: false, hops: 0, away: false, dim: 0, climb: -1 };
const listeners = new Set<() => void>();

export function setSceneCues(patch: Partial<SceneCues> | ((current: SceneCues) => Partial<SceneCues>)) {
  const next = { ...cues, ...(typeof patch === "function" ? patch(cues) : patch) };
  if (Object.keys(next).every((key) => next[key as keyof SceneCues] === cues[key as keyof SceneCues])) return;
  cues = next;
  for (const listener of listeners) listener();
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

/** One thing from the cues (a value, or something worked out from them): re-renders only when it changes. */
export function useSceneCue<T extends string | number | boolean>(select: (cues: SceneCues) => T): T {
  return useSyncExternalStore(subscribe, () => select(cues));
}

import { useSyncExternalStore } from "react";
import { findLaunchers, importFromLaunchers, measureLaunchers, onLauncherImport, pickLauncherFolder, stopLauncherImport } from "../data/api";
import type { FoundLauncher, FoundSetup, LauncherImportOutcome, LauncherImportProgress, SetupSizes } from "../data/types";

/**
 * Bringing things over from other launchers. It lives outside the screen that shows it: copying
 * carries on when the player goes elsewhere, and the choices are still there when they come back.
 */
export const PARTS = ["worlds", "mods", "packs", "screenshots", "settings", "servers"] as const;
export type Part = (typeof PARTS)[number];

export interface LauncherImport {
  /** Null while Wisp is still looking. */
  launchers: FoundLauncher[] | null;
  /** Setups that are in Wisp already, with the instance each became. */
  already: Record<string, string>;
  /** How big each setup is; those not measured yet are missing. */
  sizes: Record<string, SetupSizes>;
  /** Setups that come over. */
  picked: ReadonlySet<string>;
  parts: Record<Part, boolean>;
  /** Worlds that stay behind, by setup. */
  leftOut: Record<string, string[]>;
  names: Record<string, string>;
  /** Set while copying. */
  progress: LauncherImportProgress | null;
  /** What came of it, once done. */
  outcomes: LauncherImportOutcome[] | null;
  error: string | null;
}

const START: LauncherImport = {
  launchers: null,
  already: {},
  sizes: {},
  picked: new Set(),
  parts: { worlds: true, mods: true, packs: true, screenshots: true, settings: true, servers: true },
  leftOut: {},
  names: {},
  progress: null,
  outcomes: null,
  error: null,
};

let state = START;
const listeners = new Set<() => void>();

function set(patch: Partial<LauncherImport>) {
  state = { ...state, ...patch };
  for (const listener of listeners) listener();
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

export const useLauncherImport = (): LauncherImport => useSyncExternalStore(subscribe, () => state);

const failure = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** The setups a launcher's tile stands for: its own, or those of the one whose folder it shares. */
export function setupsOf(launchers: FoundLauncher[], launcher: FoundLauncher): FoundSetup[] {
  return launcher.sameAs ? (launchers.find((other) => other.id === launcher.sameAs)?.setups ?? []) : launcher.setups;
}

/** Whether there'd be anything in it with these parts. */
export function holds(setup: FoundSetup, parts: Record<Part, boolean>): boolean {
  return (parts.worlds && setup.worlds.length > 0) || (parts.mods && setup.mods > 0) || (parts.packs && setup.packs > 0) || (parts.screenshots && setup.screenshots > 0) || (parts.settings && setup.settings) || (parts.servers && setup.servers > 0);
}

/** How many bytes come over, or null while some of them aren't measured. */
export function totalSize({ launchers, picked, sizes, parts, leftOut }: LauncherImport): number | null {
  let total = 0;
  for (const setup of (launchers ?? []).flatMap((launcher) => launcher.setups)) {
    if (!picked.has(setup.id)) continue;
    const size = sizes[setup.id];
    if (!size) return null;
    if (parts.worlds) for (const [folder, bytes] of Object.entries(size.worlds)) if (!leftOut[setup.id]?.includes(folder)) total += bytes;
    total += (parts.mods ? size.mods : 0) + (parts.packs ? size.packs : 0) + (parts.screenshots ? size.screenshots : 0);
  }
  return total;
}

let looking: Promise<void> | null = null;

/** Looks for launchers, again too. What was chosen stays chosen; what's new is ticked. */
export function look(): Promise<void> {
  if (state.progress) return Promise.resolve();
  looking ??= (async () => {
    try {
      const { launchers, already } = await findLaunchers();
      const known = new Set((state.launchers ?? []).flatMap((launcher) => launcher.setups.map((setup) => setup.id)));
      const all = launchers.flatMap((launcher) => launcher.setups.map((setup) => setup.id));
      set({ launchers, already, picked: new Set(all.filter((id) => (known.has(id) ? state.picked.has(id) : true) && !(id in already))), error: null });
      set({ sizes: await measureLaunchers() });
    } catch (error) {
      set({ launchers: state.launchers ?? [], error: failure(error) });
    } finally {
      looking = null;
    }
  })();
  return looking;
}

/** Lets the player pick a folder and adds what's in it, ticked. */
export async function addFolder() {
  try {
    const launcher = await pickLauncherFolder();
    if (!launcher) return;
    const others = (state.launchers ?? []).filter((known) => known.id !== launcher.id);
    set({ launchers: [...others, launcher], picked: new Set([...state.picked, ...launcher.setups.map((setup) => setup.id)]), error: null });
    set({ sizes: await measureLaunchers() });
  } catch (error) {
    set({ error: failure(error) });
  }
}

export function pick(ids: string[], on: boolean) {
  const picked = new Set(state.picked);
  for (const id of ids) {
    if (on) picked.add(id);
    else picked.delete(id);
  }
  set({ picked });
}

export const setPart = (part: Part, on: boolean) => set({ parts: { ...state.parts, [part]: on } });
export const rename = (setup: string, name: string) => set({ names: { ...state.names, [setup]: name } });

export function leaveOut(setup: string, world: string, out: boolean) {
  const now = (state.leftOut[setup] ?? []).filter((folder) => folder !== world);
  set({ leftOut: { ...state.leftOut, [setup]: out ? [...now, world] : now } });
}

/** Copies everything chosen. Resolves with what came of it, or null if it couldn't start. */
export async function bringOver(): Promise<LauncherImportOutcome[] | null> {
  if (state.progress) return null;
  const { parts, picked, leftOut, names } = state;
  const wishes = (state.launchers ?? [])
    .flatMap((launcher) => launcher.setups)
    .filter((setup) => picked.has(setup.id))
    .map((setup) => ({
      setup: setup.id,
      name: names[setup.id]?.trim() || null,
      worlds: parts.worlds ? setup.worlds.map((world) => world.folder).filter((folder) => !leftOut[setup.id]?.includes(folder)) : [],
      mods: parts.mods,
      packs: parts.packs,
      screenshots: parts.screenshots,
      settings: parts.settings,
      servers: parts.servers,
    }));
  if (wishes.length === 0) return null;
  set({ progress: { setup: wishes[0].setup, index: 0, count: wishes.length, doneBytes: 0, totalBytes: 0 }, outcomes: null, error: null });
  const stopListening = onLauncherImport((progress) => state.progress && set({ progress }));
  try {
    const outcomes = await importFromLaunchers(wishes);
    const came = Object.fromEntries(outcomes.flatMap((outcome) => (outcome.instance ? [[outcome.setup, outcome.instance.id]] : [])));
    set({ progress: null, outcomes, already: { ...state.already, ...came }, picked: new Set([...state.picked].filter((id) => !(id in came))) });
    return outcomes;
  } catch (error) {
    set({ progress: null, error: failure(error) });
    return null;
  } finally {
    stopListening();
  }
}

let watching = 0;
/** Counts a screen that shows how it goes, until the returned function is called. */
export function watch(): () => void {
  watching += 1;
  return () => {
    watching -= 1;
  };
}
/** Whether the player can see how it went without being told. */
export const isWatched = () => watching > 0;

export const stopBringing = () => void stopLauncherImport();
/** Back to the grid from what came of it. */
export const again = () => set({ outcomes: null });
/** For tests. */
export const resetLauncherImport = () => set(START);

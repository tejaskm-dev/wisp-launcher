import { useSyncExternalStore } from "react";
import { getSync, onSyncActivity, onSyncChange, startSync } from "../data/api";
import type { FolderKind, SyncActivity, SyncOverview, SyncPlan } from "../data/types";

/**
 * Where cloud sync stands, shared by the top bar, Home and the sync page: the first sync can take
 * minutes, and it goes on (and stays visible) while you move between them.
 */
export interface SyncLive {
  /** Null until it's first read. */
  overview: SyncOverview | null;
  /** What's moving. Steady: a blink of a background check never shows, and nothing flickers between two items. */
  activity: SyncActivity | null;
  /** Sync being turned on right now, and with what. */
  starting: SyncTarget | null;
  /** Why turning it on didn't work, until the next try. */
  startFailure: { path: string; message: string } | null;
  /** Why where it stands couldn't be read. */
  readFailure: string | null;
}

export interface SyncTarget {
  path: string;
  label: string;
  kind: FolderKind;
  plan: SyncPlan | null;
  /** The computers already syncing there. */
  from: string[];
}

const NOTHING: SyncLive = { overview: null, activity: null, starting: null, startFailure: null, readFailure: null };
/** Work shorter than this isn't worth a word. */
const SHOW_AFTER_MS = 450;
/** How long the last item stays up once nothing moves (the next one usually follows). */
const KEEP_MS = 900;

let live = NOTHING;
let stop: (() => void) | null = null;
/** When this stretch of work began; items following each other closely are one stretch. */
let busySince: number | null = null;
let showing: number | undefined;
let ending: number | undefined;
const listeners = new Set<() => void>();

function set(patch: Partial<SyncLive>) {
  live = { ...live, ...patch };
  for (const listener of listeners) listener();
}

function heard(activity: SyncActivity | null) {
  window.clearTimeout(showing);
  if (activity === null) {
    window.clearTimeout(ending);
    ending = window.setTimeout(() => {
      busySince = null;
      if (live.activity) set({ activity: null });
    }, KEEP_MS);
    return;
  }
  window.clearTimeout(ending);
  busySince ??= Date.now();
  const wait = busySince + SHOW_AFTER_MS - Date.now();
  if (live.activity || wait <= 0) set({ activity });
  else showing = window.setTimeout(() => set({ activity }), wait);
}

let reads = 0;

/** Reads where sync stands (when something first shows it, and to try again). */
export function readSync() {
  const read = ++reads;
  if (live.readFailure) set({ readFailure: null });
  getSync().then(
    // Something newer may have come in while this was read.
    (overview) => read === reads && live.overview === null && set({ overview }),
    (failure: unknown) => read === reads && set({ readFailure: failure instanceof Error ? failure.message : String(failure) }),
  );
}

/** Listens while anything shows sync (the top bar always does), and starts afresh after that. */
function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  if (!stop) {
    readSync();
    const stopChanges = onSyncChange((overview) => set({ overview }));
    const stopActivity = onSyncActivity(heard);
    stop = () => {
      stopChanges();
      stopActivity();
      window.clearTimeout(showing);
      window.clearTimeout(ending);
      busySince = null;
      reads += 1;
      live = NOTHING;
    };
  }
  return () => {
    listeners.delete(listener);
    if (listeners.size > 0) return;
    stop?.();
    stop = null;
  };
}

/** One part of where sync stands; the component redraws only when that part changes. */
export function useSyncLive<T>(part: (live: SyncLive) => T): T {
  return useSyncExternalStore(subscribe, () => part(live));
}

/** Puts a command's answer up everywhere at once. */
export function showOverview(overview: SyncOverview) {
  set({ overview });
}

/** Turns sync on (or whatever `work` does to turn it on), with the first sync showing as it happens. */
export async function turnOnSync(target: SyncTarget, work: () => Promise<SyncOverview> = () => startSync(target.path)): Promise<SyncOverview> {
  set({ starting: target, startFailure: null });
  try {
    const overview = await work();
    set({ overview, starting: null });
    return overview;
  } catch (failure) {
    set({ starting: null, startFailure: { path: target.path, message: failure instanceof Error ? failure.message : String(failure) } });
    throw failure;
  }
}

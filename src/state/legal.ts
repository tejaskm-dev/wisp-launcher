import { useSyncExternalStore } from "react";
import type { LegalId } from "../data/legal";

/** Who a report is about, and what they wrote when it's about one message. */
export interface Reported {
  name: string;
  /** Their friend key, when they're someone in Friends (a player on a server has none). */
  key?: string;
  /** Their short friend code. */
  friendCode?: string;
  message?: { text: string; at: number };
  /** The server it happened on. */
  server?: string;
  /** Wisp can block them: they're in Friends, and not blocked yet. */
  canBlock?: boolean;
}

interface Open {
  reading: LegalId | null;
  reporting: Reported | null;
}

// Both can be asked for from anywhere (Settings, the welcome, a chat message), so they aren't any
// page's own: components/legal/LegalWindows shows whichever is open, over everything.
let open: Open = { reading: null, reporting: null };
const listeners = new Set<() => void>();
const change = (next: Partial<Open>) => {
  open = { ...open, ...next };
  listeners.forEach((listener) => listener());
};
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

export const readLegal = (reading: LegalId) => change({ reading });
export const closeLegal = () => change({ reading: null });
export const report = (reporting: Reported) => change({ reporting });
export const closeReport = () => change({ reporting: null });
export const useLegalWindows = (): Open => useSyncExternalStore(subscribe, () => open);

import { useSyncExternalStore } from "react";

interface Open {
  /** An invite link's code: a friend's, or a server's ("WISP-…"). */
  code: string | null;
  /** A link a stranger wrote, to look at before it opens. */
  link: string | null;
}

// Links are pressed in a chat or outside Wisp, and what they open belongs to no page:
// components/friends/InviteWindows shows it, over whichever is open.
let open: Open = { code: null, link: null };
const listeners = new Set<() => void>();
const change = (next: Partial<Open>) => {
  open = { ...open, ...next };
  listeners.forEach((listener) => listener());
};
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

export const openInvite = (code: string) => change({ code });
export const closeInvite = () => change({ code: null });
export const askAboutLink = (link: string) => change({ link });
export const closeLink = () => change({ link: null });
export const useInviteWindows = (): Open => useSyncExternalStore(subscribe, () => open);

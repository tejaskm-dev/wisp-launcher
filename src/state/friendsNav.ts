import type { Conversation } from "../data/types";

/**
 * Where the Friends page should go next, asked from elsewhere (a notification, a toast): a
 * conversation, the requests, or a friend's server to join. The page takes it when it opens, or at
 * once if it's open already.
 */
export type FriendsTarget = { conversation: Conversation } | { requests: true } | { join: { code: string; serverId: string } };

let pending: FriendsTarget | null = null;
const listeners = new Set<(target: FriendsTarget) => void>();

export function requestFriendsView(target: FriendsTarget) {
  if (listeners.size === 0) {
    pending = target;
    return;
  }
  for (const listener of listeners) listener(target);
}

/** The Friends page listens while it's open; whatever was asked before it opened comes first. */
export function onFriendsView(listener: (target: FriendsTarget) => void): () => void {
  listeners.add(listener);
  if (pending) {
    const target = pending;
    pending = null;
    listener(target);
  }
  return () => listeners.delete(listener);
}

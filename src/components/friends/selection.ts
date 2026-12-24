import type { Conversation } from "../../data/types";

/** What's open on the Friends page. */
export type Selection = { kind: "home" } | { kind: "friend"; code: string } | { kind: "party"; id: string } | { kind: "server"; conversation: Conversation };

export const selectionKey = (selection: Selection) => (selection.kind === "friend" ? selection.code : selection.kind === "party" ? selection.id : selection.kind === "server" ? selection.conversation : selection.kind);

export const sameSelection = (a: Selection, b: Selection) => a.kind === b.kind && selectionKey(a) === selectionKey(b);

/** What a conversation's key opens ("friend:…", "server:…", "party:…"). */
export function selectionOf(conversation: Conversation): Selection {
  if (conversation.startsWith("friend:")) return { kind: "friend", code: conversation.slice("friend:".length) };
  if (conversation.startsWith("server:")) return { kind: "server", conversation };
  return { kind: "party", id: conversation.slice("party:".length) };
}

/** The server that's open, if one is. */
export const openServer = (selection: Selection): Conversation | null => (selection.kind === "server" ? selection.conversation : null);

/** The chat after (or before) the open one, round and round. From elsewhere: the first, or the last. */
export function stepThrough(order: Selection[], selected: Selection, by: 1 | -1): Selection | null {
  if (order.length === 0) return null;
  const at = order.findIndex((selection) => sameSelection(selection, selected));
  return order[by === 1 ? (at + 1) % order.length : at <= 0 ? order.length - 1 : at - 1];
}

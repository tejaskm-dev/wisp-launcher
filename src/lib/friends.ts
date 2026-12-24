import type { Availability, ChatMessage, Conversation, Friend, FriendStatus, NotificationCategory, ServerCard, ServerChatSummary, WispNotification } from "../data/types";
import { loaderName, timeAgo } from "./format";

// ── Friend codes ──

/** The letters friend codes use (Crockford's base 32: no I, L, O or U). */
const CODE_LETTERS = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/**
 * What someone typed into "Add a friend", tidied as they type: upper case, look-alikes read as
 * the letter meant (O as 0, I and L as 1), dashes put in every four. Full keys (npub…) and other
 * text are left as they are.
 */
export function formatFriendCode(typed: string): string {
  const trimmed = typed.trim();
  if (/^(nostr:)?npub1/i.test(trimmed) || /^[0-9a-f]{20,}$/i.test(trimmed)) return trimmed;
  // A server's join code, typed a key at a time: "WI" and "WIS" too, or the I would turn into a 1
  // before the code is whole (friend codes never hold an I).
  if (/^wisp/i.test(trimmed) || /^wis?$/i.test(trimmed)) return trimmed.toUpperCase();
  const letters = trimmed
    .toUpperCase()
    .replace(/[^0-9A-Z]/g, "")
    .replace(/O/g, "0")
    .replace(/[IL]/g, "1")
    .slice(0, 12);
  return letters.match(/.{1,4}/g)?.join("-") ?? "";
}

export type TypedCode = "short" | "key" | "server-code" | "partial" | "nothing";

/** What a typed code looks like, before asking anyone. */
export function readTypedCode(typed: string): TypedCode {
  const trimmed = typed.trim();
  if (!trimmed) return "nothing";
  if (/^(nostr:)?npub1[02-9ac-hj-np-z]{58}$/.test(trimmed) || /^[0-9a-f]{64}$/i.test(trimmed)) return "key";
  if (/^wisp[-\s]?/i.test(trimmed)) return "server-code";
  const letters = formatFriendCode(trimmed).replace(/-/g, "");
  if ([...letters].some((letter) => !CODE_LETTERS.includes(letter))) return "nothing";
  return letters.length === 12 ? "short" : letters.length > 0 ? "partial" : "nothing";
}

/** A Minecraft name as typed (an @ in front is fine), or null if it can't be one. A gamertag is
 *  the same name with spaces, a # before its number, or the dot servers put in front. */
export function readMinecraftName(typed: string): string | null {
  const name = typed.trim().replace(/^[@.]/, "").replace(/#/g, "").trim().replace(/\s+/g, "_");
  return /^[A-Za-z0-9_]{1,20}$/.test(name) ? name : null;
}

/** "npub1abc…wxyz" */
export const shortKey = (code: string) => (code.length > 16 ? `${code.slice(0, 9)}…${code.slice(-4)}` : code);

// ── Presence ──

export type PresenceTone = "hosting" | "playing" | "online" | "away" | "busy" | "offline";

export interface Presence {
  tone: PresenceTone;
  /** "Playing Cozy Isles · Lighthouse", "Away", "Last seen 3h ago". */
  line: string;
  /** Sorts friends: lower comes first. */
  rank: number;
}

/** "Fabric 26.3 · 40 mods", "Paper 26.3". */
export function serverLine(server: ServerCard): string {
  const runs = server.software ? server.software.charAt(0).toUpperCase() + server.software.slice(1) : loaderName(server.loader);
  return [`${runs} ${server.gameVersion}`, server.mods > 0 ? `${server.mods} mods` : null].filter(Boolean).join(" · ");
}

/** What a friend is up to, in a line, and how it should look. */
export function presenceOf(friend: Pick<Friend, "status" | "availability" | "hosting" | "lastSeen">, now: number): Presence {
  if (friend.hosting.length > 0) {
    const server = friend.hosting[0];
    return { tone: "hosting", line: server.starting && !server.online ? `Starting ${server.name}` : `Hosting ${server.name}`, rank: 0 };
  }
  if (friend.status.state === "playing") return { tone: friend.availability === "busy" ? "busy" : "playing", line: playingLine(friend.status), rank: 1 };
  if (friend.status.state === "online") {
    if (friend.availability === "away") return { tone: "away", line: "Away", rank: 3 };
    if (friend.availability === "busy") return { tone: "busy", line: "Do not disturb", rank: 2 };
    return { tone: "online", line: "In Wisp", rank: 2 };
  }
  return { tone: "offline", line: friend.lastSeen ? `Last seen ${timeAgo(friend.lastSeen, now)}` : "Offline", rank: 4 };
}

function playingLine(status: Extract<FriendStatus, { state: "playing" }>): string {
  const what = [status.label, status.world].filter(Boolean).join(" · ");
  return what ? `Playing ${what}` : "Playing Minecraft";
}

export const isOnline = (friend: Pick<Friend, "status" | "hosting">) => friend.status.state !== "offline" || friend.hosting.length > 0;

/** What you pick for yourself, and what it says. */
export const AVAILABILITY: Record<Availability, { label: string; hint: string }> = {
  online: { label: "Online", hint: "Friends see you're around." },
  away: { label: "Away", hint: "Around, but not at the keyboard." },
  busy: { label: "Do not disturb", hint: "Alerts stay quiet. Everything waits in the bell." },
  invisible: { label: "Invisible", hint: "You look offline, and still see everyone." },
};

// ── The friends list ──

export type FriendTab = "online" | "all" | "pending" | "blocked";

/** Favourites first, then hosting, playing, online, away, and the rest by when they were last on. */
export function sortFriends(friends: Friend[], now: number): Friend[] {
  return [...friends].sort((a, b) => {
    if (Boolean(a.favorite) !== Boolean(b.favorite)) return a.favorite ? -1 : 1;
    const rank = presenceOf(a, now).rank - presenceOf(b, now).rank;
    if (rank !== 0) return rank;
    const seen = (b.lastSeen ?? 0) - (a.lastSeen ?? 0);
    return seen !== 0 ? seen : a.name.localeCompare(b.name);
  });
}

/** The friends a tab shows, matching what's typed (name, nickname, or what they're doing). */
export function filterFriends(friends: Friend[], tab: FriendTab, query: string, now: number): Friend[] {
  const term = query.trim().toLowerCase();
  return sortFriends(friends, now).filter((friend) => {
    if (tab === "online" && !isOnline(friend)) return false;
    if (!term) return true;
    const haystack = [friend.name, friend.profile.name, friend.nickname ?? "", presenceOf(friend, now).line, friend.note ?? ""].join(" ").toLowerCase();
    return haystack.includes(term);
  });
}

export interface FriendSection {
  key: "favorites" | "hosting" | "online" | "offline";
  title: string;
  friends: Friend[];
}

/** The list in sections: favourites, who's on, who isn't. */
/** The server of theirs you can join right now, if any. */
export function joinableServer(friend: Friend): ServerCard | null {
  return friend.hosting.find((server) => server.online) ?? null;
}

export function sectionFriends(friends: Friend[], now: number): FriendSection[] {
  const sorted = sortFriends(friends, now);
  const sections: FriendSection[] = [
    { key: "favorites", title: "Favourites", friends: sorted.filter((friend) => friend.favorite) },
    // Who you can join right now comes first, the way game friends lists order by availability.
    { key: "hosting", title: "Hosting now", friends: sorted.filter((friend) => !friend.favorite && joinableServer(friend) !== null) },
    { key: "online", title: "Online", friends: sorted.filter((friend) => !friend.favorite && joinableServer(friend) === null && isOnline(friend)) },
    { key: "offline", title: "Offline", friends: sorted.filter((friend) => !friend.favorite && !isOnline(friend)) },
  ];
  return sections.filter((section) => section.friends.length > 0);
}

// ── Chat ──

/** Messages from one sender this close together sit in one group. */
const GROUP_GAP_MS = 5 * 60 * 1000;

export type Ticks = "sending" | "sent" | "delivered" | "read" | "failed";

/** How far one of your messages has got, for its ticks. */
export function ticksOf(message: ChatMessage): Ticks {
  if (message.delivery === "failed") return "failed";
  if (message.delivery === "sending") return "sending";
  if ((message.readBy?.length ?? 0) > 0) return "read";
  if ((message.deliveredTo?.length ?? 0) > 0) return "delivered";
  return "sent";
}

export const TICK_LABELS: Record<Ticks, string> = {
  sending: "Sending",
  sent: "Sent",
  delivered: "Delivered",
  read: "Read",
  failed: "Not sent",
};

/** "Today", "Yesterday", "Monday", or "12 March" (with the year when it isn't this one). */
export function dayLabel(at: number, now: number): string {
  const day = startOfDay(at);
  const today = startOfDay(now);
  const days = Math.round((today - day) / 86_400_000);
  if (days === 0) return "Today";
  if (days === 1) return "Yesterday";
  const date = new Date(at);
  if (days > 1 && days < 7) return date.toLocaleDateString(undefined, { weekday: "long" });
  const sameYear = date.getFullYear() === new Date(now).getFullYear();
  return date.toLocaleDateString(undefined, sameYear ? { day: "numeric", month: "long" } : { day: "numeric", month: "long", year: "numeric" });
}

function startOfDay(at: number): number {
  const date = new Date(at);
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

/** "14:05" (or the locale's own way). */
export const clockTime = (at: number) => new Date(at).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

export type ChatRow =
  | { kind: "day"; key: string; label: string }
  | { kind: "group"; key: string; from: string; mine: boolean; messages: ChatMessage[] }
  | { kind: "card"; key: string; message: ChatMessage; mine: boolean }
  | { kind: "notice"; key: string; message: ChatMessage }
  /** "/me waves" on a server: "Alex waves", a line of its own. */
  | { kind: "action"; key: string; message: ChatMessage; mine: boolean }
  /** "New" above the first message that wasn't read when the chat opened. */
  | { kind: "unread"; key: string };

/**
 * A conversation laid out for the screen: a line for each day, a group for each run of messages
 * from one person (a few minutes apart at most), invites as cards, Wisp's own notes on their own.
 */
export function layoutChat(messages: ChatMessage[], me: string, now: number, firstUnread: string | null = null): ChatRow[] {
  const rows: ChatRow[] = [];
  let lastDay = "";
  for (const message of messages) {
    const day = dayLabel(message.at, now);
    if (day !== lastDay) {
      rows.push({ kind: "day", key: `day-${message.at}`, label: day });
      lastDay = day;
    }
    if (message.id === firstUnread) rows.push({ kind: "unread", key: "unread" });
    const mine = message.from === me;
    const type = message.kind?.type;
    if (type === "notice") {
      rows.push({ kind: "notice", key: message.id, message });
      continue;
    }
    if (type === "server-invite" || type === "party-invite") {
      rows.push({ kind: "card", key: message.id, message, mine });
      continue;
    }
    if (message.action) {
      rows.push({ kind: "action", key: message.id, message, mine });
      continue;
    }
    const previous = rows[rows.length - 1];
    const last = previous?.kind === "group" ? previous.messages[previous.messages.length - 1] : null;
    // On a server, what's said from Wisp and what's said in the game are marked apart.
    if (previous?.kind === "group" && previous.from === message.from && last && message.at - last.at <= GROUP_GAP_MS && Boolean(last.viaWisp) === Boolean(message.viaWisp)) {
      previous.messages.push(message);
    } else {
      rows.push({ kind: "group", key: `group-${message.id}`, from: message.from, mine, messages: [message] });
    }
  }
  return rows;
}

/** The first of the last `unread` messages from others: where "New" goes. */
export function firstUnreadOf(messages: ChatMessage[], me: string, unread: number): string | null {
  if (unread <= 0) return null;
  const theirs = messages.filter((message) => message.from !== me && message.kind?.type !== "notice");
  return theirs[Math.max(0, theirs.length - unread)]?.id ?? null;
}

/** `next`, with each message that hasn't changed kept as the object it was: its row needn't be drawn again. */
export function keepSame(before: ChatMessage[], next: ChatMessage[]): ChatMessage[] {
  const known = new Map(before.map((message) => [message.id, message]));
  return next.map((message) => {
    const old = known.get(message.id);
    return old && JSON.stringify(old) === JSON.stringify(message) ? old : message;
  });
}

/** Ours that were on their way and came back under the host's own id: the ids they have now (they aren't new). */
export function cameBack(before: ChatMessage[], next: ChatMessage[], me: string): string[] {
  const had = new Set(before.map((message) => message.id));
  const has = new Set(next.map((message) => message.id));
  const waiting = before.filter((message) => message.from === me && message.delivery === "sending" && !has.has(message.id)).map((message) => message.at);
  if (waiting.length === 0) return [];
  // In the order they went: a message's words can change on the way ("/me waves" becomes "waves").
  return next.filter((message) => message.from === me && message.viaWisp && !had.has(message.id)).slice(0, waiting.length).map((message) => message.id);
}

/** The message a reply answers, shortened for the quote above it. */
export function quoteOf(messages: ChatMessage[], id: string | undefined): ChatMessage | null {
  if (!id) return null;
  return messages.find((message) => message.id === id) ?? null;
}

/** The longest message, as Wisp's Rust side keeps it (crates/wisp-core/src/social.rs). */
export const CHAT_LIMIT = 1000;

/** Who's typing, in words: "Juniper is typing", "Juniper and Arlo are typing", "Several people are typing". */
export function typingLine(names: string[]): string | null {
  if (names.length === 0) return null;
  if (names.length === 1) return `${names[0]} is typing`;
  if (names.length === 2) return `${names[0]} and ${names[1]} are typing`;
  return "Several people are typing";
}

// ── Servers' chat ──

/** The longest line a server's chat takes, from Wisp as in the game (wisp_core::server_chat::TEXT_LIMIT). */
export const SERVER_CHAT_LIMIT = 256;

/** Whether a conversation is a Minecraft server's chat. */
export const isServerChat = (conversation: Conversation) => conversation.startsWith("server:");

/** Up, or on its way up, or you're on it. */
export const isServerUp = (server: ServerChatSummary) => server.playing || server.state === "running" || server.state === "starting";

/** How many servers the list shows before "Show more" (every address you ever played on ends up in it). */
export const SERVERS_AT_ONCE = 5;

/**
 * The servers a tab lists: under Online the ones that are up (and any with something unread, or
 * open right now), under All every one. What's typed searches them all, by name, host and address.
 * The ones you're playing on come first, then the ones that are up, then by when someone last spoke.
 */
export function listServers(servers: ServerChatSummary[], tab: FriendTab, query: string, open: Conversation | null): ServerChatSummary[] {
  const term = query.trim().toLowerCase();
  const rank = (server: ServerChatSummary) => (server.playing ? 0 : server.state === "running" ? 1 : server.state === "starting" ? 2 : 3);
  return servers
    .filter((server) => {
      if (term) return [server.name, server.hostName ?? "", server.address ?? ""].join(" ").toLowerCase().includes(term);
      return tab === "all" || (tab === "online" && (isServerUp(server) || server.unread > 0 || server.conversation === open));
    })
    .sort((a, b) => {
      const ranks = rank(a) - rank(b);
      // The ones that are up keep their places: sorted by who spoke last, they'd swap as people talk.
      return ranks !== 0 || rank(a) < 3 ? ranks : (b.last?.at ?? 0) - (a.last?.at ?? 0);
    });
}

/** The first few of a long list, with every one that's unread or open among them. */
export function firstServers(servers: ServerChatSummary[], open: Conversation | null): ServerChatSummary[] {
  // One more would take the room "Show more" does.
  if (servers.length <= SERVERS_AT_ONCE + 1) return servers;
  return servers.filter((server, index) => index < SERVERS_AT_ONCE || server.unread > 0 || server.conversation === open);
}

/** "Alex", "Alex and Steve", "Alex, Steve and 3 more". */
export function namesLine(names: string[]): string {
  if (names.length <= 2) return names.join(" and ");
  return names.length === 3 ? `${names[0]}, ${names[1]} and ${names[2]}` : `${names[0]}, ${names[1]} and ${names.length - 2} more`;
}

/** "Alex: over here", "Alex waves", "You: on my way". */
export function lastLine(message: ChatMessage, player: string | null): string {
  const who = message.from === "me" ? (message.action ? (player ?? "You") : "You") : playerOf(message.from);
  return message.action ? `${who} ${message.text}` : `${who}: ${message.text}`;
}

/** The player a server's message is from ("mc:Alex"). */
export const playerOf = (from: string) => (from.startsWith("mc:") ? from.slice("mc:".length) : from);

/** How many are on, as far as Wisp knows: "3 of 10 on", "Nobody's on". */
function countLine(server: ServerChatSummary): string | null {
  if (server.online === null) return null;
  if (server.online === 0) return "Nobody's on";
  return server.maxPlayers ? `${server.online} of ${server.maxPlayers} on` : `${server.online} on`;
}

/** The line under a server's name in the list: what was said while you were away, else who's there. */
export function serverRowLine(server: ServerChatSummary): string {
  if (server.unread > 0 && server.last) return lastLine(server.last, server.player);
  if (server.playing) return "You're playing here";
  if (server.state === "starting") return "Starting up";
  if (server.kind === "own") return server.state === "running" ? (server.players.length > 0 ? namesLine(server.players) : "Up, nobody's on") : "Stopped";
  if (server.kind === "friend") return [`${server.hostName}'s server`, server.state === "running" && server.online ? `${server.online} on` : null].filter(Boolean).join(" · ");
  return server.address && server.address !== server.name ? server.address : "You're not on it";
}

/** The line under a server's name in its chat: whose it is, and who's on (just how many, where the names are listed anyway). */
export function serverHeadline(server: ServerChatSummary, names = true): string {
  if (server.state === "starting") return "Starting up";
  const whose = server.kind === "friend" ? `${server.hostName}'s server` : server.kind === "address" && server.address !== server.name ? server.address : null;
  const here = server.playing ? "You're playing here" : null;
  if (server.state === "running") {
    const on = names && !server.playing && server.players.length > 0 ? `${namesLine(server.players)} ${server.players.length === 1 ? "is" : "are"} on` : countLine(server);
    return [here ?? whose, on].filter(Boolean).join(" · ") || "Up";
  }
  return [whose, server.kind === "own" ? "Stopped" : server.kind === "friend" ? "Not running" : "You're not on it"].filter(Boolean).join(" · ");
}

// ── Notifications ──

export interface NotificationSection {
  key: "new" | "earlier";
  title: string;
  items: WispNotification[];
}

/** Unread ones under New, the rest under Earlier, newest first in each. */
export function sectionNotifications(items: WispNotification[], unreadOnly: boolean): NotificationSection[] {
  const sorted = [...items].sort((a, b) => b.at - a.at);
  const sections: NotificationSection[] = [
    { key: "new", title: "New", items: sorted.filter((item) => !item.read) },
    { key: "earlier", title: "Earlier", items: unreadOnly ? [] : sorted.filter((item) => item.read) },
  ];
  return sections.filter((section) => section.items.length > 0);
}

export const CATEGORY_LABELS: Record<NotificationCategory, string> = {
  "friend-requests": "Friend requests",
  messages: "Messages",
  invites: "Invites",
  "friend-activity": "Friends",
  servers: "Your servers",
  joining: "Joining",
  system: "Wisp",
};

/** A notification's title with how many folded into it: "Juniper (3)". */
export const notificationTitle = (item: WispNotification) => (item.count > 1 ? `${item.title} (${item.count})` : item.title);

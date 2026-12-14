// Made-up friends for the browser preview (`pnpm dev`, then add `?friends=on` to the address) and
// for tests: a whole friends list, conversations and notifications, kept in memory and changed by
// the same calls the desktop app answers. Nothing here leaves the page.

import type { ChatMessage, Friend, FriendLookup, NotificationList, ServerCard, SocialView, WispNotification } from "./types";

export const ME = "npub1mewisppreview000000000000000000000000000000000000000000000";
const HOUR = 3_600_000;
const MINUTE = 60_000;

const key = (name: string) => `npub1${name.toLowerCase().padEnd(10, "x")}${"q".repeat(48)}`.slice(0, 63);

export const COZY_ISLES: ServerCard = { id: "cozy-isles", name: "Cozy Isles", gameVersion: "26.3", loader: "fabric", loaderVersion: "0.17.2", online: true, players: 3, maxPlayers: 10, mods: 42 };

/** A made-up short friend code for a name, in the real codes' alphabet. */
function fakeCode(name: string): string {
  const alphabet = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
  let hash = 7;
  for (const letter of name) hash = (Math.imul(hash, 31) + letter.charCodeAt(0)) >>> 0;
  let code = "";
  for (let index = 0; index < 12; index++) {
    hash = (Math.imul(hash, 1103515245) + 12345) >>> 0;
    code += alphabet[(hash >>> 16) & 31];
  }
  return code.match(/.{4}/g)!.join("-");
}

function friend(name: string, rest: Partial<Friend>, now: number): Friend {
  return {
    code: key(name),
    friendCode: fakeCode(name),
    profile: { name, face: null },
    since: now - 40 * 24 * HOUR,
    lastSeen: now - 2 * MINUTE,
    name: rest.nickname ?? name,
    status: { state: "online" },
    availability: "online",
    note: null,
    hosting: [],
    unread: 0,
    ...rest,
  };
}

function freshView(now: number): SocialView {
  const juniper = friend("Juniper", { favorite: true, status: { state: "playing", label: "Cozy Isles", world: "Lighthouse", since: now - 50 * MINUTE }, hosting: [COZY_ISLES], unread: 2, note: "come build the docks" }, now);
  const friends: Friend[] = [
    juniper,
    friend("Arlo", { note: "castle phase two", unread: 0 }, now),
    friend("Mika", { availability: "away", note: "brb dinner" }, now),
    friend("Rowan", { availability: "busy", status: { state: "playing", label: "Skyblock+", world: null, since: now - 20 * MINUTE } }, now),
    friend("Sable", { status: { state: "offline" }, lastSeen: now - 3 * HOUR, muted: true }, now),
    friend("Theodore", { nickname: "Theo", status: { state: "offline" }, lastSeen: now - 50 * HOUR }, now),
  ];
  return {
    enabled: true,
    relaysConnected: 5,
    relays: ["wss://nos.lol", "wss://relay.primal.net", "wss://nostr.mom", "wss://offchain.pub", "wss://relay.snort.social"],
    code: ME,
    friendCode: "K7M2-9QXA-4F2P",
    profile: { name: "Tess", face: null },
    shareActivity: true,
    availability: "online",
    statusText: null,
    readReceipts: true,
    findableByName: true,
    minecraftName: "Tess",
    blocked: [{ code: key("Spammy"), name: "Spammy", at: now - 9 * 24 * HOUR }],
    friends,
    incoming: [{ code: key("Wren"), profile: { name: "Wren", face: null }, note: "from the discord!", at: now - 25 * MINUTE }],
    outgoing: [{ code: key("Basil"), profile: { name: "Basil", face: null }, note: null, at: now - 26 * HOUR }],
    party: null,
    invites: [{ party: { id: "build-night", name: "Build night", leader: juniper.code, members: [juniper.code, key("Arlo")], created: now - HOUR }, from: juniper.code, at: now - 40 * MINUTE }],
    serverInvites: [{ server: COZY_ISLES, from: juniper.code, at: now - 12 * MINUTE }],
    partyChat: null,
    conversations: [],
  };
}

function freshChats(view: SocialView, now: number): Record<string, ChatMessage[]> {
  const [juniper, arlo] = view.friends;
  const j = juniper.code;
  return {
    [`friend:${j}`]: [
      { id: "n1", from: j, text: "You and Juniper are friends now. Say hi!", at: now - 30 * HOUR, kind: { type: "notice" } },
      { id: "m1", from: j, text: "hiii", at: now - 30 * HOUR + MINUTE },
      { id: "m2", from: ME, text: "hey! saw your lighthouse build, it's so good", at: now - 29 * HOUR, delivery: "sent", deliveredTo: [j], readBy: [j] },
      { id: "m3", from: ME, text: "how many blocks tall is it?", at: now - 29 * HOUR + 40_000, delivery: "sent", deliveredTo: [j], readBy: [j] },
      { id: "m4", from: j, text: "like 90 lol. took all weekend", at: now - 28 * HOUR },
      { id: "m5", from: j, text: "Invited you to Cozy Isles", at: now - 15 * MINUTE, kind: { type: "server-invite", server: COZY_ISLES } },
      { id: "m6", from: j, text: "server's up, the mods download by themselves", at: now - 14 * MINUTE },
      { id: "m7", from: j, text: "bring wood", at: now - 13 * MINUTE },
      { id: "m8", from: ME, text: "on my way", at: now - 2 * MINUTE, delivery: "sent", deliveredTo: [j], replyTo: "m6" },
      { id: "m9", from: ME, text: "is the nether portal still by spawn?", at: now - MINUTE, delivery: "failed" },
    ],
    [`friend:${arlo.code}`]: [
      { id: "a1", from: arlo.code, text: "castle walls are done", at: now - 5 * HOUR },
      { id: "a2", from: ME, text: "screenshot pls", at: now - 4 * HOUR, delivery: "sent", deliveredTo: [arlo.code] },
    ],
  };
}

function freshNotifications(view: SocialView, now: number): WispNotification[] {
  const [juniper] = view.friends;
  const base: Pick<WispNotification, "body" | "read" | "actor" | "target" | "actions" | "group" | "count"> = { body: null, read: false, actor: null, target: null, actions: [], group: null, count: 1 };
  return [
    { ...base, id: "x1", category: "messages", title: "Juniper", body: "bring wood", at: now - 13 * MINUTE, actor: juniper.code, target: { to: "conversation", conversation: `friend:${juniper.code}` }, group: `chat:friend:${juniper.code}`, count: 2 },
    { ...base, id: "x2", category: "friend-requests", title: "Wren wants to be friends", body: "“from the discord!”", at: now - 25 * MINUTE, actor: key("Wren"), target: { to: "requests" }, actions: [{ kind: "accept-friend", code: key("Wren") }, { kind: "decline-friend", code: key("Wren") }] },
    { ...base, id: "x3", category: "invites", title: "Juniper invited you to Cozy Isles", body: "Wisp sets up the mods and joins for you.", at: now - 12 * MINUTE, actor: juniper.code, actions: [{ kind: "join-server", code: juniper.code, serverId: COZY_ISLES.id }] },
    { ...base, id: "x4", category: "servers", title: "Survival SMP stopped", body: "The server stopped unexpectedly. Its console shows the last thing it said.", at: now - 3 * HOUR, read: true, target: { to: "hosted-server", serverId: "survival" } },
    { ...base, id: "x5", category: "friend-activity", title: "Arlo is online", at: now - 5 * HOUR, read: true, actor: view.friends[1].code, target: { to: "friends" } },
  ];
}

let now = Date.now();
let state = freshView(now);
let chats = freshChats(state, now);
let notes = freshNotifications(state, now);

/** Starts over (tests call it before each). */
export function reset(at = Date.now()) {
  now = at;
  state = freshView(now);
  chats = freshChats(state, now);
  notes = freshNotifications(state, now);
}

const copy = <T>(value: T): T => structuredClone(value);

function summaries(): SocialView {
  const conversations = Object.entries(chats)
    .map(([conversation, messages]) => ({ conversation, unread: state.friends.find((f) => `friend:${f.code}` === conversation)?.unread ?? 0, last: messages[messages.length - 1] ?? null }))
    .filter((summary) => summary.last)
    .sort((a, b) => (b.last?.at ?? 0) - (a.last?.at ?? 0));
  return { ...state, conversations };
}

export const view = async () => copy(summaries());

export async function change(edit: (view: SocialView) => void) {
  edit(state);
  return view();
}

export async function edit(code: string, patch: Partial<Friend>) {
  state.friends = state.friends.map((f) => (f.code === code ? { ...f, ...patch, name: (("nickname" in patch ? patch.nickname : f.nickname) ?? f.profile.name) } : f));
  return view();
}

export async function lookUp(code: string): Promise<FriendLookup> {
  const typed = code.trim().toUpperCase();
  if (typed === "K7M2-9QXA-4F2P") return { key: ME, friendCode: typed, name: state.profile.name, face: null, already: "me" };
  if (typed.replace(/-/g, "").length !== 12) throw new Error("That isn't a friend code. They look like K7M2-9QXA-4F2P.");
  if (typed.startsWith("0000")) throw new Error(`Nobody has ${typed} yet. Check it with them: their Wisp files it when Friends is on.`);
  return { key: key("Fern"), friendCode: typed, name: "Fern", face: null, already: null };
}

/** Who goes by a Minecraft name: Tess is you, Juniper a friend, Steve two players, Fern someone new. */
export async function findByName(name: string): Promise<FriendLookup[]> {
  const wanted = name.trim().replace(/^@/, "");
  if (!/^[A-Za-z0-9_]{1,16}$/.test(wanted)) throw new Error("Minecraft names are letters, numbers and underscores, up to 16.");
  const hour = 3_600_000;
  const lower = wanted.toLowerCase();
  const found = (who: string, minecraft: string, seen: number, already: FriendLookup["already"] = null): FriendLookup => ({ key: key(who), friendCode: fakeCode(who), name: who, face: null, already, minecraft, seen });
  if (lower === "tess") return [{ key: ME, friendCode: "K7M2-9QXA-4F2P", name: state.profile.name, face: null, already: "me", minecraft: "Tess", seen: Date.now() }];
  if (lower === "juniper") return [found("Juniper", "Juniper", Date.now() - hour, "friend")];
  if (lower === "steve") return [found("Steve", "Steve", Date.now() - 2 * hour), found("Stevie", "steve", Date.now() - 20 * 24 * hour)];
  if (lower === "fern") return [found("Fern", "Fern", Date.now() - 5 * hour, state.outgoing.some((r) => r.code === key("Fern")) ? "asked" : null)];
  return [];
}

export async function add(code: string) {
  // The dialog sends the key it looked up; a code works too.
  const named = ["Fern", "Steve", "Stevie"].find((who) => key(who) === code) ?? null;
  const found = code.startsWith("npub1") ? { key: code, name: named } : await lookUp(code);
  state.outgoing = [...state.outgoing, { code: found.key, profile: { name: found.name ?? "", face: null }, note: null, at: Date.now() }];
  return view();
}

export async function accept(code: string) {
  const request = state.incoming.find((r) => r.code === code);
  state.incoming = state.incoming.filter((r) => r.code !== code);
  if (request) state.friends = [...state.friends, friend(request.profile.name, { code }, Date.now())];
  notes = notes.filter((n) => !n.actions.some((a) => "code" in a && a.code === code && a.kind !== "join-server"));
  return view();
}

export async function remove(code: string) {
  state.friends = state.friends.filter((f) => f.code !== code);
  state.outgoing = state.outgoing.filter((r) => r.code !== code);
  delete chats[`friend:${code}`];
  return view();
}

export async function block(code: string) {
  const name = state.friends.find((f) => f.code === code)?.profile.name ?? state.incoming.find((r) => r.code === code)?.profile.name ?? "Someone";
  state.blocked = [...state.blocked, { code, name, at: Date.now() }];
  state.incoming = state.incoming.filter((r) => r.code !== code);
  return remove(code);
}

export async function createParty(name: string) {
  const party = { id: "my-party", name: name || "Party", leader: ME, members: [ME], created: Date.now() };
  state.party = { ...party, leading: true, membersShown: [{ code: ME, name: state.profile.name, face: null, status: { state: "online" }, me: true, leader: true }] };
  return view();
}

export async function chat(conversation: string) {
  const code = conversation.replace(/^friend:/, "");
  state.friends = state.friends.map((f) => (f.code === code ? { ...f, unread: 0 } : f));
  return copy(chats[conversation] ?? []);
}

export async function send(conversation: string, text: string, replyTo: string | null) {
  const message: ChatMessage = { id: `s${Date.now()}`, from: ME, text: text.trim(), at: Date.now(), delivery: "sending", ...(replyTo ? { replyTo } : {}) };
  chats[conversation] = [...(chats[conversation] ?? []), message];
  // It reaches the relays a moment later.
  window.setTimeout(() => {
    message.delivery = "sent";
  }, 600);
  return copy(chats[conversation]);
}

export async function deleteMessage(conversation: string, id: string) {
  chats[conversation] = (chats[conversation] ?? []).filter((m) => m.id !== id);
  return copy(chats[conversation]);
}

const list = (): NotificationList => ({ items: copy(notes), unread: notes.filter((n) => !n.read).length });
export const notifications = async () => list();
export async function markRead(id: string) {
  notes = notes.map((n) => (n.id === id ? { ...n, read: true } : n));
  return list();
}
export async function markAllRead() {
  notes = notes.map((n) => ({ ...n, read: true }));
  return list();
}
export async function dismiss(id: string) {
  notes = notes.filter((n) => n.id !== id);
  return list();
}
export async function clear() {
  notes = [];
  return list();
}

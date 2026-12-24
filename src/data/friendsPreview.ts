// Made-up friends for the browser preview (`pnpm dev`, then add `?friends=on` to the address) and
// for tests: a whole friends list, conversations and notifications, kept in memory and changed by
// the same calls the desktop app answers. Nothing here leaves the page.
//
// `?friends=off` shows it before Friends is turned on. The servers' chat has its own switches:
// `&servers=none` (you're in none yet), `&servers=many` (a long list), `&chat=busy` (a server
// where a lot is said, with a full history).

import type { ChatMessage, Friend, FriendLookup, NotificationList, PartyMember, PartyView, ServerCard, ServerChatSummary, SocialView, WispNotification } from "./types";

export const ME = "npub1mewisppreview000000000000000000000000000000000000000000000";
const HOUR = 3_600_000;
const MINUTE = 60_000;

const asked = (name: string) => (typeof location === "undefined" ? null : new URLSearchParams(location.search).get(name));

export const previewKey = (name: string) => `npub1${name.toLowerCase().padEnd(10, "x")}${"q".repeat(48)}`.slice(0, 63);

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
    code: previewKey(name),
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

function group(id: string, name: string, picture: string | null, membersShown: PartyMember[], created: number): PartyView {
  const leader = membersShown.find((member) => member.leader)!;
  return { id, name, picture, open: true, leader: leader.code, members: membersShown.map((member) => member.code), created, membersShown, leading: leader.me, nextLeader: membersShown.find((member) => !member.leader)?.name ?? null, limit: 20, chat: { conversation: `party:${id}`, unread: 0, last: null } };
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
    enabled: asked("friends") !== "off",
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
    blocked: [{ code: previewKey("Spammy"), name: "Spammy", at: now - 9 * 24 * HOUR }],
    friends,
    incoming: [{ code: previewKey("Wren"), profile: { name: "Wren", face: null }, note: "from the discord!", at: now - 25 * MINUTE }],
    outgoing: [{ code: previewKey("Basil"), profile: { name: "Basil", face: null }, note: null, at: now - 26 * HOUR }],
    groups: [
      group("sunday", "Sunday builders", "tea", [{ name: "Tess", code: ME, face: null, status: { state: "online" }, me: true, leader: false }, ...friends.slice(0, 3).map((one, index) => ({ name: one.name, code: one.code, face: null, status: one.status, me: false, leader: index === 0 }))], now - 6 * 24 * HOUR),
    ],
    invites: [{ party: { id: "build-night", name: "Build night", leader: juniper.code, members: [juniper.code, previewKey("Arlo")], created: now - HOUR }, from: juniper.code, at: now - 40 * MINUTE }],
    serverInvites: [{ server: COZY_ISLES, from: juniper.code, at: now - 12 * MINUTE }],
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
    "party:sunday": [
      { id: "g1", from: arlo.code, text: "Mika joined", at: now - 27 * HOUR, kind: { type: "notice" } },
      { id: "g2", from: arlo.code, text: "same time next week?", at: now - 26 * HOUR },
      { id: "g3", from: j, text: "yes!! bringing the tea", at: now - 26 * HOUR + 2 * MINUTE },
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
    { ...base, id: "x2", category: "friend-requests", title: "Wren wants to be friends", body: "“from the discord!”", at: now - 25 * MINUTE, actor: previewKey("Wren"), target: { to: "requests" }, actions: [{ kind: "accept-friend", code: previewKey("Wren") }, { kind: "decline-friend", code: previewKey("Wren") }] },
    { ...base, id: "x3", category: "invites", title: "Juniper invited you to Cozy Isles", body: "Wisp sets up the mods and joins for you.", at: now - 12 * MINUTE, actor: juniper.code, actions: [{ kind: "join-server", code: juniper.code, serverId: COZY_ISLES.id }] },
    { ...base, id: "x4", category: "servers", title: "Survival SMP stopped", body: "The server stopped unexpectedly. Its console shows the last thing it said.", at: now - 3 * HOUR, read: true, target: { to: "hosted-server", serverId: "survival" } },
    { ...base, id: "x5", category: "friend-activity", title: "Arlo is online", at: now - 5 * HOUR, read: true, actor: view.friends[1].code, target: { to: "friends" } },
  ];
}

// ── Servers you're in ──

const JUNIPERS = `server:friend:${previewKey("Juniper")}:cozy-isles`;
/** The made-up servers' conversations, one for each way a server's chat can be. */
export const SERVERS = {
  /** Yours, up and lively. */
  mine: "server:own:preview-server",
  /** Yours, stopped. */
  stopped: "server:own:creative-plots",
  /** Juniper's: you can write in it. One of your messages didn't go. */
  junipers: JUNIPERS,
  /** Rowan's Wisp doesn't answer. */
  silent: `server:friend:${previewKey("Rowan")}:old-kingdom`,
  /** Arlo's: you aren't on the whitelist. */
  whitelisted: `server:friend:${previewKey("Arlo")}:castle-keep`,
  /** Sable is offline. */
  offline: `server:friend:${previewKey("Sable")}:deep-end`,
  /** Not hosted with Wisp: you're playing on it. */
  playing: "server:address:play.lanternfall.example",
  /** Not hosted with Wisp, and you aren't on it. */
  away: "server:address:mc.oldharbour.example:25570",
} as const;

type ServerBase = Omit<ServerChatSummary, "canSend" | "last">;

function freshServers(): ServerBase[] {
  if (asked("servers") === "none") return [];
  const base: ServerBase = { conversation: "", kind: "own", name: "", serverId: null, host: null, hostName: null, address: null, state: "running", players: [], online: null, maxPlayers: null, player: "Tess", why: null, notice: null, muted: false, unread: 0, playing: false, shared: null, silenced: [] };
  const own = (conversation: string, name: string, rest: Partial<ServerBase>): ServerBase => ({ ...base, conversation, name, serverId: conversation.slice("server:own:".length), maxPlayers: 10, online: rest.players?.length ?? 0, shared: true, ...rest });
  const friends = (conversation: string, name: string, hostName: string, rest: Partial<ServerBase>): ServerBase => ({ ...base, conversation, kind: "friend", name, host: previewKey(hostName), hostName, serverId: conversation.split(":").pop()!, ...rest });
  const other = (conversation: string, name: string, rest: Partial<ServerBase>): ServerBase => ({ ...base, conversation, kind: "address", name, address: conversation.slice("server:address:".length), ...rest });
  const notHosted = "it isn't hosted with Wisp.";
  const servers = [
    own(SERVERS.mine, "Survival SMP", { players: ["Alex", "Steve", "Juniper", "Notch_Fan_2009"], unread: 3, silenced: ["Griefer_Greg"] }),
    own(SERVERS.stopped, "Creative plots", { state: "stopped", why: "Creative plots is stopped. Start it to write in its chat." }),
    friends(SERVERS.junipers, "Cozy Isles", "Juniper", { online: 3, maxPlayers: 10 }),
    friends(SERVERS.whitelisted, "Castle Keep", "Arlo", { online: 1, maxPlayers: 20, player: null, why: "You're not on this server's whitelist. Ask the host to add you." }),
    friends(SERVERS.silent, "Old Kingdom", "Rowan", { online: 2, maxPlayers: 8, player: null, why: "Rowan's Wisp isn't answering, so nothing can be sent right now. It may need an update.", notice: "Rowan's Wisp isn't passing this chat on, so new messages only show up here while you play." }),
    friends(SERVERS.offline, "Deep End", "Sable", { state: "stopped", muted: true, why: "Sable is offline, and messages to Deep End go through their Wisp." }),
    other(SERVERS.playing, "Lanternfall", { playing: true, why: "Wisp can show this chat, but only the game can write in it: the server isn't hosted with Wisp." }),
    other(SERVERS.away, "mc.oldharbour.example:25570", { state: "unknown", player: null, why: `You aren't on this server. Wisp shows its chat while you play there, but can't write in it: ${notHosted}` }),
  ];
  if (asked("servers") !== "many") return servers;
  const more = ["Skylands", "Hollow Pines", "Block Party", "Redstone Lab", "The Quarry", "Frostgate"];
  return [...servers, ...more.map((name) => other(`server:address:${name.toLowerCase().replace(/ /g, "")}.example`, name, { state: "unknown", player: null, why: `You aren't on this server. Wisp shows its chat while you play there, but can't write in it: ${notHosted}` }))];
}

function freshServerChats(now: number): Record<string, ChatMessage[]> {
  const say = (id: string, who: string, text: string, ago: number, rest: Partial<ChatMessage> = {}): ChatMessage => ({ id, from: who === "me" ? "me" : `mc:${who}`, text, at: now - ago, ...rest });
  const busy = asked("chat") === "busy" ? Array.from({ length: 480 }, (_, index) => say(`busy${index}`, BUSY_PLAYERS[index % BUSY_PLAYERS.length], CHATTER[index % CHATTER.length], (500 - index) * 5000 + 20 * MINUTE)) : [];
  return {
    [SERVERS.mine]: [
      ...busy,
      say("v1", "Steve", "gm everyone", 26 * HOUR),
      say("v2", "Alex", "morning! the wheat's ready if anyone's hungry", 26 * HOUR - 2 * MINUTE),
      say("v3", "Alex", "anyone up for the nether later?", 18 * MINUTE),
      say("v4", "Steve", "me, let me grab my gold boots", 17 * MINUTE),
      say("v5", "Steve", "last time I went without them it did not go well", 17 * MINUTE - 9000),
      say("v6", "me", "I'm at work but I'll be on around 6", 14 * MINUTE, { viaWisp: true }),
      say("v7", "Alex", "waves", 13 * MINUTE, { action: true }),
      say("v8", "Juniper", "following along from Wisp, my game's still downloading the mods", 11 * MINUTE, { viaWisp: true }),
      say("v9", "Notch_Fan_2009", "who keeps moving my chests >:(", 6 * MINUTE),
      say("v10", "Steve", "wasn't me", 5 * MINUTE),
      say("v11", "Alex", "found a stronghold!! x 1204 z -388, I marked it on the map by the front door so nobody has to dig around for it", 2 * MINUTE),
    ],
    [SERVERS.stopped]: [say("c1", "Alex", "plot 14 is finally done", 4 * 24 * HOUR), say("c2", "me", "that roof!", 4 * 24 * HOUR - MINUTE), say("c3", "Alex", "copper takes forever to turn green", 4 * 24 * HOUR - 2 * MINUTE)],
    [SERVERS.junipers]: [
      say("j1", "Juniper", "docks are half built", 48 * MINUTE),
      say("j2", "Mika", "I have a double chest of spruce if you need it", 45 * MINUTE),
      say("j3", "me", "keep the spruce, I'm bringing oak", 44 * MINUTE, { viaWisp: true }),
      say("j4", "Juniper", "ok it's raining and there are like nine drowned under the pier", 9 * MINUTE),
      say("j5", "me", "hides behind Mika", 8 * MINUTE, { viaWisp: true, action: true }),
      say("j6", "me", "is the lighthouse lit yet?", 3 * MINUTE, { viaWisp: true, delivery: "failed", problem: "Juniper's Wisp didn't answer, so it may not have been said." }),
    ],
    [SERVERS.whitelisted]: [],
    [SERVERS.silent]: [say("o1", "Rowan", "the gate's open till ten", 27 * HOUR), say("o2", "me", "coming over with the horses", 27 * HOUR - MINUTE)],
    [SERVERS.offline]: [say("d1", "Sable", "ocean monument tomorrow?", 3 * 24 * HOUR)],
    [SERVERS.playing]: [
      say("l1", "xX_Miner_Xx", "selling 2 stacks of iron, /visit miner", 12 * MINUTE),
      say("l2", "Ivy", "how do I claim land here?", 9 * MINUTE),
      say("l3", "OakleyDokely", "golden shovel, click two corners", 9 * MINUTE - 8000),
      say("l4", "me", "it's in /help claims too", 8 * MINUTE),
      say("l5", "Ivy", "ty!!", 8 * MINUTE - 5000),
    ],
    [SERVERS.away]: [say("h1", "Captain_Bea", "ship leaves at eight, don't be late", 9 * 24 * HOUR)],
  };
}

const BUSY_PLAYERS = ["Alex", "Steve", "Juniper", "Notch_Fan_2009", "Ivy", "OakleyDokely", "Captain_Bea"];
const CHATTER = ["omw", "who has string", "creeper at the farm, careful", "lol", "trading 12 emeralds for a mending book", "I'm lost again", "follow the torches on the left, they always point home", "ok ok", "nice", "back in a bit"];

let now = Date.now();
let state = freshView(now);
let servers = freshServers();
let chats: Record<string, ChatMessage[]> = { ...freshChats(state, now), ...freshServerChats(now) };
let notes = freshNotifications(state, now);

/** Starts over (tests call it before each). */
export function reset(at = Date.now()) {
  now = at;
  state = freshView(now);
  servers = freshServers();
  chats = { ...freshChats(state, now), ...freshServerChats(now) };
  notes = freshNotifications(state, now);
}

const copy = <T>(value: T): T => structuredClone(value);

function summaries(): SocialView {
  const conversations = Object.entries(chats)
    .filter(([conversation]) => !conversation.startsWith("server:"))
    .map(([conversation, messages]) => ({ conversation, unread: state.friends.find((f) => `friend:${f.code}` === conversation)?.unread ?? 0, last: messages[messages.length - 1] ?? null }))
    .filter((summary) => summary.last)
    .sort((a, b) => (b.last?.at ?? 0) - (a.last?.at ?? 0));
  const groups = state.groups.map((group) => ({ ...group, chat: conversations.find((one) => one.conversation === `party:${group.id}`) ?? group.chat })).sort((a, b) => Math.max(b.created, b.chat.last?.at ?? 0) - Math.max(a.created, a.chat.last?.at ?? 0));
  return { ...state, groups, conversations };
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
  return { key: previewKey("Fern"), friendCode: typed, name: "Fern", face: null, already: null };
}

/** Who goes by a Minecraft name: Tess is you, Juniper a friend, Steve two players, Fern someone new. */
export async function findByName(name: string): Promise<FriendLookup[]> {
  const wanted = name.trim().replace(/^@/, "");
  if (!/^[A-Za-z0-9_]{1,20}$/.test(wanted)) throw new Error("Minecraft names are letters, numbers, spaces and underscores, up to 20.");
  const hour = 3_600_000;
  const lower = wanted.toLowerCase();
  const found = (who: string, minecraft: string, seen: number, already: FriendLookup["already"] = null): FriendLookup => ({ key: previewKey(who), friendCode: fakeCode(who), name: who, face: null, already, minecraft, seen });
  if (lower === "tess") return [{ key: ME, friendCode: "K7M2-9QXA-4F2P", name: state.profile.name, face: null, already: "me", minecraft: "Tess", seen: Date.now() }];
  if (lower === "juniper") return [found("Juniper", "Juniper", Date.now() - hour, "friend")];
  if (lower === "steve") return [found("Steve", "Steve", Date.now() - 2 * hour), found("Stevie", "steve", Date.now() - 20 * 24 * hour)];
  if (lower === "fern") return [found("Fern", "Fern", Date.now() - 5 * hour, state.outgoing.some((r) => r.code === previewKey("Fern")) ? "asked" : null)];
  return [];
}

export async function add(code: string) {
  // The dialog sends the key it looked up; a code works too.
  const named = ["Fern", "Steve", "Stevie"].find((who) => previewKey(who) === code) ?? null;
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
  state.groups = [...state.groups, group(`mine-${Date.now()}`, name || "Group", null, [{ code: ME, name: state.profile.name, face: null, status: { state: "online" }, me: true, leader: true }], Date.now())];
  return view();
}

export async function joinGroup(partyId: string) {
  const invite = state.invites.find((one) => one.party.id === partyId);
  if (!invite) throw new Error("That invite is gone.");
  state.invites = state.invites.filter((one) => one !== invite);
  const people = invite.party.members.flatMap((code) => state.friends.filter((friend) => friend.code === code));
  state.groups = [...state.groups, group(partyId, invite.party.name, invite.party.picture ?? null, [...people.map((one) => ({ code: one.code, name: one.name, face: null, status: one.status, me: false, leader: one.code === invite.party.leader })), { code: ME, name: state.profile.name, face: null, status: { state: "online" as const }, me: true, leader: false }], invite.party.created)];
  return view();
}

// What the desktop app's "chat" and "server-chats" events do.
const chatListeners = new Set<(conversation: string) => void>();
const serverListeners = new Set<() => void>();
function said(conversation: string) {
  for (const listener of [...chatListeners]) listener(conversation);
  if (conversation.startsWith("server:")) for (const listener of [...serverListeners]) listener();
}
export function onChat(handler: (conversation: string) => void): () => void {
  chatListeners.add(handler);
  return () => chatListeners.delete(handler);
}
export function onServerChats(handler: () => void): () => void {
  serverListeners.add(handler);
  liven();
  return () => serverListeners.delete(handler);
}

const isServer = (conversation: string) => conversation.startsWith("server:");
let opened: string | null = null;
/** What the page has on screen (its messages count as read as they come). */
export function open(conversation: string | null) {
  opened = conversation;
}

export async function chat(conversation: string) {
  const code = conversation.replace(/^friend:/, "");
  state.friends = state.friends.map((f) => (f.code === code ? { ...f, unread: 0 } : f));
  servers = servers.map((server) => (server.conversation === conversation ? { ...server, unread: 0 } : server));
  return copy(chats[conversation] ?? []);
}

let sent = 0;
const newId = (prefix: string) => `${prefix}${Date.now()}-${sent++}`;

/** Someone says something on a server. */
export function hear(conversation: string, player: string, text: string, rest: Partial<ChatMessage> = {}) {
  // Rust keeps the last 500 of each.
  chats[conversation] = [...(chats[conversation] ?? []), { id: newId("h"), from: player === "me" ? "me" : `mc:${player}`, text, at: Date.now(), ...rest }].slice(-500);
  servers = servers.map((server) => (server.conversation === conversation && opened !== conversation && player !== "me" ? { ...server, unread: server.unread + 1 } : server));
  said(conversation);
}

/** A friend's Wisp puts it in their server's chat, and passes it back under an id of its own (or says why not). */
function passOn(conversation: string, id: string) {
  window.setTimeout(() => {
    chats[conversation] = (chats[conversation] ?? []).map((message): ChatMessage => {
      if (message.id !== id) return message;
      if (/diamond/i.test(message.text)) return { ...message, delivery: "failed", problem: "You're muted on this server for now." };
      const { delivery: _delivery, problem: _problem, ...said } = message;
      const action = message.text.startsWith("/me ");
      return { ...said, id: newId("host"), text: action ? message.text.slice("/me ".length) : message.text, ...(action ? { action } : {}) };
    });
    said(conversation);
  }, 900);
}

export async function send(conversation: string, text: string, replyTo: string | null) {
  if (isServer(conversation)) {
    const server = servers.find((candidate) => candidate.conversation === conversation);
    if (server?.why) throw new Error(server.why);
    const action = server?.kind === "own" && text.startsWith("/me ");
    if (server?.kind === "own") hear(conversation, "me", action ? text.slice("/me ".length) : text.trim(), { viaWisp: true, ...(action ? { action } : {}) });
    else {
      const id = newId("s");
      hear(conversation, "me", text.trim(), { id, viaWisp: true, delivery: "sending" });
      passOn(conversation, id);
    }
    return copy(chats[conversation]);
  }
  const message: ChatMessage = { id: newId("s"), from: ME, text: text.trim(), at: Date.now(), delivery: "sending", ...(replyTo ? { replyTo } : {}) };
  chats[conversation] = [...(chats[conversation] ?? []), message];
  // It reaches the relays a moment later.
  window.setTimeout(() => {
    message.delivery = "sent";
    said(conversation);
  }, 600);
  return copy(chats[conversation]);
}

export async function retry(conversation: string, id: string) {
  chats[conversation] = (chats[conversation] ?? []).map((message) => (message.id === id ? { ...message, delivery: "sending" as const, problem: undefined } : message));
  if (isServer(conversation)) passOn(conversation, id);
  else
    window.setTimeout(() => {
      chats[conversation] = (chats[conversation] ?? []).map((message) => (message.id === id ? { ...message, delivery: "sent" as const } : message));
      said(conversation);
    }, 600);
  return copy(chats[conversation]);
}

export async function deleteMessage(conversation: string, id: string) {
  chats[conversation] = (chats[conversation] ?? []).filter((m) => m.id !== id);
  return copy(chats[conversation]);
}

// ── Servers' chat ──

export const serverChats = async (): Promise<ServerChatSummary[]> =>
  copy(
    servers.map((server) => {
      // With Friends off there's no hearing from a friend's Wisp.
      const cut: Partial<ServerBase> = server.kind === "friend" && !state.enabled ? { state: "stopped", online: null, maxPlayers: null, notice: null, why: "Turn on Friends to follow this chat." } : {};
      const shown = { ...server, ...cut };
      return { ...shown, canSend: shown.why === null, last: chats[server.conversation]?.at(-1) ?? null };
    }),
  );

/** Changes one of the made-up servers. */
export async function editServer(conversation: string, patch: Partial<ServerBase>) {
  servers = servers.map((server) => (server.conversation === conversation ? { ...server, ...patch } : server));
  return serverChats();
}
export const muteServerChat = (conversation: string, muted: boolean) => editServer(conversation, { muted });
export async function forgetServerChat(conversation: string) {
  servers = servers.filter((server) => server.conversation !== conversation);
  delete chats[conversation];
  return serverChats();
}
export const shareServerChat = (serverId: string, shared: boolean) => editServer(`server:own:${serverId}`, { shared });
export async function silenceOnServer(serverId: string, name: string, silenced: boolean) {
  const conversation = `server:own:${serverId}`;
  const others = (servers.find((server) => server.conversation === conversation)?.silenced ?? []).filter((player) => player.toLowerCase() !== name.toLowerCase());
  return editServer(conversation, { silenced: silenced ? [...others, name] : others });
}

let lively = false;
/** People keep talking on your server while the page is open in a browser (never in tests: they have no `?friends`). */
function liven() {
  if (lively || asked("friends") === null || asked("chat") === "quiet") return;
  lively = true;
  const busy = asked("chat") === "busy";
  let turn = 0;
  window.setInterval(
    () => {
      turn += 1;
      const player = BUSY_PLAYERS[(turn * 3) % (busy ? BUSY_PLAYERS.length : 4)];
      if (servers.some((server) => server.conversation === SERVERS.mine)) hear(SERVERS.mine, player, busy ? `${CHATTER[turn % CHATTER.length]} (${turn})` : CHATTER[turn % CHATTER.length]);
    },
    busy ? 60 : 9000,
  );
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

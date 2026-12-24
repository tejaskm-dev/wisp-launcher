import { describe, expect, it } from "vitest";
import type { ChatMessage, Friend, ServerChatSummary, WispNotification } from "../data/types";
import {
  cameBack,
  dayLabel,
  filterFriends,
  firstServers,
  formatFriendCode,
  keepSame,
  lastLine,
  layoutChat,
  listServers,
  notificationTitle,
  presenceOf,
  quoteOf,
  readMinecraftName,
  readTypedCode,
  sectionFriends,
  sectionNotifications,
  serverHeadline,
  serverLine,
  serverRowLine,
  shortKey,
  sortFriends,
  ticksOf,
  typingLine,
} from "./friends";

const NOW = new Date(2026, 11, 13, 15, 0).getTime();
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

function friend(name: string, rest: Partial<Friend> = {}): Friend {
  return {
    code: `npub1${name.toLowerCase()}`,
    profile: { name, face: null },
    since: NOW - 30 * 24 * HOUR,
    lastSeen: NOW - 5 * MINUTE,
    name,
    status: { state: "online" },
    availability: "online",
    note: null,
    hosting: [],
    unread: 0,
    ...rest,
  };
}

const server = { id: "isles", name: "Cozy Isles", gameVersion: "26.3", loader: "fabric", loaderVersion: "0.17.2", online: true, players: 2, maxPlayers: 10, mods: 42 };

describe("friend codes", () => {
  it("tidies what's typed into groups of four, reading look-alikes as the letter meant", () => {
    expect(formatFriendCode("k7m29qxa4f2p")).toBe("K7M2-9QXA-4F2P");
    expect(formatFriendCode(" k7m2 9qxa ")).toBe("K7M2-9QXA");
    expect(formatFriendCode("OIL0")).toBe("0110");
    expect(formatFriendCode("K7M2-9QXA-4F2P-EXTRA")).toBe("K7M2-9QXA-4F2P");
  });

  it("reads a Minecraft name, with or without an @", () => {
    expect(readMinecraftName(" @Tess_01 ")).toBe("Tess_01");
    expect(readMinecraftName("a_name_much_too_long_")).toBeNull();
    expect(readMinecraftName("K7M2-9QXA")).toBeNull();
  });

  it("reads a gamertag however it's written", () => {
    for (const tag of ["Mr Fox#1234", " Mr  Fox1234", ".Mr_Fox1234"]) expect(readMinecraftName(tag)).toBe("Mr_Fox1234");
  });

  it("lets a server's code be typed a key at a time", () => {
    let shown = "";
    for (const key of "wisp-abcd-efgh-jkmn") shown = formatFriendCode(shown + key);
    expect(shown).toBe("WISP-ABCD-EFGH-JKMN");
    expect(readTypedCode(shown)).toBe("server-code");
    expect(formatFriendCode("WI3K")).toBe("W13K");
  });

  it("leaves full keys and server codes as they are", () => {
    const key = `npub1${"q".repeat(58)}`;
    expect(formatFriendCode(key)).toBe(key);
    expect(formatFriendCode("WISP-ABCD-EFGH-JKMN")).toBe("WISP-ABCD-EFGH-JKMN");
  });

  it("knows a whole code from part of one, a key, or a server's code", () => {
    expect(readTypedCode("K7M2-9QXA-4F2P")).toBe("short");
    expect(readTypedCode("K7M2-9Q")).toBe("partial");
    expect(readTypedCode(`npub1${"q".repeat(58)}`)).toBe("key");
    expect(readTypedCode("a".repeat(64))).toBe("key");
    expect(readTypedCode("WISP-ABCD-EFGH-JKMN")).toBe("server-code");
    expect(readTypedCode("")).toBe("nothing");
    expect(readTypedCode("!!!")).toBe("nothing");
  });

  it("shortens long keys for showing", () => {
    expect(shortKey("npub1abcdefghijklmnopqrstuvwxyz")).toBe("npub1abcd…wxyz");
    expect(shortKey("short")).toBe("short");
  });
});

describe("presence", () => {
  it("puts hosting first, then playing, then around", () => {
    expect(presenceOf(friend("A", { hosting: [server] }), NOW)).toMatchObject({ tone: "hosting", line: "Hosting Cozy Isles" });
    expect(presenceOf(friend("A", { hosting: [{ ...server, online: false, starting: true }] }), NOW).line).toBe("Starting Cozy Isles");
    expect(presenceOf(friend("A", { status: { state: "playing", label: "Cozy Isles", world: "Lighthouse", since: NOW } }), NOW)).toMatchObject({ tone: "playing", line: "Playing Cozy Isles · Lighthouse" });
    expect(presenceOf(friend("A", { status: { state: "playing", label: null, world: null, since: NOW } }), NOW).line).toBe("Playing Minecraft");
    expect(presenceOf(friend("A"), NOW)).toMatchObject({ tone: "online", line: "In Wisp" });
  });

  it("honours away and do not disturb", () => {
    expect(presenceOf(friend("A", { availability: "away" }), NOW)).toMatchObject({ tone: "away", line: "Away" });
    expect(presenceOf(friend("A", { availability: "busy" }), NOW)).toMatchObject({ tone: "busy", line: "Do not disturb" });
    expect(presenceOf(friend("A", { availability: "busy", status: { state: "playing", label: "X", world: null, since: NOW } }), NOW).tone).toBe("busy");
  });

  it("says when someone offline was last on", () => {
    expect(presenceOf(friend("A", { status: { state: "offline" }, lastSeen: NOW - 3 * HOUR }), NOW)).toMatchObject({ tone: "offline", line: "Last seen 3 h ago" });
    expect(presenceOf(friend("A", { status: { state: "offline" }, lastSeen: null }), NOW).line).toBe("Offline");
  });

  it("describes a server in a line", () => {
    expect(serverLine(server)).toBe("Fabric 26.3 · 42 mods");
    expect(serverLine({ ...server, software: "paper", mods: 0 })).toBe("Paper 26.3");
  });
});

describe("the friends list", () => {
  const list = [
    friend("Zed", { status: { state: "offline" }, lastSeen: NOW - 2 * HOUR }),
    friend("Mika", { availability: "away" }),
    friend("Arlo"),
    friend("Juniper", { hosting: [server] }),
    friend("Rowan", { status: { state: "playing", label: "Skyblock", world: null, since: NOW } }),
    friend("Sable", { favorite: true, status: { state: "offline" }, lastSeen: NOW - 9 * HOUR }),
    friend("Theo", { status: { state: "offline" }, lastSeen: NOW - 50 * HOUR, nickname: "Teddy", name: "Teddy" }),
  ];

  it("sorts favourites, then hosting, playing, online, away, and the rest by when they were on", () => {
    expect(sortFriends(list, NOW).map((f) => f.name)).toEqual(["Sable", "Juniper", "Rowan", "Arlo", "Mika", "Zed", "Teddy"]);
  });

  it("shows only who's on under Online, and finds by name, nickname or what they're doing", () => {
    expect(filterFriends(list, "online", "", NOW).map((f) => f.name)).toEqual(["Juniper", "Rowan", "Arlo", "Mika"]);
    expect(filterFriends(list, "all", "skyb", NOW).map((f) => f.name)).toEqual(["Rowan"]);
    expect(filterFriends(list, "all", "theo", NOW).map((f) => f.name)).toEqual(["Teddy"]);
    expect(filterFriends(list, "all", "cozy", NOW).map((f) => f.name)).toEqual(["Juniper"]);
  });

  it("groups who you can join first, then online and offline, leaving out empty groups", () => {
    const sections = sectionFriends(list, NOW);
    expect(sections.map((section) => [section.key, section.friends.map((f) => f.name)])).toEqual([
      ["favorites", ["Sable"]],
      ["hosting", ["Juniper"]],
      ["online", ["Rowan", "Arlo", "Mika"]],
      ["offline", ["Zed", "Teddy"]],
    ]);
    expect(sectionFriends([friend("Starting", { hosting: [{ ...server, online: false, starting: true }] })], NOW).map((section) => section.key)).toEqual(["online"]);
    expect(sectionFriends([friend("Solo")], NOW).map((section) => section.key)).toEqual(["online"]);
  });
});

describe("chat", () => {
  const me = "npub1me";
  const them = "npub1them";
  const at = (minutesAgo: number) => NOW - minutesAgo * MINUTE;
  const message = (id: string, from: string, minutesAgo: number, rest: Partial<ChatMessage> = {}): ChatMessage => ({ id, from, text: id, at: at(minutesAgo), ...rest });

  it("knows how far a message got", () => {
    expect(ticksOf(message("a", me, 1, { delivery: "sending" }))).toBe("sending");
    expect(ticksOf(message("a", me, 1, { delivery: "failed", readBy: [them] }))).toBe("failed");
    expect(ticksOf(message("a", me, 1, { delivery: "sent" }))).toBe("sent");
    expect(ticksOf(message("a", me, 1, { deliveredTo: [them] }))).toBe("delivered");
    expect(ticksOf(message("a", me, 1, { deliveredTo: [them], readBy: [them] }))).toBe("read");
  });

  it("names days the way people say them", () => {
    expect(dayLabel(NOW - HOUR, NOW)).toBe("Today");
    expect(dayLabel(NOW - 24 * HOUR, NOW)).toBe("Yesterday");
    expect(dayLabel(NOW - 3 * 24 * HOUR, NOW)).toBe(new Date(NOW - 3 * 24 * HOUR).toLocaleDateString(undefined, { weekday: "long" }));
    expect(dayLabel(new Date(2025, 2, 12).getTime(), NOW)).toContain("2025");
  });

  it("groups runs from one person a few minutes apart, with a line for each day", () => {
    const rows = layoutChat(
      [
        message("y1", them, 26 * 60),
        message("a", them, 10),
        message("b", them, 8),
        message("c", me, 7),
        message("d", me, 6),
        message("e", them, 0),
      ],
      me,
      NOW,
    );
    expect(rows.map((row) => (row.kind === "group" ? `${row.mine ? "me" : "them"}:${row.messages.map((m) => m.id).join("")}` : row.kind === "day" ? `day:${row.label}` : row.kind))).toEqual([
      "day:Yesterday",
      "them:y1",
      "day:Today",
      "them:ab",
      "me:cd",
      "them:e",
    ]);
  });

  it("starts a new group after a long pause, and sets invites and notices apart", () => {
    const rows = layoutChat(
      [
        message("a", them, 30),
        message("b", them, 20),
        message("invite", them, 19, { kind: { type: "server-invite", server } }),
        message("c", them, 18),
        message("notice", them, 17, { kind: { type: "notice" } }),
      ],
      me,
      NOW,
    );
    expect(rows.map((row) => row.kind)).toEqual(["day", "group", "group", "card", "group", "notice"]);
  });

  it("finds what a reply answers", () => {
    const messages = [message("a", them, 5), message("b", me, 4, { replyTo: "a" })];
    expect(quoteOf(messages, "a")?.id).toBe("a");
    expect(quoteOf(messages, "gone")).toBeNull();
    expect(quoteOf(messages, undefined)).toBeNull();
  });

  it("says who's typing", () => {
    expect(typingLine([])).toBeNull();
    expect(typingLine(["Juniper"])).toBe("Juniper is typing");
    expect(typingLine(["Juniper", "Arlo"])).toBe("Juniper and Arlo are typing");
    expect(typingLine(["A", "B", "C"])).toBe("Several people are typing");
  });
});

describe("notifications", () => {
  const item = (id: string, at: number, read: boolean, count = 1): WispNotification => ({ id, category: "messages", title: id, body: null, at, read, actor: null, target: null, actions: [], group: null, count });

  it("puts unread under New and the rest under Earlier, newest first", () => {
    const sections = sectionNotifications([item("old", 1, true), item("new", 3, false), item("newer", 4, false), item("older", 2, true)], false);
    expect(sections.map((section) => [section.key, section.items.map((i) => i.id)])).toEqual([
      ["new", ["newer", "new"]],
      ["earlier", ["older", "old"]],
    ]);
  });

  it("shows only unread when asked, and nothing when there's nothing", () => {
    expect(sectionNotifications([item("a", 1, true)], true)).toEqual([]);
    expect(sectionNotifications([], false)).toEqual([]);
  });

  it("counts what folded into one", () => {
    expect(notificationTitle(item("Juniper", 1, false, 3))).toBe("Juniper (3)");
    expect(notificationTitle(item("Juniper", 1, false))).toBe("Juniper");
  });
});

describe("servers' chat", () => {
  const server = (name: string, rest: Partial<ServerChatSummary> = {}): ServerChatSummary => ({ conversation: `server:address:${name}`, kind: "address", name, serverId: null, host: null, hostName: null, address: name, state: "unknown", players: [], online: null, maxPlayers: null, player: "Tess", canSend: false, why: null, notice: null, muted: false, unread: 0, playing: false, shared: null, silenced: [], last: null, ...rest });
  const said = (id: string, from: string, at: number, rest: Partial<ChatMessage> = {}): ChatMessage => ({ id, from, text: id, at, ...rest });
  const names = (servers: ServerChatSummary[]) => servers.map((one) => one.name);

  it("puts the one you're playing on first, then those that are up, then by who spoke last", () => {
    const all = [server("quiet", { last: said("a", "mc:Alex", 1) }), server("recent", { last: said("b", "mc:Alex", 9) }), server("up", { state: "running" }), server("here", { playing: true })];
    expect(names(listServers(all, "all", "", null))).toEqual(["here", "up", "recent", "quiet"]);
    expect(names(listServers(all, "online", "", null))).toEqual(["here", "up"]);
    // One that's open or unread stays in sight.
    expect(names(listServers(all, "online", "", "server:address:quiet"))).toEqual(["here", "up", "quiet"]);
    expect(names(listServers(all, "online", "REC", null))).toEqual(["recent"]);
  });

  it("shortens a long list, but never hides an unread or open one", () => {
    const all = Array.from({ length: 9 }, (_, index) => server(`s${index}`, { unread: index === 7 ? 2 : 0 }));
    expect(names(firstServers(all, "server:address:s8"))).toEqual(["s0", "s1", "s2", "s3", "s4", "s7", "s8"]);
    expect(firstServers(all.slice(0, 6), null).length).toBe(6);
  });

  it("says what was said while you were away, else who's there", () => {
    expect(serverRowLine(server("a", { unread: 1, last: said("over here", "mc:Alex", 1) }))).toBe("Alex: over here");
    expect(serverRowLine(server("a", { kind: "own", state: "running", players: ["Alex", "Steve", "Ivy", "Mika"] }))).toBe("Alex, Steve and 2 more");
    expect(serverRowLine(server("a", { kind: "own", state: "stopped" }))).toBe("Stopped");
    expect(serverHeadline(server("a", { kind: "friend", hostName: "Juniper", state: "stopped" }))).toBe("Juniper's server · Not running");
    expect(lastLine(said("waves", "me", 1, { action: true }), "Tess")).toBe("Tess waves");
  });

  it("gives /me a line of its own, and keeps Wisp's and the game's messages apart", () => {
    const rows = layoutChat([said("a", "mc:Alex", 1000), said("b", "mc:Alex", 2000), said("c", "mc:Alex", 3000, { viaWisp: true }), said("d", "mc:Alex", 4000, { action: true })], "me", 5000, null);
    expect(rows.filter((row) => row.kind !== "day").map((row) => (row.kind === "group" ? row.messages.map((message) => message.id) : row.kind))).toEqual([["a", "b"], ["c"], "action"]);
  });

  it("knows a message of ours that came back from the host under another id", () => {
    const before = [said("mine", "me", 1, { delivery: "sending", viaWisp: true })];
    const next = [said("host1", "me", 1, { viaWisp: true }), said("host2", "mc:Alex", 2)];
    expect(cameBack(before, next, "me")).toEqual(["host1"]);
    expect(cameBack(before, before, "me")).toEqual([]);
    const same = keepSame(next, [{ ...next[0] }, { ...next[1], text: "changed" }]);
    expect(same[0]).toBe(next[0]);
    expect(same[1]).not.toBe(next[1]);
  });
});

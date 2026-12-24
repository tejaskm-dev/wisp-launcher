import type { AlbumPictures, HomeSnapshot, JournalEntry, JournalEvent, Spot, Tally } from "../data/types";

/** A picture on a card: one the player took, or one Wisp drew. Both are paths in the data folder. */
export interface Picture {
  path: string;
  kind: "shot" | "drawn";
  /** A screenshot's file, to open it. */
  file?: string;
}

/** Where a day was played: one of the player's worlds, a server, or neither for certain. */
export type Place = { kind: "world"; instanceId: string; folder: string } | { kind: "server"; address: string; hosted: string | null } | { kind: "game"; instanceId: string };

/** A day somewhere: what one card in the album shows. */
export interface Card {
  /** Its newest session's entry. */
  key: string;
  place: Place;
  title: string;
  /** Sessions, the newest first. */
  entries: JournalEntry[];
  /** When the last one ended. */
  at: number;
  seconds: number;
  /** What was done, if the game's counts are on this computer. */
  tally: Tally | null;
  leftAt: Spot | null;
  notes: JournalEntry[];
  pictures: Picture[];
  /** Its world's home that day. */
  home: string | null;
  /** The world was made that day. */
  begun: boolean;
  /** A small picture of the world or server itself. */
  icon: { path?: string; url?: string } | null;
  /** A server on this computer whose picture could be drawn, if its host said yes to that. */
  ask: string | null;
}

type Session = Extract<JournalEvent, { kind: "session" }>;

/** The day a time belongs to. Playing past midnight is still that evening: a day turns at five. */
export function dayOf(at: number): number {
  const day = new Date(at - 5 * 3_600_000);
  return day.setHours(0, 0, 0, 0);
}

export const placeKey = (place: Place) => (place.kind === "world" ? `w/${place.instanceId}/${place.folder}` : place.kind === "server" ? `s/${place.hosted ?? place.address}` : `g/${place.instanceId}`);

function placeOf(entry: JournalEntry, event: Session): Place {
  const address = event.servers?.[0];
  if (event.hosted) return { kind: "server", address: address ?? "", hosted: event.hosted };
  if (event.worlds.length) return { kind: "world", instanceId: entry.instanceId ?? "", folder: entry.world ?? event.worlds[0] };
  if (address) return { kind: "server", address, hosted: null };
  return { kind: "game", instanceId: entry.instanceId ?? "" };
}

function together(one: Tally | null, other: Tally | null | undefined): Tally | null {
  if (!one || !other) return one ?? other ?? null;
  return {
    mined: one.mined + other.mined,
    mostMined: (one.mined >= other.mined ? one.mostMined : other.mostMined) ?? one.mostMined ?? other.mostMined,
    travelled: one.travelled + other.travelled,
    deaths: one.deaths + other.deaths,
    mobs: one.mobs + other.mobs,
    advancements: [...(other.advancements ?? []), ...(one.advancements ?? [])],
  };
}

/** Shorter than this with nothing to show for it isn't worth a card: a look at the menu, a crash. */
const BRIEF = 120;

/**
 * The album's cards, the newest first, from the journal's sessions and notes. `servers` are names
 * for addresses and hosted servers beyond the ones in the game's own lists.
 */
export function cardsOf(entries: JournalEntry[], drawn: Record<string, AlbumPictures>, home: Pick<HomeSnapshot, "worlds" | "servers" | "instances"> | null, servers: { id: string; name: string; address?: string | null; pictures?: boolean }[] = []): Card[] {
  const cards = new Map<string, Card>();
  const bySession = new Map<string, Card>();
  for (const entry of [...entries].sort((one, other) => other.at - one.at)) {
    const { event } = entry;
    if (event.kind !== "session") continue;
    const place = placeOf(entry, event);
    const day = `${dayOf(event.startedAt)} ${placeKey(place)}`;
    let card = cards.get(day);
    if (!card) {
      card = { key: entry.id, place, title: "", entries: [], at: event.endedAt, seconds: 0, tally: null, leftAt: event.leftAt ?? null, notes: [], pictures: [], home: null, begun: false, icon: null, ask: null };
      cards.set(day, card);
    }
    bySession.set(entry.id, card);
    card.entries.push(entry);
    card.seconds += Math.max(0, (event.endedAt - event.startedAt) / 1000);
    card.tally = together(card.tally, event.tally);
    card.leftAt ??= event.leftAt ?? null;
    card.begun ||= place.kind === "world" && event.newWorlds.includes(place.folder);
    // The player's own pictures first: they chose those.
    card.pictures.push(...event.screenshots.map((file): Picture => ({ kind: "shot", file, path: `instances/${entry.instanceId}/minecraft/screenshots/${file}` })));
    const own = drawn[entry.id];
    if (own?.spot && !card.pictures.some((picture) => picture.kind === "drawn")) card.pictures.push({ kind: "drawn", path: own.spot });
    card.home ??= own?.home ?? null;
  }
  for (const entry of entries) {
    if (entry.event.kind !== "note") continue;
    const card =
      (entry.event.session && bySession.get(entry.event.session)) ||
      [...cards.values()].find((one) => one.place.kind === "world" && one.place.instanceId === entry.instanceId && one.place.folder === entry.world && dayOf(one.at) === dayOf(entry.at));
    if (card) card.notes.push(entry);
  }
  const found = [...cards.values()].filter((card) => card.seconds >= BRIEF || card.pictures.length || card.notes.length || card.begun);
  for (const card of found) {
    card.pictures.sort((one, other) => Number(one.kind === "drawn") - Number(other.kind === "drawn"));
    card.notes.sort((one, other) => one.at - other.at);
    const { place } = card;
    if (place.kind === "world") {
      const world = home?.worlds.find((one) => one.instanceId === place.instanceId && one.folder === place.folder);
      card.title = world?.name ?? place.folder;
      card.icon = world?.icon ? { path: world.icon } : null;
    } else if (place.kind === "server") {
      const bare = (address: string) => address.toLowerCase().replace(/:25565$/, "");
      const listed = home?.servers.find((one) => bare(one.address) === bare(place.address));
      const hosted = servers.find((one) => one.id === place.hosted || (!!one.address && bare(one.address) === bare(place.address)));
      const here = /^(127\.0\.0\.1|localhost)(:|$)/.test(place.address);
      card.title = hosted?.name ?? listed?.name ?? (here || !place.address ? "A friend's server" : place.address);
      card.icon = listed?.icon ? { url: listed.icon } : null;
    } else {
      const event = card.entries[0].event as Session;
      card.title = home?.instances.find((one) => one.id === place.instanceId)?.name ?? event.label;
    }
  }
  found.sort((one, other) => other.at - one.at);
  // Only as a server is now can it be drawn, so that's its latest card.
  for (const server of servers) {
    const latest = found.find((card) => card.place.kind === "server" && card.place.hosted === server.id);
    if (latest && !server.pictures && !latest.pictures.some((picture) => picture.kind === "drawn")) latest.ask = server.id;
  }
  return found;
}

/** A world's pictures over time, the oldest first: its home from the same spot where there are enough of those, else whatever there is. */
export function growth(cards: Card[], place: Place): { path: string; at: number }[] {
  const own = cards.filter((card) => placeKey(card.place) === placeKey(place)).reverse();
  const home = own.flatMap((card) => (card.home ? [{ path: card.home, at: card.at }] : []));
  if (home.length > 1) return home;
  const any = own.flatMap((card) => (card.pictures[0] ? [{ path: card.pictures[0].path, at: card.at }] : []));
  return any.length > 1 ? any : [];
}

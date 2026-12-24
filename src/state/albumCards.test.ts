import { describe, expect, it } from "vitest";
import type { HomeSnapshot, JournalEntry, Tally } from "../data/types";
import { cardsOf, dayOf, growth } from "./albumCards";

const at = (day: number, hour: number, minute = 0) => new Date(2026, 11, day, hour, minute).getTime();
let count = 0;

function session(start: number, minutes: number, more: Partial<Extract<JournalEntry["event"], { kind: "session" }>> = {}): JournalEntry {
  const endedAt = start + minutes * 60_000;
  const worlds = more.worlds ?? ["Hills"];
  return { id: `s${++count}`, at: endedAt, instanceId: "fabric", world: worlds.length === 1 ? worlds[0] : null, event: { kind: "session", startedAt: start, endedAt, crashed: false, worlds, newWorlds: [], screenshots: [], servers: [], device: "Mac", label: "Fabric 26.3", ...more } };
}

const note = (when: number, text: string, more: Partial<JournalEntry> = {}, about: string | null = null): JournalEntry => ({ id: `n${++count}`, at: when, instanceId: "fabric", world: "Hills", event: { kind: "note", text, session: about }, ...more });
const tally = (mined: number, mostMined: string, more: Partial<Tally> = {}): Tally => ({ mined, mostMined, travelled: 100, deaths: 1, mobs: 2, ...more });
const home = { worlds: [{ instanceId: "fabric", folder: "Hills", name: "Cherry Hills", icon: "instances/fabric/icon.png" }], servers: [{ address: "play.example.net", name: "Example", icon: "data:x" }], instances: [{ id: "fabric", name: "My pack" }] } as unknown as HomeSnapshot;

describe("the album's cards", () => {
  it("makes one card of an evening in a world, past midnight too", () => {
    const early = session(at(20, 21), 60, { tally: tally(10, "minecraft:dirt", { advancements: ["Stone Age"] }), leftAt: { dimension: "minecraft:overworld", at: [1, 2, 3] } });
    const late = session(at(21, 0, 30), 30, { tally: tally(90, "minecraft:stone", { advancements: ["Diamonds!"] }), leftAt: { dimension: "minecraft:the_nether", at: [4, 5, 6] } });
    const next = session(at(21, 18), 20);
    const cards = cardsOf([early, late, next], {}, home);
    expect(cards.map((card) => [card.title, card.entries.length])).toEqual([["Cherry Hills", 1], ["Cherry Hills", 2]]);
    const [, evening] = cards;
    expect(evening.key).toBe(late.id);
    expect(evening.seconds).toBe(5400);
    expect(evening.tally).toMatchObject({ mined: 100, mostMined: "minecraft:stone", deaths: 2, advancements: ["Stone Age", "Diamonds!"] });
    // Where it was left is where the last one ended.
    expect(evening.leftAt?.at).toEqual([4, 5, 6]);
    expect(dayOf(at(21, 4))).toBe(dayOf(at(20, 12)));
  });

  it("leaves out a glance at the menu, but nothing with something to show", () => {
    const glance = session(at(20, 10), 1, { worlds: [] });
    const crash = session(at(20, 11), 1, { worlds: ["Hills"], crashed: true });
    const snapped = session(at(22, 11), 1, { worlds: ["Hills"], screenshots: ["a.png"] });
    expect(cardsOf([glance, crash, snapped], {}, home).map((card) => card.key)).toEqual([snapped.id]);
  });

  it("puts the player's own pictures before Wisp's, and notes with their day", () => {
    const one = session(at(20, 10), 30);
    const two = session(at(20, 12), 30, { screenshots: ["a.png"] });
    const about = note(at(25, 9), "Later thought", {}, one.id);
    const same = note(at(20, 13), "Roof next");
    const other = note(at(20, 13), "Elsewhere", { world: "Other" });
    const [card] = cardsOf([one, two, about, same, other], { [two.id]: { spot: "p/two.jpg", home: "h/two.jpg" }, [one.id]: { spot: "p/one.jpg", home: "h/one.jpg" } }, home);
    expect(card.pictures.map((picture) => picture.path)).toEqual(["instances/fabric/minecraft/screenshots/a.png", "p/two.jpg"]);
    expect(card.home).toBe("h/two.jpg");
    expect(card.notes.map((entry) => entry.id)).toEqual([same.id, about.id]);
  });

  it("asks about a server on this computer once, on its latest card, until its host says yes", () => {
    const before = session(at(20, 10), 30, { worlds: [], hosted: "after" });
    const latest = session(at(21, 10), 30, { worlds: [], hosted: "after" });
    const asked = (pictures: boolean, drawn = {}) => cardsOf([before, latest], drawn, home, [{ id: "after", name: "Afterworld", pictures }]).map((card) => card.ask);
    expect(asked(false)).toEqual(["after", null]);
    expect(asked(true)).toEqual([null, null]);
    expect(asked(false, { [latest.id]: { spot: "p.jpg" } })).toEqual([null, null]);
  });

  it("knows servers by name", () => {
    const listed = session(at(20, 10), 30, { worlds: [], servers: ["Play.Example.net:25565"] });
    const mine = session(at(21, 10), 30, { worlds: [], servers: ["127.0.0.1:25570"], hosted: "after" });
    const friend = session(at(22, 10), 30, { worlds: [], servers: ["127.0.0.1:50001"] });
    const names = cardsOf([listed, mine, friend], {}, home, [{ id: "after", name: "Afterworld" }]).map((card) => card.title);
    expect(names).toEqual(["A friend's server", "Afterworld", "Example"]);
  });

  it("watches a world grow from the same spot, or through what pictures there are", () => {
    const days = [10, 11, 12].map((day) => session(at(day, 10), 30, { screenshots: [`${day}.png`] }));
    const elsewhere = session(at(13, 10), 30, { worlds: ["Other"], screenshots: ["x.png"] });
    const shots = cardsOf([...days, elsewhere], {}, home);
    const place = shots[1].place;
    expect(growth(shots, place).map((one) => one.path.slice(-6))).toEqual(["10.png", "11.png", "12.png"]);
    const drawn = cardsOf([...days, elsewhere], { [days[0].id]: { home: "h0" }, [days[2].id]: { home: "h2" } }, home);
    expect(growth(drawn, place).map((one) => one.path)).toEqual(["h0", "h2"]);
    expect(growth(shots, shots[0].place)).toEqual([]);
  });
});

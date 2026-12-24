import { beforeEach, expect, test, vi } from "vitest";
import type { FoundLauncher, FoundSetup, LauncherImportOutcome, SetupWish } from "../data/types";

const setup = (id: string, patch: Partial<FoundSetup> = {}): FoundSetup => ({ id, name: id, gameVersion: "1.21.1", loader: "fabric", loaderVersion: "0.16.10", icon: null, lastPlayed: 1, worlds: [{ folder: "A", name: "A", lastPlayed: 1 }, { folder: "B", name: "B", lastPlayed: 1 }], mods: 2, packs: 0, screenshots: 0, servers: 0, settings: true, ...patch });
const launcher = (id: string, setups: FoundSetup[], sameAs: string | null = null): FoundLauncher => ({ id, kind: id, name: id, folder: id, icon: null, sameAs, setups });

let found: { launchers: FoundLauncher[]; already: Record<string, string> };
const asked: SetupWish[][] = [];
let answer: (wishes: SetupWish[]) => LauncherImportOutcome[];
vi.mock("../data/api", () => ({
  findLaunchers: () => Promise.resolve(found),
  measureLaunchers: () => Promise.resolve({ one: { worlds: { A: 10, B: 5 }, mods: 100, packs: 0, screenshots: 0 } }),
  importFromLaunchers: (wishes: SetupWish[]) => {
    asked.push(wishes);
    return Promise.resolve(answer(wishes));
  },
  onLauncherImport: () => () => {},
  pickLauncherFolder: () => Promise.resolve(launcher("folder", [setup("mine")])),
  stopLauncherImport: () => Promise.resolve(),
}));

const store = await import("./launcherImport");
const { renderHook } = await import("@testing-library/react");
const now = () => renderHook(() => store.useLauncherImport()).result.current;

beforeEach(() => {
  store.resetLauncherImport();
  asked.length = 0;
  found = { launchers: [launcher("prism", [setup("one"), setup("two")]), launcher("lunar", [], "prism")], already: { two: "two-in-wisp" } };
  answer = (wishes) => wishes.map((wish) => ({ setup: wish.setup, instance: { id: `${wish.setup}-new` } as LauncherImportOutcome["instance"], worlds: 1, problems: [] }));
});

test("everything is ticked but what's in Wisp already, and choices outlast another look", async () => {
  await store.look();
  expect([...now().picked]).toEqual(["one"]);
  expect(store.setupsOf(now().launchers!, now().launchers![1]).map((one) => one.id)).toEqual(["one", "two"]);
  store.pick(["one"], false);
  found = { ...found, launchers: [launcher("prism", [setup("one"), setup("two"), setup("new")])] };
  await store.look();
  expect([...now().picked]).toEqual(["new"]);
});

test("asks for exactly what was chosen, and knows it's here afterwards", async () => {
  await store.look();
  expect(store.totalSize(now())).toBe(115);
  store.leaveOut("one", "B", true);
  store.setPart("mods", false);
  store.rename("one", "  Mine ");
  expect(store.totalSize(now())).toBe(10);
  await store.bringOver();
  expect(asked).toEqual([[{ setup: "one", name: "Mine", worlds: ["A"], mods: false, packs: true, screenshots: true, settings: true, servers: true }]]);
  expect(now().already).toEqual({ two: "two-in-wisp", one: "one-new" });
  expect(now().picked.size).toBe(0);
  expect(now().outcomes).toHaveLength(1);
});

test("without worlds, none are asked for, and one that failed stays ticked", async () => {
  await store.look();
  store.setPart("worlds", false);
  answer = (wishes) => wishes.map((wish) => ({ setup: wish.setup, instance: null, worlds: 0, problems: ["No."] }));
  await store.bringOver();
  expect(asked[0][0].worlds).toEqual([]);
  expect([...now().picked]).toEqual(["one"]);
});

test("a picked folder joins the others, ticked, and nothing ticked brings nothing", async () => {
  await store.look();
  await store.addFolder();
  expect([...now().picked]).toEqual(["one", "mine"]);
  store.pick(["one", "mine"], false);
  expect(await store.bringOver()).toBeNull();
  expect(asked).toHaveLength(0);
});

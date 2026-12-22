import { describe, expect, it } from "vitest";
import type { SyncActivity, SyncItemState, SyncPhase, SyncStatus } from "../../data/types";
import { instance, NOW, OFF, overview, world } from "../../test/sync";
import { describeActivity, describeCheck, describeChip, describePlan, describeSync, groupItems } from "./describe";

const plan = { label: "iCloud Drive", kind: "icloud" as const, worlds: 6, instances: 4, sendBytes: 1.2e9, cloudWorlds: 0, cloudInstances: 0, bringBytes: 0, freeHere: null, problem: null };
const on = (patch: Partial<Extract<SyncStatus, { state: "on" }>> = {}): SyncStatus => ({ state: "on", label: "iCloud Drive", kind: "icloud", phase: "idle", lastSynced: NOW, message: null, conflicts: 0, ...patch });
const sending: SyncActivity = { key: "w-survival-cherry-hills", name: "Cherry Hills", direction: "up", step: "sending", done: 5e7, total: 1e8 };

describe("what turning sync on would do", () => {
  it("says what goes up", () => {
    expect(describePlan(plan, [])).toBe("Sends 6 worlds and 4 instances, up to 1.2 GB.");
  });

  it("says what comes here first when another computer is there already", () => {
    expect(describePlan({ ...plan, worlds: 1, instances: 0, sendBytes: 9.6e7, cloudWorlds: 5, cloudInstances: 2, bringBytes: 8e8 }, ["Desktop PC"])).toBe("Brings 5 worlds and 2 instances, 800 MB, from Desktop PC. Sends 1 world, up to 96 MB.");
  });

  it("doesn't promise anything when there's nothing yet", () => {
    expect(describePlan({ ...plan, worlds: 0, instances: 0, sendBytes: 0 }, [])).toMatch(/^Nothing to send yet/);
  });
});

describe("whether everything is safe", () => {
  const title = (patch: Parameters<typeof overview>[0], activity: SyncActivity | null = null) => describeSync(overview(patch), activity).title;
  const only = (state: SyncItemState) => ({ items: [instance(), world("Cherry Hills", state)] });

  it.each<[string, SyncPhase, string]>([
    ["at rest", "idle", "Everything is safe in iCloud Drive"],
    ["looking", "working", "Looking for changes"],
    ["waiting", "waiting", "iCloud Drive is still bringing files"],
    ["unreachable", "unreachable", "Can't reach iCloud Drive"],
    ["failed", "failed", "Sync didn't finish"],
    ["too old", "needs-update", "This Wisp is too old for the folder"],
  ])("%s", (_, phase, said) => {
    expect(title({ phase })).toBe(said);
  });

  it("says the trouble the launcher found, in its words", () => {
    const view = describeSync(overview({ phase: "failed", trouble: { kind: "folder-full", title: "iCloud Drive is full", advice: "Make some room.", action: "open-folder" } }), null);
    expect(view).toEqual({ tone: "trouble", title: "iCloud Drive is full", line: "Make some room." });
  });

  it("puts what needs you before what's moving", () => {
    const conflict: SyncItemState = { kind: "conflict", hereAt: NOW, choices: [{ commit: "c", device: "Desktop PC", at: NOW }] };
    expect(title(only(conflict), sending)).toBe("Choose which Cherry Hills to keep");
    expect(title(only({ kind: "failed", message: "It's locked." }), sending)).toBe("Cherry Hills didn't sync");
    expect(title(only({ kind: "needs-update" }))).toBe("Update Wisp to sync Cherry Hills");
  });

  it("names the computer to open when files are stuck", () => {
    expect(title(only({ kind: "waiting", files: 3 }))).toBe("iCloud Drive is still bringing 3 files");
    const stuck = describeSync(overview(only({ kind: "waiting", files: 3, since: NOW - 4e6, stuck: true })), null);
    expect(stuck.title).toBe("Waiting for Desktop PC");
    expect(stuck.line).toMatch(/Open Wisp there/);
  });

  it("never says everything is safe while something hasn't gone up", () => {
    const view = describeSync(overview(only({ kind: "pending", why: "It's being played" })), null);
    expect(view.title).toBe("Everything but Cherry Hills is safe in iCloud Drive");
    expect(view.line).toBe("It's being played. It goes up by itself as soon as it can.");
  });

  it("follows what's moving, and knows a first sync", () => {
    expect(title({}, sending)).toBe("Sending your changes to iCloud Drive");
    expect(title({}, { ...sending, step: "placing" })).toBe("Putting the newest copies in place");
    expect(title({ lastSynced: null, items: [] })).toBe("Setting up with iCloud Drive");
  });
});

describe("what's moving", () => {
  it("has a step, an item and amounts", () => {
    expect(describeActivity(sending)).toEqual({ title: "Sending Cherry Hills", amount: "50 MB of 100 MB", fraction: 0.5 });
    expect(describeActivity({ ...sending, step: "checking", total: 0 })).toEqual({ title: "Checking Cherry Hills", amount: "", fraction: null });
  });

  it("falls back on the direction from a launcher that doesn't say the step", () => {
    expect(describeActivity({ key: "w", name: "Frostpeak", direction: "down", done: 1, total: 2 }).title).toBe("Bringing Frostpeak");
  });
});

describe("the top bar's word", () => {
  const chip = (status: SyncStatus, live: Partial<Parameters<typeof describeChip>[1]> = {}) => describeChip(status, { overview: null, busy: false, starting: false, ...live });

  it("invites while sync is off", () => {
    expect(chip({ state: "off" }, { overview: OFF })).toEqual({ icon: "cloud", label: "Set up sync" });
    expect(chip({ state: "off" }, { starting: true }).label).toBe("Setting up…");
  });

  it("says synced only when it is", () => {
    expect(chip(on(), { overview: overview() }).label).toBe("Synced");
    expect(chip(on(), { overview: overview(), busy: true }).label).toBe("Syncing…");
    expect(chip(on(), { overview: overview({ items: [world("A", { kind: "pending" })] }) }).label).toBe("1 to send");
    expect(chip(on(), { overview: overview({ items: [world("A", { kind: "failed", message: "" })] }) }).label).toBe("1 didn't sync");
    expect(chip(on({ conflicts: 2 })).label).toBe("2 worlds to choose");
    expect(chip(on({ phase: "unreachable" })).label).toBe("Can't reach iCloud Drive");
    expect(chip(on({ phase: "needs-update" })).label).toBe("Update to sync");
  });
});

describe("the list", () => {
  it("puts worlds under their instance, and what's only in the cloud last", () => {
    const away: SyncItemState = { kind: "cloud-only", device: "Desktop PC", at: NOW, bytes: 5, needsInstance: false };
    const groups = groupItems([
      instance("Skies", away, { instanceId: null }),
      world("Skyblock", { ...away, needsInstance: true }, { instanceId: null, instanceName: "Skies" }),
      world("Dunes", away),
      world("Cherry Hills"),
      instance("Survival"),
      instance("Testing", { kind: "synced", device: "This Mac", at: NOW - 9e8 }),
    ]);
    expect(groups.map((group) => [group.name, group.here, group.worlds.map((item) => item.name)])).toEqual([
      ["Survival", true, ["Cherry Hills", "Dunes"]],
      ["Testing", true, []],
      ["Skies", false, ["Skyblock"]],
    ]);
  });

  it("still shows worlds when instances don't sync", () => {
    expect(groupItems([world("Cherry Hills"), world("Frostpeak")]).map((group) => [group.name, group.instance, group.worlds.length])).toEqual([["Survival", null, 2]]);
    // An overview from before worlds named their instance.
    expect(groupItems([world("Cherry Hills", undefined, { instanceName: undefined })])[0].name).toBe("Other worlds");
  });
});

describe("checking everything", () => {
  it("says what it found in plain words", () => {
    expect(describeCheck({ files: 1204, bytes: 2e9, damaged: 0, missing: 0, repaired: 0 })).toEqual({ good: true, text: expect.stringMatching(/in good order\.$/) });
    expect(describeCheck({ files: 10, bytes: 1e6, damaged: 1, missing: 1, repaired: 2 }).good).toBe(true);
    const left = describeCheck({ files: 10, bytes: 1e6, damaged: 3, missing: 4, repaired: 2 });
    expect(left.good).toBe(false);
    expect(left.text).toMatch(/3 were damaged and 4 were missing\. Wisp wrote 2 again from this computer\. 5 aren't on this computer/);
  });
});

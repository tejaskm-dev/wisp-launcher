import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as api from "../data/api";
import type { CloudFolder, SyncActivity, SyncPlan, SyncVersion } from "../data/types";
import { app, instance, NOW, OFF, overview, world } from "../test/sync";
import { SyncPage } from "./SyncPage";

vi.mock("../data/api", async (original) => ({
  ...(await original<typeof api>()),
  getSync: vi.fn(),
  onSyncChange: vi.fn(),
  onSyncActivity: vi.fn(),
  getSyncFolders: vi.fn(),
  getSyncSignIns: vi.fn(),
  pickSyncFolder: vi.fn(),
  planSync: vi.fn(),
  startSync: vi.fn(),
  syncNow: vi.fn(),
  checkSync: vi.fn(),
  getSyncHistory: vi.fn(),
  restoreSyncVersion: vi.fn(),
  resolveSync: vi.fn(),
  bringSyncItem: vi.fn(),
}));

const sync = vi.mocked(api);
const plan: SyncPlan = { label: "iCloud Drive", kind: "icloud", worlds: 6, instances: 4, sendBytes: 1.2e9, cloudWorlds: 0, cloudInstances: 0, bringBytes: 0, freeHere: null, problem: null };
const icloud: CloudFolder = { kind: "icloud", label: "iCloud Drive", path: "/icloud", existing: null };
const google: CloudFolder = { kind: "google-drive", label: "Google Drive", path: "/google", existing: null };
let activity: (value: SyncActivity | null) => void = () => {};

beforeEach(() => {
  vi.clearAllMocks();
  sync.getSync.mockResolvedValue(overview());
  sync.onSyncChange.mockReturnValue(() => {});
  sync.onSyncActivity.mockImplementation((handler) => {
    activity = handler;
    return () => {};
  });
  sync.getSyncFolders.mockResolvedValue([icloud, google]);
  sync.getSyncSignIns.mockResolvedValue([]);
  sync.planSync.mockResolvedValue(plan);
});

function open() {
  const { value, wrapper } = app();
  render(<SyncPage />, { wrapper });
  return { user: userEvent.setup(), value };
}

describe("turning sync on", () => {
  beforeEach(() => void sync.getSync.mockResolvedValue(OFF));

  it("says what it would do, then does it in one click", async () => {
    let finish = (_: Awaited<ReturnType<typeof api.startSync>>) => {};
    sync.startSync.mockReturnValue(new Promise((resolve) => (finish = resolve)));
    const { user } = open();
    expect(await screen.findByText("Sends 6 worlds and 4 instances, up to 1.2 GB.")).toBeTruthy();
    expect(screen.queryByText(/Sign in to/)).toBeNull();
    await user.click(screen.getByRole("button", { name: "Turn on with iCloud Drive" }));
    expect(sync.startSync).toHaveBeenCalledWith("/icloud");

    // The first sync shows as it happens.
    expect(screen.getByRole("heading", { name: "Setting up with iCloud Drive" })).toBeTruthy();
    act(() => activity({ key: "w-survival-cherry-hills", name: "Cherry Hills", direction: "up", step: "sending", done: 1e8, total: 3e8 }));
    expect(await screen.findByText("Sending Cherry Hills")).toBeTruthy();
    expect(screen.getByText("100 MB of 300 MB")).toBeTruthy();

    await act(async () => {
      activity(null);
      finish(overview());
    });
    // The last item stays up for a moment.
    expect(await screen.findByRole("heading", { name: "Everything is safe in iCloud Drive" }, { timeout: 3000 })).toBeTruthy();
  });

  it("picks the folder another computer already uses", async () => {
    sync.getSyncFolders.mockResolvedValue([icloud, { ...google, existing: { devices: ["Desktop PC"], worlds: 5, instances: 2, lastSeen: NOW } }]);
    sync.planSync.mockResolvedValue({ ...plan, label: "Google Drive", worlds: 0, instances: 0, sendBytes: 0, cloudWorlds: 5, cloudInstances: 2, bringBytes: 8e8 });
    open();
    expect(await screen.findByText("Brings 5 worlds and 2 instances, 800 MB, from Desktop PC.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Turn on with Google Drive" })).toBeTruthy();
  });

  it("doesn't offer a folder that wouldn't work, and another is one click away", async () => {
    sync.planSync.mockImplementation((path) => Promise.resolve(path === "/icloud" ? { ...plan, problem: "iCloud Drive is full." } : { ...plan, label: "Google Drive" }));
    const { user } = open();
    expect((await screen.findByRole("alert")).textContent).toBe("iCloud Drive is full.");
    expect(screen.queryByRole("button", { name: /Turn on with/ })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Google Drive" }));
    expect(await screen.findByRole("button", { name: "Turn on with Google Drive" })).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("says why it didn't turn on, right there", async () => {
    sync.startSync.mockRejectedValue(new Error("Wisp can't write in iCloud Drive."));
    const { user } = open();
    await user.click(await screen.findByRole("button", { name: "Turn on with iCloud Drive" }));
    expect((await screen.findByRole("alert")).textContent).toMatch(/Sync didn't turn on\. Wisp can't write in iCloud Drive\./);
    expect(screen.getByRole("button", { name: "Turn on with iCloud Drive" })).toBeTruthy();
  });

  it("says what to do when there's no cloud app", async () => {
    sync.getSyncFolders.mockResolvedValue([]);
    open();
    expect(await screen.findByRole("heading", { name: "Wisp needs a cloud folder" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Get Dropbox" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Choose a folder" })).toBeTruthy();
  });
});

describe("older versions", () => {
  const version = (commit: string, more: Partial<SyncVersion> = {}): SyncVersion => ({ commit, at: NOW - 86_400_000, device: "Desktop PC", thisDevice: false, bytes: 3e8, files: 200, current: false, newest: false, missing: 0, ...more });

  beforeEach(() => {
    sync.getSyncHistory.mockResolvedValue([version("now", { at: NOW, current: true, newest: true }), version("gone", { missing: 12 }), version("old")]);
    sync.restoreSyncVersion.mockResolvedValue(overview());
  });

  const openHistory = async (name: string) => {
    const opened = open();
    await opened.user.click(await screen.findByRole("button", { name: `Older versions of ${name}` }));
    const dialog = await screen.findByRole("dialog");
    await within(dialog).findByText("On this computer now");
    return { ...opened, dialog };
  };

  it("brings a world back as a copy", async () => {
    const { user, dialog, value } = await openHistory("Cherry Hills");
    expect(within(dialog).getByText(/12 of its files aren't in iCloud Drive yet/)).toBeTruthy();
    // Only the one that can come back is offered.
    expect(within(dialog).getAllByRole("button", { pressed: true })).toHaveLength(1);
    await user.click(within(dialog).getByRole("button", { name: "Bring back as a copy" }));
    expect(sync.restoreSyncVersion).toHaveBeenCalledWith("w-survival-cherry-hills", "old", true);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(value.notify).toHaveBeenCalledWith(expect.objectContaining({ tone: "success", title: "An older Cherry Hills is back as a copy" }));
  });

  it("asks before replacing a world", async () => {
    const { user, dialog } = await openHistory("Cherry Hills");
    await user.click(within(dialog).getByRole("button", { name: "Replace with this one" }));
    expect(sync.restoreSyncVersion).not.toHaveBeenCalled();
    expect(within(dialog).getByText(/becomes a restore point first/)).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Replace it" }));
    expect(sync.restoreSyncVersion).toHaveBeenCalledWith("w-survival-cherry-hills", "old", false);
  });

  it("says an instance goes back everywhere, and keeps the dialog open when it can't", async () => {
    sync.restoreSyncVersion.mockRejectedValue(new Error("Survival is running."));
    const { user, dialog } = await openHistory("Survival");
    expect(within(dialog).queryByRole("button", { name: "Bring back as a copy" })).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Go back to this" }));
    expect(within(dialog).getByText(/on every computer that syncs Survival/)).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Go back everywhere" }));
    expect(sync.restoreSyncVersion).toHaveBeenCalledWith("i-survival", "old", false);
    expect((await within(dialog).findByRole("alert")).textContent).toMatch(/Survival is running\./);
  });

  it("puts the keyboard in the dialog and back where it was", async () => {
    const { user, dialog } = await openHistory("Cherry Hills");
    expect(dialog.contains(document.activeElement)).toBe(true);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Older versions of Cherry Hills" }));
  });

  it("says so when there are none, or they can't be read", async () => {
    sync.getSyncHistory.mockRejectedValueOnce(new Error("The folder isn't there."));
    sync.getSyncHistory.mockResolvedValue([]);
    const { user } = open();
    await user.click(await screen.findByRole("button", { name: "Older versions of Cherry Hills" }));
    expect((await screen.findByRole("alert")).textContent).toMatch(/The folder isn't there\./);
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText(/No versions yet/)).toBeTruthy();
  });
});

describe("the everyday page", () => {
  it("shows an overview from before sync said this much", async () => {
    sync.getSync.mockResolvedValue({ phase: "unreachable", folder: overview().folder, message: null, lastSynced: NOW, devices: overview().devices, items: [instance(), world("Cherry Hills", { kind: "failed", message: "It's locked." })], usage: null });
    open();
    expect(await screen.findByRole("heading", { name: "Can't reach iCloud Drive" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "What follows you" })).toBeTruthy();
    expect(screen.queryByRole("heading", { name: "What sync did lately" })).toBeNull();
  });

  it("offers what the trouble asks for", async () => {
    sync.getSync.mockResolvedValue(overview({ phase: "failed", trouble: { kind: "disk-full", title: "This computer's disk is full", advice: "Make some room.", action: "retry" } }));
    sync.syncNow.mockResolvedValue(overview());
    const { user } = open();
    await user.click(await screen.findByRole("button", { name: "Try again" }));
    expect(sync.syncNow).toHaveBeenCalled();
    expect(await screen.findByRole("heading", { name: "Everything is safe in iCloud Drive" })).toBeTruthy();
  });

  it("settles a world with the copy you choose", async () => {
    sync.getSync.mockResolvedValue(overview({ items: [world("Cherry Hills", { kind: "conflict", hereAt: NOW, choices: [{ commit: "c1", device: "Desktop PC", at: NOW }] })] }));
    sync.resolveSync.mockResolvedValue(overview());
    const { user } = open();
    await user.click(await screen.findByRole("button", { name: "Use Desktop PC's" }));
    expect(sync.resolveSync).toHaveBeenCalledWith("w-survival-cherry-hills", { keep: "cloud", commit: "c1" });
  });

  it("syncs a world again that was taken out, when it's still on this computer", async () => {
    const removed = { kind: "removed" as const, device: "This Mac" };
    sync.getSync.mockResolvedValue(overview({ items: [instance(), world("Cherry Hills", removed), world("Dunes", removed, { instanceId: null, world: null })] }));
    sync.bringSyncItem.mockResolvedValue(overview());
    const { user } = open();
    await user.click(await screen.findByRole("button", { name: "Sync again: Cherry Hills" }));
    expect(sync.bringSyncItem).toHaveBeenCalledWith("w-survival-cherry-hills");
    expect(await screen.findByRole("button", { name: "Older versions of Cherry Hills" })).toBeTruthy();
    // Not one that isn't here any more.
    expect(screen.queryByRole("button", { name: "Sync again: Dunes" })).toBeNull();
  });

  it("checks every file and says how it went", async () => {
    sync.checkSync.mockResolvedValue({ files: 1204, bytes: 2e9, damaged: 0, missing: 0, repaired: 0 });
    const { user } = open();
    await user.click(await screen.findByRole("button", { name: "Check everything" }));
    expect(await screen.findByText(/in good order\./)).toBeTruthy();
  });
});

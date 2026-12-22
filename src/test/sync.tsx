import type { ReactNode } from "react";
import { vi } from "vitest";
import type { Settings, SyncItem, SyncItemState, SyncOverview } from "../data/types";
import { AppContext, type AppContextValue } from "../state/AppContext";

/** Made-up sync, for tests. */
export const NOW = Date.UTC(2026, 11, 22, 12);
const HOUR = 3_600_000;

export const synced: SyncItemState = { kind: "synced", device: "This Mac", at: NOW - 3 * HOUR };

export const world = (name: string, state: SyncItemState = synced, more: Partial<SyncItem> = {}): SyncItem => ({
  key: `w-survival-${name.toLowerCase().replace(/ /g, "-")}`,
  kind: "world",
  name,
  instanceId: "survival",
  instanceName: "Survival",
  world: name,
  state,
  ...more,
});

export const instance = (name = "Survival", state: SyncItemState = synced, more: Partial<SyncItem> = {}): SyncItem => ({ key: `i-${name.toLowerCase()}`, kind: "instance", name, instanceId: name.toLowerCase(), world: null, state, ...more });

export const overview = (patch: Partial<SyncOverview> = {}): SyncOverview => ({
  folder: { kind: "icloud", label: "iCloud Drive", path: "/Users/tess/iCloud/Wisp", since: NOW - 30 * 24 * HOUR },
  phase: "idle",
  message: null,
  lastSynced: NOW - 60_000,
  items: [instance(), world("Cherry Hills")],
  devices: [
    { id: "a", name: "This Mac", os: "macOS", seen: NOW, this: true, playing: [] },
    { id: "b", name: "Desktop PC", os: "Windows", seen: NOW - HOUR, this: false, playing: [] },
  ],
  usage: 2_400_000_000,
  ...patch,
});

export const OFF = overview({ folder: null, lastSynced: null, items: [], devices: [], usage: null });

const settings = { sync: { worlds: true, instances: true, options: true, servers: true, resourcePacks: true, screenshots: false, settleConflicts: true } } as Settings;

/** The app around a page, with only what sync's pages use. */
export function app(patch: Partial<AppContextValue> = {}) {
  const value = { settings, updateSettings: vi.fn(), notify: vi.fn(), now: NOW, refreshHome: vi.fn(() => Promise.resolve()), home: null, openInstance: vi.fn(), openWorld: vi.fn(), ...patch } as unknown as AppContextValue;
  return { value, wrapper: ({ children }: { children: ReactNode }) => <AppContext value={value}>{children}</AppContext> };
}

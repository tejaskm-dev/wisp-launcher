// Development-only: made-up states of cloud sync for looking at its screens in a plain browser
// (browserPreview.ts hands these on). Nothing here shows unless the URL asks for it:
//
//   ?sync=off         not set up yet; turning it on acts out a first sync
//   ?sync=join        the same, with another computer already syncing through Google Drive
//   ?sync=none        no cloud app on this computer
//   ?sync=signin      no cloud app, in a build that can sign in to one by itself
//   ?sync=blocked     the likeliest folder can't be used
//   ?sync=first       just turned on, nothing listed yet
//   ?sync=on          everything in step
//   ?sync=syncing     something moving
//   ?sync=conflict    a world changed on two computers
//   ?sync=in-use      the other computer is playing the instance (press Play for its dialog)
//   ?sync=waiting     files still arriving
//   ?sync=stuck       the same, for over an hour
//   ?sync=failed      two things that didn't sync (press Play for the dialog)
//   ?sync=needs-update, ?sync=newer-items    a newer Wisp wrote the folder, or some things in it
//   ?sync=unreachable, ?sync=full            the folder is gone, or this disk is full
//   ?sync=unfinished  an update cut off partway (press Play for its dialog)

import type {
  CloudFolder,
  LaunchCheck,
  SyncActivity,
  SyncCheck,
  SyncEvent,
  SyncItem,
  SyncOverview,
  SyncPlan,
  SyncSignIn,
  SyncStatus,
  SyncVersion,
} from "./types";

const params = new URLSearchParams(window.location.search);
const forced = params.get("sync");
const forcedState = params.get("state");

function simulate<T>(load: () => T): Promise<T> {
  if (forcedState === "loading") return new Promise<T>(() => {});
  if (forcedState === "error") return Promise.reject(new Error("Simulated failure (?state=error)"));
  return Promise.resolve(load());
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const MB = 1_000_000;
const started = Date.now();
const ago = (time: number) => started - time;

const OFF: SyncOverview = { phase: "off", folder: null, message: null, lastSynced: null, devices: [], items: [], usage: null };
const NOT_SET_UP = new Set(["off", "join", "none", "signin", "blocked"]);

const ICLOUD: CloudFolder = { kind: "icloud", label: "iCloud Drive", path: "/Users/you/Library/Mobile Documents/com~apple~CloudDocs", existing: null };
const GOOGLE: CloudFolder = { kind: "google-drive", label: "Google Drive", path: "/Users/you/Library/CloudStorage/GoogleDrive-you@example.com/My Drive", existing: null };
const DROPBOX: CloudFolder = { kind: "dropbox", label: "Dropbox", path: "/Users/you/Library/CloudStorage/Dropbox", existing: null };
const PICKED = "/Volumes/Games drive/Shared";

function items(): SyncItem[] {
  const world = (key: string, name: string, instance: [string | null, string], state: SyncItem["state"], bytes: number | null, versions = 6): SyncItem => ({
    key,
    kind: "world",
    name,
    instanceId: instance[0],
    world: name,
    state,
    bytes,
    versions,
    instanceName: instance[1],
  });
  const instance = (key: string, name: string, id: string | null, state: SyncItem["state"], bytes: number, versions = 3): SyncItem => ({ key, kind: "instance", name, instanceId: id, world: null, state, bytes, versions, instanceName: name });
  const survival: [string, string] = ["survival", "Survival"];
  const create: [string, string] = ["create", "Create: Clockwork Isles"];
  const here = "This computer";
  const other = "Desktop PC";
  return [
    instance("i-1", "Survival", "survival", { kind: "synced", at: ago(3 * HOUR), device: other }, 14 * MB, 4),
    world("w-1-a", "Cherry Hills", survival, forced === "unfinished" ? { kind: "pending", why: "Its last update was cut off" } : { kind: "synced", at: ago(4 * MINUTE), device: other }, 312 * MB, 9),
    world(
      "w-1-b",
      "Frostpeak",
      survival,
      forced === "waiting"
        ? { kind: "waiting", files: 3, since: ago(6 * MINUTE), stuck: false }
        : forced === "stuck"
          ? { kind: "waiting", files: 3, since: ago(3 * HOUR), stuck: true }
          : forced === "failed"
            ? { kind: "failed", message: "A file in this world is open in another app (session.lock).", advice: "Close anything that has the world open, like a map viewer, and try again." }
            : forced === "newer-items"
              ? { kind: "needs-update" }
              : { kind: "synced", at: ago(90 * MINUTE), device: here },
      846 * MB,
      5,
    ),
    world("w-1-c", "Dune Temple", survival, { kind: "cloud-only", at: ago(5 * HOUR), device: other, bytes: 1_840 * MB, needsInstance: false }, 1_840 * MB, 2),
    ...(forced === "conflict"
      ? [world("w-1-d", "Moonlit Shrine", survival, { kind: "conflict", choices: [{ commit: "c1", device: other, at: ago(25 * MINUTE) }], hereAt: ago(12 * MINUTE) }, 128 * MB, 4)]
      : []),
    instance("i-2", "Create: Clockwork Isles", "create", forced === "newer-items" ? { kind: "needs-update" } : { kind: "synced", at: ago(2 * DAY), device: here }, 61 * MB, 2),
    world("w-2-a", "Gearhaven", create, forced === "in-use" ? { kind: "in-use", device: other } : { kind: "synced", at: ago(26 * HOUR), device: here }, 204 * MB, 7),
    instance(
      "i-3",
      "Snapshot testing",
      "snapshots",
      forced === "failed" ? { kind: "failed", message: "Wisp isn't allowed to read its config folder.", advice: "Give Wisp access to the folder, then try again." } : forced === "syncing" ? { kind: "pending", why: "Modrinth couldn't be asked about its mods" } : { kind: "synced", at: ago(6 * DAY), device: here },
      2 * MB,
      1,
    ),
    instance("i-4", "All the Mods 11", null, { kind: "cloud-only", at: ago(9 * DAY), device: other, bytes: 1_310 * MB, needsInstance: false }, 1_310 * MB, 1),
    world("w-4-a", "Skyblock", [null, "All the Mods 11"], { kind: "cloud-only", at: ago(9 * DAY), device: other, bytes: 420 * MB, needsInstance: true }, 420 * MB, 1),
  ];
}

function log(): SyncEvent[] {
  const troubled: SyncEvent[] = forced === "failed" ? [{ at: ago(4 * MINUTE), kind: "problem", text: "Frostpeak didn't sync: a file in it is open in another app.", key: "w-1-b" }] : [];
  return [
    ...troubled,
    { at: ago(4 * MINUTE), kind: "brought", text: "Brought Cherry Hills from Desktop PC, 38 MB.", key: "w-1-a" },
    { at: ago(90 * MINUTE), kind: "sent", text: "Sent Frostpeak, 12 MB.", key: "w-1-b" },
    { at: ago(3 * HOUR), kind: "brought", text: "Brought Survival's mods and settings from Desktop PC: 2 mods updated.", key: "i-1" },
    { at: ago(5 * HOUR), kind: "settled", text: "Gearhaven changed here and on Desktop PC. Kept this computer's copy, played later; Desktop PC's stays in its restore points.", key: "w-2-a" },
    { at: ago(26 * HOUR), kind: "sent", text: "Sent Gearhaven, 21 MB.", key: "w-2-a" },
    { at: ago(27 * HOUR), kind: "repaired", text: "Found a damaged file of Gearhaven in iCloud Drive and wrote it again.", key: "w-2-a" },
    { at: ago(2 * DAY), kind: "finished", text: "Finished putting Create: Clockwork Isles in place after the computer switched off.", key: "i-2" },
    { at: ago(3 * DAY), kind: "restored", text: "Brought back Cherry Hills from Friday as a copy.", key: "w-1-a" },
  ];
}

function overviewOn(folder: CloudFolder = ICLOUD): SyncOverview {
  const newer = forced === "needs-update";
  const full = forced === "full";
  const gone = forced === "unreachable";
  const late = forced === "waiting" || forced === "stuck";
  return {
    phase: late ? "waiting" : gone ? "unreachable" : newer ? "needs-update" : full ? "failed" : "idle",
    folder: { path: `${folder.path}/Wisp`, kind: folder.kind, label: folder.label, since: ago(3 * DAY) },
    message: late ? `Waiting for ${folder.label} to bring 3 files from your other computer.` : null,
    lastSynced: ago(gone || newer || full ? 5 * HOUR : 4 * MINUTE),
    devices: [
      { id: "a", name: "This computer", os: "macOS", seen: started, playing: [], this: true },
      { id: "b", name: "Desktop PC", os: "Windows", seen: ago(forced === "in-use" ? MINUTE : forced === "stuck" ? 9 * HOUR : 40 * MINUTE), playing: forced === "in-use" ? ["Survival"] : [], this: false },
    ],
    items: items(),
    usage: 2_400 * MB,
    trouble: gone
      ? { kind: "unreachable", title: `Can't reach ${folder.label}`, advice: `Wisp's folder isn't there. Open ${folder.label} and check you're signed in; if you moved the folder, pick it again.`, action: "retry" }
      : newer
        ? { kind: "needs-update", title: "This Wisp is too old for the folder", advice: "A newer Wisp on another computer wrote it. Update Wisp here and sync carries on; until then nothing is read or changed.", action: "check-updates" }
        : full
          ? { kind: "disk-full", title: "This computer's disk is full", advice: "Cherry Hills needs 312 MB and there's 90 MB left. Make some room, then try again.", action: "retry" }
          : null,
    log: log(),
  };
}

let current: SyncOverview =
  !forced || NOT_SET_UP.has(forced)
    ? OFF
    : forced === "first"
      ? { ...overviewOn(), phase: "working", lastSynced: null, items: [], devices: overviewOn().devices.slice(0, 1), usage: null, log: [] }
      : overviewOn();

export const sync = () => simulate(() => current);

export function syncStatus(): SyncStatus {
  if (!current.folder) return { state: "off" };
  const conflicts = current.items.filter((item) => item.state.kind === "conflict").length;
  return { state: "on", label: current.folder.label, kind: current.folder.kind, phase: current.phase, lastSynced: current.lastSynced, message: current.message, conflicts };
}

/** What Play would stop for (?sync=conflict, in-use, waiting, stuck, unfinished and failed show each dialog). */
export const launchCheck = (): Promise<LaunchCheck> =>
  Promise.resolve({
    conflicts: current.items.filter((item) => item.state.kind === "conflict"),
    inUse: forced === "in-use" ? "Desktop PC" : null,
    waiting: forced === "waiting" || forced === "stuck" ? 3 : 0,
    unfinished: forced === "unfinished" ? current.items.filter((item) => item.key === "w-1-a") : [],
    failed: forced === "failed" ? current.items.filter((item) => item.state.kind === "failed" && item.instanceId === "survival") : [],
  });

export const syncFolders = () =>
  simulate((): CloudFolder[] => {
    if (!forced || forced === "none" || forced === "signin") return [];
    if (forced !== "join") return [ICLOUD, GOOGLE, DROPBOX];
    return [{ ...GOOGLE, existing: { devices: ["Desktop PC"], instances: 2, worlds: 5, lastSeen: ago(HOUR) } }, ICLOUD, DROPBOX];
  });

export const pickSyncFolder = () => Promise.resolve(forced ? PICKED : null);

export const planSync = (path: string): Promise<SyncPlan> =>
  simulate(() => {
    const folder = [ICLOUD, GOOGLE, DROPBOX].find((candidate) => candidate.path === path);
    const joining = forced === "join" && path === GOOGLE.path;
    return {
      label: folder?.label ?? path.split("/").pop() ?? path,
      kind: folder?.kind ?? "folder",
      worlds: joining ? 1 : 6,
      instances: joining ? 1 : 4,
      sendBytes: joining ? 96 * MB : 1_200 * MB,
      cloudWorlds: joining ? 5 : 0,
      cloudInstances: joining ? 2 : 0,
      bringBytes: joining ? 800 * MB : 0,
      freeHere: 212_000 * MB,
      problem: forced === "blocked" && path === ICLOUD.path ? "Wisp can't write in iCloud Drive: it's full. Make some room there, or use another folder." : null,
    };
  });

// ── Things moving ──

const listeners = new Set<(activity: SyncActivity | null) => void>();
const say = (activity: SyncActivity | null) => {
  for (const listener of listeners) listener(activity);
};

type Leg = [key: string, name: string, step: NonNullable<SyncActivity["step"]>, total: number, ticks: number];

const TICK_MS = 120;

/** Acts out each leg in turn, a few percent at a time, then falls quiet. */
async function move(legs: Leg[]) {
  for (const [key, name, step, total, ticks] of legs) {
    for (let tick = 0; tick < ticks; tick += 1) {
      say({ key, name, direction: step === "sending" ? "up" : "down", done: Math.round((total * tick) / ticks), total, step });
      await new Promise((next) => window.setTimeout(next, TICK_MS));
    }
  }
  say(null);
}

const FIRST: Leg[] = [
  ["i-1", "Survival", "checking", 14 * MB, 6],
  ["i-1", "Survival", "sending", 14 * MB, 8],
  ["w-1-a", "Cherry Hills", "sending", 312 * MB, 22],
  ["w-1-b", "Frostpeak", "sending", 846 * MB, 26],
  ["w-2-a", "Gearhaven", "sending", 204 * MB, 14],
];
const EVERYDAY: Leg[] = [
  ["w-1-a", "Cherry Hills", "sending", 312 * MB, 60],
  ["w-1-b", "Frostpeak", "bringing", 846 * MB, 60],
  ["w-1-b", "Frostpeak", "placing", 846 * MB, 16],
];

export function onSyncActivity(handler: (activity: SyncActivity | null) => void): () => void {
  listeners.add(handler);
  if (listeners.size === 1 && (forced === "syncing" || forced === "first")) {
    void (async () => {
      while (listeners.size > 0) await move(forced === "first" ? FIRST : EVERYDAY);
    })();
  }
  return () => void listeners.delete(handler);
}

export async function startSync(): Promise<SyncOverview> {
  if (!forced) throw new Error("Cloud sync needs the desktop app.");
  if (forced === "blocked") throw new Error("Couldn't set up sync there: iCloud Drive is full.");
  await move(FIRST);
  current = overviewOn(forced === "join" ? GOOGLE : ICLOUD);
  current = { ...current, lastSynced: Date.now(), log: [{ at: Date.now(), kind: "sent", text: "Sent 6 worlds and 4 instances.", key: null }] };
  return current;
}

export async function stopSync(): Promise<SyncOverview> {
  current = OFF;
  return current;
}

export async function syncNow(): Promise<SyncOverview> {
  if (forced === "first") return new Promise(() => {});
  await new Promise((next) => window.setTimeout(next, 900));
  if (current.phase === "idle") current = { ...current, lastSynced: Date.now() };
  return current;
}

/** A conflict chosen, or something brought here: it's in step afterwards. */
export async function settleSyncItem(key: string): Promise<SyncOverview> {
  await new Promise((next) => window.setTimeout(next, 900));
  current = { ...current, items: current.items.map((item) => (item.key === key ? { ...item, state: { kind: "synced", at: Date.now(), device: "This computer" } } : item)) };
  return current;
}

export async function dropSyncItem(key: string): Promise<SyncOverview> {
  current = { ...current, items: current.items.map((item) => (item.key === key ? { ...item, state: { kind: "removed", device: "This computer" } } : item)) };
  return current;
}

// ── Older versions, checking, signing in ──

export const syncHistory = (key: string): Promise<SyncVersion[]> =>
  simulate(() => {
    const item = current.items.find((candidate) => candidate.key === key);
    const count = item?.versions ?? 0;
    const size = item?.bytes ?? 0;
    const at = item?.state.kind === "synced" ? item.state.at : ago(4 * MINUTE);
    const gaps = [0, 21 * HOUR, 2 * DAY, 3 * DAY + 5 * HOUR, 6 * DAY, 9 * DAY, 13 * DAY, 18 * DAY, 24 * DAY];
    return Array.from({ length: count }, (_, index) => ({
      commit: `${key}-${count - index}`,
      at: at - (gaps[index] ?? index * 3 * DAY),
      device: index % 3 === 1 ? "This computer" : "Desktop PC",
      thisDevice: index % 3 === 1,
      files: 214 - index * 6,
      bytes: Math.round(size * (1 - index * 0.045)),
      current: index === 0,
      newest: index === 0,
      missing: index === 3 ? 12 : 0,
    }));
  });

export async function restoreSyncVersion(key: string, commit: string, asCopy: boolean): Promise<SyncOverview> {
  const item = current.items.find((candidate) => candidate.key === key);
  if (!item) throw new Error("That version isn't there any more.");
  const size = item.bytes ?? 0;
  await move([
    [key, item.name, "bringing", size, 14],
    [key, item.name, "placing", size, 5],
  ]);
  const at = Date.now();
  const entry: SyncEvent = { at, kind: "restored", text: asCopy ? `Brought back an older ${item.name} as a copy.` : `${item.name} went back to an older version.`, key };
  const next = asCopy
    ? [...current.items, { ...item, key: `${key}-copy-${commit}`, name: `${item.name} (older)`, world: `${item.world} (older)`, versions: 1, state: { kind: "synced" as const, at, device: "This computer" } }]
    : current.items.map((candidate) => (candidate.key === key ? { ...candidate, versions: (candidate.versions ?? 0) + 1, state: { kind: "synced" as const, at, device: "This computer" } } : candidate));
  current = { ...current, items: next, log: [entry, ...(current.log ?? [])] };
  return current;
}

export async function checkSync(): Promise<SyncCheck> {
  await move([["all", "iCloud Drive", "checking", 2_400 * MB, 24]]);
  return forced === "failed" ? { files: 4_210, bytes: 2_400 * MB, damaged: 3, missing: 4, repaired: 2 } : { files: 4_210, bytes: 2_400 * MB, damaged: 0, missing: 0, repaired: 0 };
}

export const syncSignIns = (): Promise<SyncSignIn[]> =>
  Promise.resolve(
    forced === "signin"
      ? [
          { kind: "onedrive", label: "OneDrive" },
          { kind: "google-drive", label: "Google Drive" },
        ]
      : [],
  );

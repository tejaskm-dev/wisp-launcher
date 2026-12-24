// Development-only stand-in for the Rust commands, so `pnpm dev` in a plain browser behaves like the
// app: the same public APIs are fetched directly, and settings and instances live in this browser's
// storage. The desktop app never loads this file; there everything comes from crates/wisp-core.

import { DEFAULT_SETTINGS } from "./defaults";
import type {
  SignInProgress,
  SignInStopped,
  AlbumPictures,
  Spot,
  Tally,
  FoundLauncher,
  LauncherImportOutcome,
  SetupSizes,
  SetupWish,
  ModAction,
  ModeratedServer,
  ModView,
  RolePower,
  RolesChanged,
  ServerRoles,
  InstanceItem,
  ItemUpdate,
  Account,
  Category,
  HomeSnapshot,
  Instance,
  InstanceMemory,
  JournalEntry,
  JournalQuery,
  Skin,
  SkinLibrary,
  Cosmetic,
  SkinModel,
  Loader,
  LoaderTag,
  LoaderVersion,
  NewInstance,
  PatchNote,
  Project,
  ProjectDetails,
  ProjectSummary,
  ProjectVersion,
  PublicServer,
  SavedServer,
  SearchQuery,
  SearchResults,
  ServerStatus,
  Settings,
  SkinLayerData,
  VersionList,
  ConsoleLine,
  HostedView,
  PlayitTunnel,
  GameLetters,
  ServerLook,
  ServerLookView,
  PlayerList,
  ServerPlayers,
  JoinReport,
  JoinReportView,
  NetEntry,
  ReceivedReport,
  WorldSummary,
  AppLogDay,
  AppLogEntry,
  AppLogPage,
  AppLogQuery,
  AppLogUsage,
  UiLogInput,
  AddedMany,
  CleanupPlan,
  Collection,
  CollectionProject,
  Readiness,
  Rested,
  SetupsView,
  StorageItem,
  StorageReport,
  CompanionCode,
  CompanionView,
  LinkedPhone,
  PhoneCode, FenceView } from "./types";

const LOADERS = [
  "fabric", "forge", "neoforge", "quilt", "iris", "optifine", "canvas", "vanilla", "minecraft", "datapack",
  "babric", "bta-babric", "java-agent", "legacy-fabric", "liteloader", "modloader", "nilloader", "ornithe", "rift",
];
const MODRINTH = "https://api.modrinth.com/v2";

// Add ?state=loading or ?state=error to the URL to see the skeletons and error states.
const forcedState = new URLSearchParams(window.location.search).get("state");
const previewWorlds = new URLSearchParams(window.location.search).get("worlds");

function simulate<T>(load: () => Promise<T>): Promise<T> {
  if (forcedState === "loading") return new Promise<T>(() => {});
  if (forcedState === "error") return Promise.reject(new Error("Simulated failure (?state=error)"));
  return load();
}

function readStorage<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

function writeStorage(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Storage can be unavailable (private mode); the preview just won't remember.
  }
}

export async function getSettings(): Promise<Settings> {
  const stored = readStorage<Partial<Settings>>("wisp.preview.settings", {});
  const d = DEFAULT_SETTINGS;
  return {
    ...d,
    ...stored,
    home: { ...d.home, ...stored.home },
    gameWindow: { ...d.gameWindow, ...stored.gameWindow },
    hooks: { ...d.hooks, ...stored.hooks },
    newInstances: { ...d.newInstances, ...stored.newInstances },
    javaPaths: { ...d.javaPaths, ...stored.javaPaths },
    sync: { ...d.sync, ...stored.sync },
    journal: { ...d.journal, ...stored.journal },
  };
}

export async function setSettings(next: Settings): Promise<Settings> {
  writeStorage("wisp.preview.settings", next);
  return next;
}

const listInstances = () => readStorage<Instance[]>("wisp.preview.instances", []);
const readAccount = () => readStorage<Account | null>("wisp.preview.account", null);

export function home(): Promise<HomeSnapshot> {
  if (forcedState === "loading") return new Promise<HomeSnapshot>(() => {});
  const instances = [...listInstances()].sort((a, b) => (b.lastPlayed ?? b.created) - (a.lastPlayed ?? a.created));
  const servers: HomeSnapshot["servers"] = [];
  for (const instance of instances) {
    for (const saved of readServers(instance.id)) {
      const known = servers.find((server) => server.address.toLowerCase() === saved.address.toLowerCase());
      if (known) known.instanceIds.push(instance.id);
      else servers.push({ ...saved, instanceIds: [instance.id], lastPlayed: null, kind: saved.address.startsWith("127.0.0.1:") ? "through-wisp" : "listed" });
    }
  }
  const worlds = sampleWorlds(instances);
  return Promise.resolve({ account: readAccount(), device: { name: "This computer", os: "" }, instances, worlds, servers, sync: syncStatus() });
}

/**
 * Add ?worlds=sample to the URL to see Home with worlds in it (the preview has no game folders to
 * read real ones from). Never shown otherwise.
 */
function sampleWorlds(instances: Instance[]): WorldSummary[] {
  if (previewWorlds !== "sample") return [];
  const owner = instances[0] ?? { id: "sample", name: "Vanilla Survival" };
  const hour = 3_600_000;
  const now = Date.now();
  const world = (folder: string, name: string, ago: number, extra: Partial<WorldSummary> = {}): WorldSummary => ({
    id: `${owner.id}/${folder}`,
    instanceId: owner.id,
    instanceName: owner.name,
    folder,
    name,
    icon: null,
    cover: null,
    loader: "Vanilla 26.3",
    modCount: 0,
    lastPlayed: now - ago,
    lastDevice: null,
    lastDeviceIsThis: true,
    note: null,
    noteAt: null,
    sync: { kind: "local" },
    gameMode: "survival",
    hardcore: false,
    cheats: false,
    difficulty: "normal",
    version: "26.3",
    playSeconds: null,
    ...extra,
  });
  return [
    world("lantern-hollow", "Lantern Hollow", 2 * hour, { playSeconds: 46 * hour / 1000 }),
    world("frostpeak", "Frostpeak", 26 * hour),
    world("sakura-vale", "Sakura Vale", 74 * hour, { note: "Finish the bridge to the blossom island." }),
    world("dune-temple", "Dune Temple", 120 * hour, { gameMode: "creative" }),
    world("treehouse", "Treehouse", 170 * hour),
  ];
}

// ── Cloud sync ──
// Its made-up states live in syncPreview.ts and show only with ?sync=... in the URL.

import { syncStatus } from "./syncPreview";
export {
  checkSync,
  dropSyncItem,
  launchCheck,
  onSyncActivity,
  pickSyncFolder,
  planSync,
  restoreSyncVersion,
  settleSyncItem,
  startSync,
  stopSync,
  sync,
  syncFolders,
  syncHistory,
  syncNow,
  syncSignIns,
} from "./syncPreview";

const readServers = (instanceId: string) => readStorage<SavedServer[]>(`wisp.preview.servers.${instanceId}`, []);

export async function addServer(instanceId: string, name: string, address: string): Promise<SavedServer> {
  const trimmed = address.trim();
  if (!trimmed) throw new Error("Type the server's address, like play.example.net.");
  const list = readServers(instanceId);
  if (list.some((server) => server.address.toLowerCase() === trimmed.toLowerCase())) throw new Error(`${trimmed} is already in this instance's server list.`);
  const saved: SavedServer = { name: name.trim() || trimmed, address: trimmed, icon: null };
  writeStorage(`wisp.preview.servers.${instanceId}`, [...list, saved]);
  return saved;
}

export async function removeServer(instanceId: string, address: string): Promise<void> {
  writeStorage(`wisp.preview.servers.${instanceId}`, readServers(instanceId).filter((server) => server.address.toLowerCase() !== address.toLowerCase()));
}

export async function serverStatuses(addresses: string[]): Promise<ServerStatus[]> {
  return addresses.map((address) => ({
    address,
    online: false,
    motd: [],
    version: null,
    protocol: null,
    players: null,
    maxPlayers: null,
    sample: [],
    icon: null,
    pingMs: null,
    error: "Checking servers needs the desktop app.",
  }));
}

export async function publicServers(): Promise<PublicServer[]> {
  const list = await import("../../crates/wisp-core/src/servers.json");
  return list.default as PublicServer[];
}

export async function addOfflineAccount(name: string): Promise<Account> {
  const trimmed = name.trim();
  if (!/^\w{3,16}$/.test(trimmed)) throw new Error("Use 3 to 16 letters, numbers or underscores.");
  const account: Account = { id: `preview-${trimmed.toLowerCase()}`, name: trimmed, uuid: "", kind: "offline" };
  writeStorage("wisp.preview.account", account);
  return account;
}

/** `?signin`: Microsoft sign-in works here; `?signin=not-approved` (or another reason) stops there. */
const signInAsked = new URLSearchParams(window.location.search).get("signin");
let stopSignIn: (() => void) | null = null;

export async function canSignIn(): Promise<boolean> {
  return signInAsked !== null;
}

export async function signInWithMicrosoft(onProgress: (progress: SignInProgress) => void): Promise<Account> {
  const page = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
  const stopped = new Promise<never>((_, reject) => (stopSignIn = () => reject({ kind: "cancelled", message: "The sign-in was cancelled." } satisfies SignInStopped)));
  const pause = (ms: number) => Promise.race([new Promise((done) => setTimeout(done, ms)), stopped]);
  onProgress({ stage: "browser", page });
  // "waiting" stays in the browser, to look at it.
  await pause(signInAsked === "waiting" ? 600_000 : 2500);
  onProgress({ stage: "xbox", page });
  await pause(900);
  const why = SIGN_IN_STOPS[signInAsked ?? ""];
  if (why && signInAsked !== "not-approved" && signInAsked !== "no-game" && signInAsked !== "no-name") throw { kind: signInAsked, message: why };
  onProgress({ stage: "minecraft", page });
  await pause(900);
  if (why) throw { kind: signInAsked, message: why };
  const account: Account = { id: "069a79f444e94726a5befca90e38aaf5", name: "Notch", uuid: "069a79f444e94726a5befca90e38aaf5", kind: "microsoft" };
  writeStorage("wisp.preview.account", account);
  return account;
}

const SIGN_IN_STOPS: Record<string, string> = {
  "not-approved": "Your account is fine. Microsoft signed you in, but Mojang hasn't approved Wisp yet, and only Mojang can open that last door.",
  "no-game": "This Microsoft account doesn't own Minecraft: Java Edition. If you bought it with another one, sign in with that.",
  "no-name": "This account owns Minecraft but has no player name yet. Pick one at minecraft.net, then sign in again.",
  "no-xbox": "This Microsoft account has no Xbox profile yet. Sign in once at minecraft.net to make one, then try again.",
};

export async function cancelSignIn(): Promise<void> {
  stopSignIn?.();
}

export async function removeAccount(_id: string): Promise<void> {
  writeStorage("wisp.preview.account", null);
}

export async function launchInstance(): Promise<void> {
  throw new Error("Launching needs the desktop app. Run pnpm tauri dev.");
}

export async function createInstance(request: NewInstance): Promise<Instance> {
  const name = request.name.trim();
  if (!name) throw new Error("Give the instance a name.");
  let loaderVersion = request.loaderVersion;
  if (request.loader !== "vanilla" && !loaderVersion) {
    const versions = await loaderVersions(request.loader, request.gameVersion);
    loaderVersion = (versions.find((version) => version.recommended) ?? versions[0])?.version ?? null;
    if (!loaderVersion) throw new Error(`That loader doesn't support Minecraft ${request.gameVersion} yet.`);
  }
  const existing = listInstances();
  const base = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "instance";
  let id = base;
  for (let n = 2; existing.some((instance) => instance.id === id); n += 1) id = `${base}-${n}`;
  const instance: Instance = {
    id,
    name,
    gameVersion: request.gameVersion,
    loader: request.loader,
    loaderVersion,
    created: Date.now(),
    lastPlayed: null,
    icon: request.icon,
    modpack: null,
  };
  writeStorage("wisp.preview.instances", [...existing, instance]);
  return instance;
}

export async function versions(): Promise<VersionList> {
  const response = await fetch("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json");
  if (!response.ok) throw new Error(`Mojang returned ${response.status}`);
  const manifest = (await response.json()) as {
    latest: { release: string; snapshot: string };
    versions: { id: string; type: string; releaseTime: string }[];
  };
  return {
    latestRelease: manifest.latest.release,
    latestSnapshot: manifest.latest.snapshot,
    versions: manifest.versions.map((version) => ({ id: version.id, kind: version.type, released: version.releaseTime })),
  };
}

interface ModrinthHit {
  project_id: string;
  slug: string;
  title: string;
  author: string;
  description?: string;
  project_type: Project["projectType"];
  downloads: number;
  follows?: number;
  date_modified?: string;
  categories?: string[];
  display_categories?: string[];
  versions?: string[];
  icon_url?: string | null;
  featured_gallery?: string | null;
  gallery?: string[];
  color?: number | null;
}

export function search(query: SearchQuery): Promise<SearchResults> {
  if (query.source === "curseforge") return Promise.reject(new Error("CurseForge needs an API key. Add one in Settings → Mod sources."));
  return simulate(async () => {
    const facets = [[`project_type:${query.projectType}`]];
    const loaders = query.loaders.filter((loader) => LOADERS.includes(loader));
    if (loaders.length) facets.push(loaders.map((loader) => `categories:${loader}`));
    for (const category of query.categories) facets.push([`categories:${category}`]);
    if (query.gameVersion) facets.push([`versions:${query.gameVersion}`]);
    if (query.environment === "client") facets.push(["client_side:required", "client_side:optional"]);
    if (query.environment === "server") facets.push(["server_side:required", "server_side:optional"]);
    const params = new URLSearchParams({
      query: query.query.trim(),
      facets: JSON.stringify(facets),
      index: query.sort,
      offset: String(query.offset),
      limit: String(query.limit),
    });
    const response = await fetch(`https://api.modrinth.com/v2/search?${params}`);
    if (!response.ok) throw new Error(`Modrinth returned ${response.status}`);
    const body = (await response.json()) as { hits: ModrinthHit[]; total_hits: number; offset: number };
    return { hits: body.hits.map(toProject), total: body.total_hits, offset: body.offset };
  });
}

function toProject(hit: ModrinthHit): Project {
  return {
    id: hit.project_id,
    slug: hit.slug,
    title: hit.title,
    author: hit.author,
    description: hit.description ?? "",
    projectType: hit.project_type,
    downloads: hit.downloads,
    follows: hit.follows ?? 0,
    updated: hit.date_modified ?? "",
    loaders: (hit.categories ?? []).filter((category) => LOADERS.includes(category)),
    gameVersion: hit.versions?.at(-1) ?? null,
    tags: hit.display_categories ?? [],
    imageUrl: hit.featured_gallery ?? hit.gallery?.find((url) => url.includes("_350.")) ?? null,
    iconUrl: hit.icon_url ?? null,
    color: hit.color ?? null,
  };
}

export function featuredModpacks(): Promise<Project[]> {
  return search({ source: "modrinth", query: "", projectType: "modpack", sort: "follows", loaders: [], categories: [], gameVersion: null, environment: null, offset: 0, limit: 3 }).then(
    (results) => results.hits,
  );
}

interface PatchNoteEntry {
  id: string;
  title: string;
  version: string;
  type: string;
  date?: string;
  shortText?: string;
  image?: { url: string };
}

export function javaNews(): Promise<PatchNote[]> {
  return simulate(async () => {
    const response = await fetch("https://launchercontent.mojang.com/v2/javaPatchNotes.json");
    if (!response.ok) throw new Error(`Mojang returned ${response.status}`);
    const { entries } = (await response.json()) as { entries: PatchNoteEntry[] };
    const newestFirst = (a: PatchNoteEntry, b: PatchNoteEntry) => (b.date ?? "").localeCompare(a.date ?? "");
    const sorted = [...entries].sort(newestFirst);
    return [sorted.find((entry) => entry.type === "release"), sorted.find((entry) => entry.type === "snapshot")]
      .filter((entry): entry is PatchNoteEntry => entry !== undefined)
      .sort(newestFirst)
      .map((entry) => ({
        id: entry.id,
        title: entry.title,
        version: entry.version,
        kind: entry.type,
        date: entry.date ?? "",
        summary: (entry.shortText ?? "").replace(/\r\n/g, "\n").split("\n\n")[0].trim(),
        imageUrl: entry.image ? `https://launchercontent.mojang.com${entry.image.url}` : null,
      }));
  });
}

export async function dataFolder(): Promise<string> {
  return "~/Library/Application Support/app.wisp.launcher (browser preview)";
}

export async function openFolder(): Promise<void> {
  // Nothing to open from a browser tab.
}

// ─── loaders ──────────────────────────────────────────────────────────────────────────────────────

const META: Partial<Record<Loader, string>> = {
  fabric: "https://meta.fabricmc.net/v2/versions",
  quilt: "https://meta.quiltmc.org/v3/versions",
};

export async function loaderGameVersions(loader: Loader): Promise<string[] | null> {
  const meta = META[loader];
  if (loader === "vanilla") return null;
  // Forge's and NeoForge's metadata can't be read from a browser page (no CORS); the app reads it.
  if (!meta) return [];
  const response = await fetch(`${meta}/game`);
  return response.ok ? ((await response.json()) as { version: string }[]).map((entry) => entry.version) : [];
}

export async function loaderVersions(loader: Loader, gameVersion: string): Promise<LoaderVersion[]> {
  const meta = META[loader];
  if (!meta) return [];
  const response = await fetch(`${meta}/loader/${encodeURIComponent(gameVersion)}`);
  if (!response.ok) return [];
  const entries = (await response.json()) as { loader: { version: string; stable?: boolean } }[];
  const versions = entries.map((entry) => ({
    version: entry.loader.version,
    stable: entry.loader.stable ?? !/beta|alpha|pre|rc/i.test(entry.loader.version),
    recommended: false,
  }));
  const pick = versions.findIndex((version) => version.stable);
  if (versions.length) versions[pick >= 0 ? pick : 0].recommended = true;
  return versions;
}

// ─── instances ────────────────────────────────────────────────────────────────────────────────────

export async function updateInstance(id: string, patch: { name?: string; icon?: string }): Promise<Instance> {
  const instances = listInstances();
  const instance = instances.find((candidate) => candidate.id === id);
  if (!instance) throw new Error("That instance no longer exists.");
  if (patch.name !== undefined) instance.name = patch.name.trim() || instance.name;
  if (patch.icon !== undefined) instance.icon = patch.icon || null;
  writeStorage("wisp.preview.instances", instances);
  return instance;
}

export async function deleteInstance(id: string): Promise<void> {
  writeStorage("wisp.preview.instances", listInstances().filter((instance) => instance.id !== id));
}

// ── Other launchers: made-up ones to look at the screen with (localStorage "wisp.preview.launchers" = "none" for an empty computer) ──

const LAUNCHERS: FoundLauncher[] = [
  ["official", "Minecraft Launcher", [["Minecraft", "26.3", "vanilla", 6, 0]]],
  ["prism", "Prism Launcher", [["Create: Above and Beyond", "1.16.5", "forge", 1, 143], ["Fabulously Optimized", "26.3", "fabric", 3, 61], ["Snapshot tests", "26.4", "vanilla", 0, 0]]],
  ["modrinth", "Modrinth App", [["Cobblemon", "1.21.1", "fabric", 2, 88]]],
  ["curse-forge", "CurseForge", [["All the Mods 10", "1.21.1", "neoforge", 4, 471], ["RLCraft", "1.12.2", "forge", 1, 169]]],
  ["at-launcher", "ATLauncher", []],
].map(([kind, name, setups]) => ({
  id: kind as string,
  kind: kind as string,
  name: name as string,
  folder: `/preview/${kind as string}`,
  icon: null,
  sameAs: null,
  setups: (setups as [string, string, Loader, number, number][]).map(([title, gameVersion, loader, worlds, mods], index) => ({
    id: `/preview/${kind as string}/${title}`,
    name: title,
    gameVersion,
    loader,
    loaderVersion: null,
    icon: null,
    lastPlayed: Date.now() - (index + 1) * 86_400_000 * 3,
    worlds: Array.from({ length: worlds }, (_, world) => ({ folder: `World ${world}`, name: ["Cherry Hills", "Old survival", "Redstone lab", "Skyblock", "With friends", "Test"][world % 6], lastPlayed: Date.now() - (world + 1) * 86_400_000 })),
    mods,
    packs: mods ? 3 : 1,
    screenshots: 12,
    servers: 2,
    settings: true,
  })),
}));

let stopped = false;
export async function findLaunchers(): Promise<{ launchers: FoundLauncher[]; already: Record<string, string> }> {
  await new Promise((resolve) => setTimeout(resolve, 700));
  if (localStorage.getItem("wisp.preview.launchers") === "none") return { launchers: [], already: {} };
  const shared: FoundLauncher = { ...LAUNCHERS[0], id: "lunar", kind: "lunar", name: "Lunar Client", sameAs: "official", setups: [] };
  return { launchers: [LAUNCHERS[0], shared, ...LAUNCHERS.slice(1)], already: { [LAUNCHERS[1].setups[2].id]: "somewhere" } };
}
export async function measureLaunchers(): Promise<Record<string, SetupSizes>> {
  await new Promise((resolve) => setTimeout(resolve, 900));
  return Object.fromEntries(LAUNCHERS.flatMap((launcher) => launcher.setups).map((setup) => [setup.id, { worlds: Object.fromEntries(setup.worlds.map((world) => [world.folder, 310_000_000])), mods: setup.mods * 2_400_000, packs: 90_000_000, screenshots: 14_000_000 }]));
}
export async function importFromLaunchers(wishes: SetupWish[]): Promise<LauncherImportOutcome[]> {
  stopped = false;
  const outcomes: LauncherImportOutcome[] = [];
  for (const [index, wish] of wishes.entries()) {
    const setup = LAUNCHERS.flatMap((launcher) => launcher.setups).find((one) => one.id === wish.setup)!;
    for (let step = 0; step <= 20 && !stopped; step++) {
      window.dispatchEvent(new CustomEvent("wisp-launcher-import", { detail: { setup: wish.setup, index, count: wishes.length, doneBytes: step * 1e8, totalBytes: 2e9 } }));
      await new Promise((resolve) => setTimeout(resolve, 60));
    }
    if (stopped) break;
    const instance = createInstance({ name: wish.name ?? setup.name, gameVersion: setup.gameVersion ?? "26.3", loader: setup.loader, loaderVersion: setup.loader === "vanilla" ? null : "1.0", icon: null } as NewInstance);
    outcomes.push({ setup: wish.setup, instance: await instance, worlds: wish.worlds.length, problems: index === 1 ? ["Old survival is open in Minecraft. Close it, then bring it over."] : [] });
  }
  return outcomes;
}
export async function stopLauncherImport(): Promise<void> {
  stopped = true;
}

export async function needsDesktop(what: string): Promise<never> {
  throw new Error(`${what} needs the desktop app. Run pnpm tauri dev.`);
}

/** What's in an instance: the browser can't read game folders, so only what a test puts in
 * localStorage under "wisp.preview.items" (instance id -> items) shows. */
export async function instanceItems(id: string): Promise<InstanceItem[]> {
  return seeded<InstanceItem>("wisp.preview.items", id);
}

/** Updates for what's in an instance: likewise only what a test puts under "wisp.preview.updates". */
export async function instanceUpdates(id: string): Promise<ItemUpdate[]> {
  return seeded<ItemUpdate>("wisp.preview.updates", id);
}

function seeded<T>(key: string, id: string): T[] {
  try {
    const all = JSON.parse(localStorage.getItem(key) ?? "{}") as Record<string, T[]>;
    return all[id] ?? [];
  } catch {
    return [];
  }
}

// ─── Modrinth projects ────────────────────────────────────────────────────────────────────────────

async function modrinth<T>(path: string): Promise<T> {
  const response = await fetch(`${MODRINTH}${path}`);
  if (!response.ok) throw new Error(`Modrinth returned ${response.status}`);
  return (await response.json()) as T;
}

interface RawProject {
  id: string;
  slug: string;
  title: string;
  description: string;
  body: string;
  project_type: ProjectDetails["projectType"];
  downloads: number;
  followers: number;
  published: string;
  updated: string;
  categories: string[];
  additional_categories?: string[];
  loaders: string[];
  game_versions: string[];
  client_side: string;
  server_side: string;
  license: { id: string; name: string; url: string | null } | null;
  icon_url: string | null;
  color: number | null;
  gallery: { url: string; raw_url?: string; title: string | null; description: string | null; featured: boolean; ordering: number }[];
  source_url: string | null;
  issues_url: string | null;
  wiki_url: string | null;
  discord_url: string | null;
  donation_urls?: { platform: string; url: string }[];
}

export function project(id: string): Promise<ProjectDetails> {
  return simulate(async () => {
    const raw = await modrinth<RawProject>(`/project/${encodeURIComponent(id)}`);
    const members = await modrinth<{ user: { username: string }; role: string }[]>(`/project/${encodeURIComponent(id)}/members`).catch(() => []);
    const links: { label: string; url: string }[] = [];
    const named: [string, string | null][] = [
      ["Source", raw.source_url],
      ["Issues", raw.issues_url],
      ["Wiki", raw.wiki_url],
      ["Discord", raw.discord_url],
    ];
    for (const [label, url] of named) if (url && /^https?:\/\//.test(url)) links.push({ label, url });
    for (const donation of raw.donation_urls ?? []) links.push({ label: `Donate (${donation.platform})`, url: donation.url });
    return {
      id: raw.id,
      slug: raw.slug,
      title: raw.title,
      description: raw.description,
      body: raw.body,
      projectType: raw.project_type,
      downloads: raw.downloads,
      followers: raw.followers,
      published: raw.published,
      updated: raw.updated,
      categories: [...raw.categories, ...(raw.additional_categories ?? [])].filter((category) => !LOADERS.includes(category)),
      loaders: raw.loaders,
      gameVersions: raw.game_versions,
      clientSide: raw.client_side,
      serverSide: raw.server_side,
      license: raw.license,
      iconUrl: raw.icon_url,
      color: raw.color,
      gallery: [...raw.gallery]
        .sort((a, b) => Number(b.featured) - Number(a.featured) || a.ordering - b.ordering)
        .map((image) => ({ url: image.url, rawUrl: image.raw_url ?? image.url, title: image.title, description: image.description, featured: image.featured })),
      links,
      authors: [...members].sort((a, b) => Number(b.role === "Owner") - Number(a.role === "Owner")).map((member) => member.user.username),
    };
  });
}

interface RawVersion {
  id: string;
  project_id: string;
  name: string;
  version_number: string;
  version_type: string;
  loaders: string[];
  game_versions: string[];
  date_published: string;
  downloads: number;
  changelog: string | null;
  files: { url: string; filename: string; primary: boolean; size: number; hashes: { sha1?: string } }[];
  dependencies: { project_id: string | null; version_id: string | null; dependency_type: string }[];
}

export function projectVersions(id: string, loaders: string[], gameVersions: string[]): Promise<ProjectVersion[]> {
  return simulate(async () => {
    const params = new URLSearchParams();
    if (loaders.length) params.set("loaders", JSON.stringify(loaders));
    if (gameVersions.length) params.set("game_versions", JSON.stringify(gameVersions));
    const query = params.toString();
    const raw = await modrinth<RawVersion[]>(`/project/${encodeURIComponent(id)}/version${query ? `?${query}` : ""}`);
    return raw.map((version) => ({
      id: version.id,
      projectId: version.project_id,
      name: version.name,
      versionNumber: version.version_number,
      versionType: version.version_type,
      loaders: version.loaders,
      gameVersions: version.game_versions,
      datePublished: version.date_published,
      downloads: version.downloads,
      changelog: version.changelog ?? "",
      files: version.files.map((file) => ({ url: file.url, filename: file.filename, primary: file.primary, size: file.size, sha1: file.hashes.sha1 ?? null })),
      dependencies: version.dependencies.map((dependency) => ({
        projectId: dependency.project_id,
        versionId: dependency.version_id,
        dependencyType: dependency.dependency_type,
      })),
    }));
  });
}

export async function projects(ids: string[]): Promise<ProjectSummary[]> {
  if (!ids.length) return [];
  const raw = await modrinth<{ id: string; slug: string; title: string; project_type: ProjectSummary["projectType"]; icon_url: string | null }[]>(
    `/projects?ids=${encodeURIComponent(JSON.stringify(ids))}`,
  );
  return raw.map((project) => ({ id: project.id, slug: project.slug, title: project.title, projectType: project.project_type, iconUrl: project.icon_url }));
}

export async function categories(): Promise<Category[]> {
  const raw = await modrinth<{ name: string; project_type: string; header: string; icon: string }[]>("/tag/category");
  return raw.map((category) => ({ name: category.name, projectType: category.project_type, header: category.header, icon: category.icon }));
}

export async function loaderTags(): Promise<LoaderTag[]> {
  const raw = await modrinth<{ name: string; icon: string; supported_project_types: string[] }[]>("/tag/loader");
  return raw.map((tag) => ({ name: tag.name, icon: tag.icon, projectTypes: tag.supported_project_types }));
}

// ── Journal: the preview keeps notes (nothing else happens in a browser) ──

const readJournal = () => [...readStorage<JournalEntry[]>("wisp.preview.journal", []), ...sampleSessions()];

const SAMPLE_VIEWS = import.meta.glob<string>("../assets/{native/views/{birch,coast,mesa,river,snow}.webp,art/world-*.jpg}", { eager: true, import: "default" });
const sampleView = (name: string) => Object.entries(SAMPLE_VIEWS).find(([path]) => path.includes(name))?.[1];
/** An album to look at: `localStorage["wisp.preview.album"] = "on"`. */
const SAMPLE_DAYS: { ago: number; hours: number; world?: string; server?: string; view?: string; note?: string; tally?: Tally; left?: Spot }[] = [
  { ago: 1, hours: 2.23, world: "Cherry Hills", view: "sakura", note: "Finished the bridge. Next: roof for the tower.", left: { dimension: "minecraft:overworld", at: [128, 71, -203] }, tally: { mined: 412, mostMined: "minecraft:cherry_log", travelled: 1830, deaths: 3, mobs: 24, advancements: ["Stone Age", "Sweet Dreams"] } },
  { ago: 3, hours: 1.1, world: "Frostpeak", view: "frostpeak", left: { dimension: "minecraft:overworld", at: [-840, 122, 51] }, tally: { mined: 96, mostMined: "minecraft:snow_block", travelled: 5210, deaths: 0, mobs: 3 } },
  { ago: 5, hours: 3.4, server: "play.lanternside.net" },
  { ago: 8, hours: 0.7, world: "Cherry Hills", view: "river", left: { dimension: "minecraft:the_nether", at: [16, 64, -25] }, tally: { mined: 1204, mostMined: "minecraft:netherrack", travelled: 940, deaths: 1, mobs: 41, advancements: ["We Need to Go Deeper"] } },
  { ago: 12, hours: 4.2, world: "Treehouse", view: "treehouse", note: "Found a village past the birch forest." },
  { ago: 14, hours: 1.6, world: "Cherry Hills", view: "birch" },
  { ago: 17, hours: 0.9, world: "Red Mesa", view: "mesa" },
  { ago: 21, hours: 2.8, world: "Cherry Hills", view: "coast" },
  { ago: 26, hours: 1.2, world: "Long Winter", view: "snow" },
  { ago: 31, hours: 2, world: "Untitled" },
];

function sampleSessions(): JournalEntry[] {
  if (localStorage.getItem("wisp.preview.album") !== "on") return [];
  const evening = new Date().setHours(22, 40, 0, 0);
  return SAMPLE_DAYS.flatMap((day, index) => {
    const at = evening - day.ago * 86_400_000;
    const about = { instanceId: "sample", world: day.world ?? null };
    const session: JournalEntry = {
      id: `sample-${index}`,
      at,
      ...about,
      event: { kind: "session", startedAt: at - day.hours * 3_600_000, endedAt: at, crashed: false, worlds: day.world ? [day.world] : [], newWorlds: [], screenshots: [], servers: day.server ? [day.server] : [], device: "This computer", label: "Fabric 26.3", tally: day.tally, leftAt: day.left },
    };
    return day.note ? [session, { id: `sample-note-${index}`, at: at + 1000, ...about, event: { kind: "note" as const, text: day.note, session: session.id } }] : [session];
  });
}

export const albumPictures = async (): Promise<Record<string, AlbumPictures>> =>
  localStorage.getItem("wisp.preview.album") !== "on" ? {} : Object.fromEntries(SAMPLE_DAYS.flatMap((day, index) => (day.view ? [[`sample-${index}`, { spot: sampleView(day.view), home: day.world === "Cherry Hills" ? sampleView(day.view) : undefined }]] : [])));

export async function journal(query: JournalQuery): Promise<JournalEntry[]> {
  return simulate(async () =>
    readJournal()
      .filter((entry) => !query.instanceId || entry.instanceId === query.instanceId)
      .filter((entry) => !query.world || entry.world === query.world)
      .filter((entry) => !query.kinds?.length || query.kinds.includes(entry.event.kind))
      .filter((entry) => !query.before || entry.at < query.before)
      .sort((a, b) => b.at - a.at)
      .slice(0, query.limit ?? undefined),
  );
}

export async function addNote(instanceId: string | null, world: string | null, text: string): Promise<JournalEntry> {
  const trimmed = text.trim().slice(0, 2000);
  if (!trimmed) throw new Error("a note can't be empty");
  const entry: JournalEntry = { id: `${Date.now().toString(16)}${Math.random().toString(16).slice(2, 10)}`, at: Date.now(), instanceId, world, event: { kind: "note", text: trimmed } };
  writeStorage("wisp.preview.journal", [...readStorage<JournalEntry[]>("wisp.preview.journal", []), entry]);
  return entry;
}

export async function editNote(id: string, text: string): Promise<void> {
  writeStorage(
    "wisp.preview.journal",
    readJournal().map((entry) => (entry.id === id && entry.event.kind === "note" ? { ...entry, event: { ...entry.event, text: text.trim() } } : entry)),
  );
}

export async function deleteNote(id: string): Promise<void> {
  writeStorage("wisp.preview.journal", readJournal().filter((entry) => entry.id !== id));
}

// ── Skins: kept in local storage as data URLs ──

const readSkins = () => readStorage<SkinLibrary>("wisp.preview.skins", { skins: [], active: null });

function loadPicture(dataUrl: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const picture = new Image();
    picture.onload = () => resolve(picture);
    picture.onerror = () => reject(new Error("that isn't a Minecraft skin: it isn't a PNG picture"));
    picture.src = dataUrl;
  });
}

/** Mirrors skins::guess_model: slim skins leave the strip beside each arm see-through. */
function guessModel(picture: HTMLImageElement): SkinModel {
  const canvas = document.createElement("canvas");
  canvas.width = 64;
  canvas.height = 64;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context || picture.height !== 64) return "classic";
  context.drawImage(picture, 0, 0);
  const strips: [number, number, number, number][] = [[50, 16, 2, 4], [54, 20, 2, 12], [42, 48, 2, 4], [46, 52, 2, 12]];
  return strips.some(([x, y, w, h]) => {
    const data = context.getImageData(x, y, w, h).data;
    for (let index = 3; index < data.length; index += 4) if (data[index] !== 255) return true;
    return false;
  })
    ? "slim"
    : "classic";
}

const asDataUrl = (png: string) => (png.startsWith("data:") ? png : `data:image/png;base64,${png}`);

export async function skins(): Promise<SkinLibrary> {
  return simulate(async () => readSkins());
}

export async function addSkin(name: string, model: SkinModel | null, png: string, source: string | null): Promise<Skin> {
  const dataUrl = asDataUrl(png);
  const picture = await loadPicture(dataUrl);
  if (picture.width !== 64 || (picture.height !== 64 && picture.height !== 32)) {
    throw new Error(`that isn't a Minecraft skin: it's ${picture.width}×${picture.height} pixels; skins are 64×64`);
  }
  const now = Date.now();
  const skin: Skin = { id: `${now.toString(16)}${Math.random().toString(16).slice(2, 10)}`, name: name.trim().slice(0, 48) || "Untitled skin", model: model ?? guessModel(picture), added: now, updated: now, source };
  writeStorage(`wisp.preview.skin.${skin.id}`, null);
  try {
    localStorage.setItem(`wisp.preview.skin.${skin.id}`, dataUrl);
  } catch {
    throw new Error("The browser preview ran out of storage for skins.");
  }
  const library = readSkins();
  writeStorage("wisp.preview.skins", { ...library, skins: [skin, ...library.skins], active: library.active ?? skin.id });
  return skin;
}

export async function updateSkin(id: string, patch: { name?: string; model?: SkinModel; png?: string }): Promise<Skin> {
  const library = readSkins();
  const found = library.skins.find((skin) => skin.id === id);
  if (!found) throw new Error("that skin is gone");
  if (patch.png) localStorage.setItem(`wisp.preview.skin.${id}`, asDataUrl(patch.png));
  const updated: Skin = { ...found, name: patch.name?.trim().slice(0, 48) || found.name, model: patch.model ?? found.model, updated: Date.now() };
  writeStorage("wisp.preview.skins", { ...library, skins: library.skins.map((skin) => (skin.id === id ? updated : skin)) });
  return updated;
}

export async function deleteSkin(id: string): Promise<void> {
  const library = readSkins();
  writeStorage("wisp.preview.skins", { ...library, skins: library.skins.filter((skin) => skin.id !== id), active: library.active === id ? null : library.active });
  try {
    localStorage.removeItem(`wisp.preview.skin.${id}`);
  } catch {
    // Nothing to clean up.
  }
}

export async function addCosmetic(name: string, png: string): Promise<Cosmetic> {
  const now = Date.now();
  const cosmetic: Cosmetic = { id: `cosmetic-${now.toString(16)}`, name: name.trim().slice(0, 48) || "Untitled cosmetic", added: now };
  localStorage.setItem(`wisp.preview.cosmetic.${cosmetic.id}`, asDataUrl(png));
  const library = readSkins();
  writeStorage("wisp.preview.skins", { ...library, cosmetics: [...(library.cosmetics ?? []), cosmetic] });
  return cosmetic;
}

export async function cosmeticDataUrl(id: string): Promise<string> {
  const stored = localStorage.getItem(`wisp.preview.cosmetic.${id}`);
  if (!stored) throw new Error("That cosmetic is gone.");
  return stored;
}

export async function renameCosmetic(id: string, name: string): Promise<void> {
  const library = readSkins();
  writeStorage("wisp.preview.skins", { ...library, cosmetics: (library.cosmetics ?? []).map((cosmetic) => (cosmetic.id === id ? { ...cosmetic, name: name.trim().slice(0, 48) || cosmetic.name } : cosmetic)) });
}

export async function deleteCosmetic(id: string): Promise<void> {
  const library = readSkins();
  writeStorage("wisp.preview.skins", { ...library, cosmetics: (library.cosmetics ?? []).filter((cosmetic) => cosmetic.id !== id), wornCosmetic: library.wornCosmetic === id ? null : library.wornCosmetic });
  localStorage.removeItem(`wisp.preview.cosmetic.${id}`);
}

export async function wearCosmetic(id: string | null): Promise<void> {
  const library = readSkins();
  writeStorage("wisp.preview.skins", { ...library, wornCosmetic: id });
}

export async function skinLayers(id: string): Promise<SkinLayerData[] | null> {
  return readStorage<SkinLayerData[] | null>(`wisp.preview.skinLayers.${id}`, null);
}

export async function setSkinLayers(id: string, layers: SkinLayerData[]): Promise<void> {
  writeStorage(`wisp.preview.skinLayers.${id}`, layers.length > 0 ? layers : null);
}

export async function skinDataUrl(id: string): Promise<string> {
  const stored = localStorage.getItem(`wisp.preview.skin.${id}`);
  if (!stored) throw new Error("that skin is gone");
  return stored;
}

export async function setActiveSkin(id: string | null): Promise<void> {
  writeStorage("wisp.preview.skins", { ...readSkins(), active: id });
}

/** A tester build's code, made up (the preview has no real one). */
export async function testerCode(): Promise<string | null> {
  return import.meta.env.VITE_WISP_TESTER === "1" ? "WISP-7KQ2-M4XD-9FHT-B3NC-0WRE-5JVA" : null;
}

/** Acts out switching to tester builds: a check, a download, then the restart. A code ending in 0000 is turned away. */
export async function joinTesterBuilds(code: string, onProgress: (done: number, total: number | null) => void): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 700));
  if (code.replace(/[^0-9a-z]/gi, "").endsWith("0000")) throw new Error("That tester code doesn't work any more. Ask for the current one.");
  const total = 24_000_000;
  for (let done = 0; done <= total; done += 1_500_000) {
    onProgress(done, total);
    await new Promise((resolve) => setTimeout(resolve, 120));
  }
}

/** Memory as the desktop app works it out (instances.rs), with made-up mod counts: modpacks 214, other modded 12. */
export async function instanceMemory(id: string): Promise<InstanceMemory> {
  const settings = await getSettings();
  const instance = listInstances().find((item) => item.id === id);
  const mods = instance?.modpack ? 214 : instance && instance.loader !== "vanilla" ? 12 : 0;
  const systemMb = 16384;
  const wanted = mods >= 250 ? 10240 : mods >= 150 ? 8192 : mods >= 60 ? 6144 : 0;
  const automaticMb = Math.max(settings.memoryMb, Math.min(wanted, Math.floor((systemMb * 0.6) / 512) * 512));
  const own = instance?.memoryMb ?? null;
  return { mb: own ?? automaticMb, own: own !== null, settingMb: settings.memoryMb, automaticMb, mods, systemMb };
}

export async function setInstanceMemory(id: string, memoryMb: number | null): Promise<Instance> {
  const instances = listInstances();
  const instance = instances.find((item) => item.id === id);
  if (!instance) throw new Error("That instance no longer exists.");
  instance.memoryMb = memoryMb;
  writeStorage("wisp.preview.instances", instances);
  return instance;
}

// ── Hosting ──
// Add ?hosting=running, ?hosting=stopped, ?hosting=preparing or ?hosting=crashed to the URL to see
// a hosted server in that state. Without it there are none, as on a computer that hasn't hosted.
// &address=1 gives it a playit address, &aside=1 a mod Wisp set aside, and &playit=built-in (or
// linked) shows the tester builds' own playit instead of the guide public builds show (forgotten:
// linked, but playit.gg no longer knows the computer).
const hostingState = new URLSearchParams(window.location.search).get("hosting");
const previewParams = new URLSearchParams(window.location.search);
let previewAddress: string | undefined = previewParams.get("address") === "1" ? "salmon-crop.gl.joinmc.link" : undefined;

// A friend's server we moderate (&moderating=1): Juniper's, where we're a Moderator.
let previewModView: ModView = {
  name: "Juniper's Survival",
  state: "running",
  players: ["Juniper", "Steve", "griefer_42"],
  maxPlayers: 12,
  role: "Moderator",
  powers: ["kick", "ban", "whitelist", "teleport"],
  whitelist: ["Juniper", "Steve", "griefer_42", "Alex", ".Mr_Fox"],
  phones: true,
  banned: [],
  console: [],
};
export const moderatedServers = () =>
  simulate(() =>
    Promise.resolve<ModeratedServer[]>(
      previewParams.has("moderating") ? [{ host: "npub1juniper", hostName: "Juniper", hostOn: previewParams.get("moderating") === "1", serverId: "survival", serverName: "Juniper's Survival", role: "Moderator", powers: previewModView.powers, since: Date.now() - 86_400_000 }] : [],
    ),
  );
export const moderateServer = (action: ModAction) =>
  simulate(async () => {
    await new Promise((resolve) => window.setTimeout(resolve, 600));
    if (previewParams.get("moderating") === "off") throw "Juniper isn't on Wisp right now.";
    const view = previewModView;
    switch (action.kind) {
      case "kick":
        previewModView = { ...view, players: view.players.filter((name) => name !== action.name) };
        break;
      case "ban":
        previewModView = { ...view, players: view.players.filter((name) => name !== action.name), banned: [...view.banned, action.name] };
        break;
      case "pardon":
        previewModView = { ...view, banned: view.banned.filter((name) => name !== action.name) };
        break;
      case "whitelist":
        previewModView = { ...view, whitelist: action.add ? [...view.whitelist, action.name] : view.whitelist.filter((name) => name !== action.name) };
        break;
      default:
        break;
    }
    return previewModView;
  });

// Simple Voice Chat on the preview server (&voice=1), set up in one click.
let previewVoice: HostedView["voice"] = undefined;
let previewVoiceAsked = false;
export const setUpVoiceChat = (id: string) =>
  simulate(async () => {
    await new Promise((resolve) => window.setTimeout(resolve, 900));
    previewVoice = { port: 24454, tunnel: "preview-voice", address: "salmon-crop.ply.gg:41234" };
    previewVoiceAsked = true;
    return rolesChanged(id).then((changed) => changed.server);
  });
export const dismissVoiceChat = (id: string) =>
  simulate(() => {
    previewVoiceAsked = true;
    return rolesChanged(id).then((changed) => changed.server);
  });

// Mods kept away from files (&fencelink shows a linked folder it can't use).
let previewFence: FenceView = { works: true, on: true, links: previewParams.has("fencelink") ? ["/Users/you/Dropbox/Minecraft worlds"] : [] };
export const fence = () => simulate(() => Promise.resolve(previewFence));
export const setFence = (on: boolean) => simulate(() => Promise.resolve((previewFence = { ...previewFence, on })));
export const letFenceLink = (folder: string) => simulate(() => Promise.resolve((previewFence = { ...previewFence, links: previewFence.links.filter((link) => link !== folder) })));

// Phones on the preview server: &phones=on, &phones=here (this network only), &phones=mods (mods
// in the way), &phones=no (a kind of server that can't).
const phonesMode = previewParams.get("phones");
let previewPhones = phonesMode === "on" || phonesMode === "here";
export const checkPhones = () =>
  simulate(async () => {
    await new Promise((resolve) => window.setTimeout(resolve, 500));
    return phonesMode === "mods" ? ["Cobblemon", "Create", "Farmer's Delight", "Waystones"] : [];
  });
export const setPhones = (id: string, on: boolean) =>
  simulate(async () => {
    await new Promise((resolve) => window.setTimeout(resolve, 1400));
    previewPhones = on;
    return rolesChanged(id).then((changed) => changed.server);
  });
const PHONE_CODE: PhoneCode = { size: 37, path: "M0 0h7v1h-7zM8 0h1v1h-1zM10 0h3v1h-3zM15 0h1v1h-1zM17 0h3v1h-3zM21 0h6v1h-6zM28 0h1v1h-1zM30 0h7v1h-7zM0 1h1v1h-1zM6 1h1v1h-1zM8 1h1v1h-1zM10 1h1v1h-1zM12 1h1v1h-1zM15 1h2v1h-2zM20 1h2v1h-2zM24 1h2v1h-2zM28 1h1v1h-1zM30 1h1v1h-1zM36 1h1v1h-1zM0 2h1v1h-1zM2 2h3v1h-3zM6 2h1v1h-1zM8 2h3v1h-3zM12 2h2v1h-2zM15 2h1v1h-1zM20 2h2v1h-2zM23 2h3v1h-3zM27 2h2v1h-2zM30 2h1v1h-1zM32 2h3v1h-3zM36 2h1v1h-1zM0 3h1v1h-1zM2 3h3v1h-3zM6 3h1v1h-1zM11 3h1v1h-1zM17 3h1v1h-1zM19 3h3v1h-3zM27 3h2v1h-2zM30 3h1v1h-1zM32 3h3v1h-3zM36 3h1v1h-1zM0 4h1v1h-1zM2 4h3v1h-3zM6 4h1v1h-1zM8 4h2v1h-2zM12 4h4v1h-4zM17 4h1v1h-1zM19 4h1v1h-1zM23 4h1v1h-1zM25 4h2v1h-2zM28 4h1v1h-1zM30 4h1v1h-1zM32 4h3v1h-3zM36 4h1v1h-1zM0 5h1v1h-1zM6 5h1v1h-1zM9 5h1v1h-1zM12 5h2v1h-2zM17 5h2v1h-2zM21 5h1v1h-1zM23 5h4v1h-4zM28 5h1v1h-1zM30 5h1v1h-1zM36 5h1v1h-1zM0 6h7v1h-7zM8 6h1v1h-1zM10 6h1v1h-1zM12 6h1v1h-1zM14 6h1v1h-1zM16 6h1v1h-1zM18 6h1v1h-1zM20 6h1v1h-1zM22 6h1v1h-1zM24 6h1v1h-1zM26 6h1v1h-1zM28 6h1v1h-1zM30 6h7v1h-7zM10 7h3v1h-3zM15 7h1v1h-1zM20 7h2v1h-2zM25 7h2v1h-2zM28 7h1v1h-1zM0 8h1v1h-1zM3 8h7v1h-7zM12 8h2v1h-2zM15 8h2v1h-2zM18 8h4v1h-4zM23 8h1v1h-1zM26 8h2v1h-2zM29 8h1v1h-1zM32 8h1v1h-1zM34 8h3v1h-3zM0 9h1v1h-1zM2 9h2v1h-2zM8 9h1v1h-1zM10 9h1v1h-1zM13 9h1v1h-1zM20 9h1v1h-1zM22 9h3v1h-3zM26 9h2v1h-2zM29 9h1v1h-1zM31 9h3v1h-3zM0 10h1v1h-1zM3 10h6v1h-6zM10 10h1v1h-1zM12 10h2v1h-2zM21 10h3v1h-3zM27 10h1v1h-1zM30 10h1v1h-1zM33 10h2v1h-2zM36 10h1v1h-1zM1 11h1v1h-1zM3 11h1v1h-1zM5 11h1v1h-1zM11 11h2v1h-2zM14 11h2v1h-2zM17 11h2v1h-2zM24 11h1v1h-1zM26 11h1v1h-1zM29 11h4v1h-4zM34 11h1v1h-1zM36 11h1v1h-1zM1 12h1v1h-1zM4 12h1v1h-1zM6 12h3v1h-3zM12 12h3v1h-3zM16 12h1v1h-1zM19 12h1v1h-1zM23 12h2v1h-2zM28 12h3v1h-3zM33 12h1v1h-1zM35 12h1v1h-1zM2 13h2v1h-2zM5 13h1v1h-1zM7 13h5v1h-5zM13 13h6v1h-6zM22 13h2v1h-2zM25 13h1v1h-1zM27 13h3v1h-3zM32 13h3v1h-3zM2 14h1v1h-1zM4 14h3v1h-3zM8 14h2v1h-2zM11 14h1v1h-1zM14 14h2v1h-2zM17 14h1v1h-1zM19 14h1v1h-1zM21 14h2v1h-2zM26 14h2v1h-2zM29 14h5v1h-5zM35 14h2v1h-2zM2 15h1v1h-1zM8 15h1v1h-1zM10 15h1v1h-1zM12 15h1v1h-1zM16 15h3v1h-3zM20 15h1v1h-1zM24 15h1v1h-1zM28 15h1v1h-1zM30 15h6v1h-6zM0 16h1v1h-1zM2 16h2v1h-2zM5 16h2v1h-2zM9 16h1v1h-1zM12 16h1v1h-1zM14 16h4v1h-4zM20 16h2v1h-2zM23 16h1v1h-1zM25 16h1v1h-1zM27 16h1v1h-1zM30 16h1v1h-1zM33 16h2v1h-2zM0 17h1v1h-1zM2 17h4v1h-4zM7 17h2v1h-2zM10 17h1v1h-1zM13 17h2v1h-2zM16 17h1v1h-1zM18 17h1v1h-1zM20 17h1v1h-1zM24 17h2v1h-2zM27 17h1v1h-1zM33 17h1v1h-1zM35 17h1v1h-1zM0 18h1v1h-1zM6 18h1v1h-1zM8 18h1v1h-1zM10 18h1v1h-1zM13 18h3v1h-3zM17 18h2v1h-2zM20 18h1v1h-1zM22 18h2v1h-2zM25 18h5v1h-5zM31 18h2v1h-2zM34 18h1v1h-1zM36 18h1v1h-1zM1 19h3v1h-3zM7 19h1v1h-1zM9 19h1v1h-1zM11 19h2v1h-2zM14 19h1v1h-1zM24 19h3v1h-3zM31 19h3v1h-3zM35 19h2v1h-2zM0 20h3v1h-3zM5 20h2v1h-2zM8 20h1v1h-1zM11 20h2v1h-2zM14 20h4v1h-4zM20 20h1v1h-1zM24 20h1v1h-1zM26 20h3v1h-3zM30 20h4v1h-4zM35 20h1v1h-1zM0 21h1v1h-1zM2 21h1v1h-1zM7 21h6v1h-6zM15 21h1v1h-1zM18 21h1v1h-1zM21 21h1v1h-1zM23 21h1v1h-1zM27 21h1v1h-1zM31 21h4v1h-4zM0 22h2v1h-2zM4 22h1v1h-1zM6 22h2v1h-2zM11 22h2v1h-2zM15 22h4v1h-4zM22 22h4v1h-4zM27 22h2v1h-2zM30 22h3v1h-3zM36 22h1v1h-1zM2 23h1v1h-1zM4 23h1v1h-1zM7 23h2v1h-2zM13 23h1v1h-1zM15 23h3v1h-3zM20 23h3v1h-3zM26 23h2v1h-2zM30 23h1v1h-1zM33 23h2v1h-2zM36 23h1v1h-1zM0 24h1v1h-1zM2 24h2v1h-2zM5 24h2v1h-2zM13 24h1v1h-1zM15 24h4v1h-4zM21 24h1v1h-1zM26 24h1v1h-1zM30 24h1v1h-1zM33 24h1v1h-1zM0 25h1v1h-1zM3 25h1v1h-1zM7 25h1v1h-1zM9 25h2v1h-2zM13 25h2v1h-2zM16 25h1v1h-1zM19 25h2v1h-2zM23 25h3v1h-3zM27 25h2v1h-2zM32 25h1v1h-1zM0 26h7v1h-7zM9 26h2v1h-2zM12 26h1v1h-1zM14 26h1v1h-1zM16 26h1v1h-1zM19 26h2v1h-2zM25 26h5v1h-5zM32 26h1v1h-1zM35 26h2v1h-2zM0 27h1v1h-1zM2 27h4v1h-4zM8 27h3v1h-3zM12 27h1v1h-1zM14 27h2v1h-2zM20 27h1v1h-1zM22 27h1v1h-1zM24 27h1v1h-1zM26 27h2v1h-2zM29 27h1v1h-1zM31 27h1v1h-1zM33 27h3v1h-3zM0 28h1v1h-1zM2 28h3v1h-3zM6 28h2v1h-2zM11 28h2v1h-2zM16 28h1v1h-1zM22 28h1v1h-1zM24 28h2v1h-2zM28 28h5v1h-5zM34 28h3v1h-3zM8 29h1v1h-1zM10 29h1v1h-1zM13 29h3v1h-3zM19 29h1v1h-1zM22 29h1v1h-1zM25 29h1v1h-1zM27 29h2v1h-2zM32 29h1v1h-1zM34 29h2v1h-2zM0 30h7v1h-7zM8 30h1v1h-1zM14 30h3v1h-3zM19 30h6v1h-6zM26 30h1v1h-1zM28 30h1v1h-1zM30 30h1v1h-1zM32 30h1v1h-1zM36 30h1v1h-1zM0 31h1v1h-1zM6 31h1v1h-1zM8 31h1v1h-1zM10 31h1v1h-1zM12 31h1v1h-1zM14 31h1v1h-1zM16 31h3v1h-3zM20 31h1v1h-1zM22 31h5v1h-5zM28 31h1v1h-1zM32 31h2v1h-2zM36 31h1v1h-1zM0 32h1v1h-1zM2 32h3v1h-3zM6 32h1v1h-1zM8 32h1v1h-1zM11 32h1v1h-1zM13 32h1v1h-1zM19 32h1v1h-1zM21 32h2v1h-2zM27 32h6v1h-6zM35 32h1v1h-1zM0 33h1v1h-1zM2 33h3v1h-3zM6 33h1v1h-1zM8 33h2v1h-2zM12 33h1v1h-1zM14 33h1v1h-1zM16 33h1v1h-1zM18 33h1v1h-1zM23 33h2v1h-2zM27 33h1v1h-1zM30 33h1v1h-1zM34 33h1v1h-1zM36 33h1v1h-1zM0 34h1v1h-1zM2 34h3v1h-3zM6 34h1v1h-1zM10 34h3v1h-3zM14 34h3v1h-3zM19 34h5v1h-5zM28 34h2v1h-2zM31 34h4v1h-4zM36 34h1v1h-1zM0 35h1v1h-1zM6 35h1v1h-1zM9 35h4v1h-4zM16 35h2v1h-2zM19 35h2v1h-2zM23 35h2v1h-2zM26 35h1v1h-1zM32 35h5v1h-5zM0 36h7v1h-7zM8 36h1v1h-1zM11 36h1v1h-1zM13 36h1v1h-1zM15 36h1v1h-1zM23 36h1v1h-1zM27 36h3v1h-3zM31 36h3v1h-3zM36 36h1v1h-1z" };
/** A real code, for "minecraft://?addExternalServer=Preview|salmon-crop.tun.ply.gg:19132". */
export const phoneCode = () => simulate(() => Promise.resolve({ play: PHONE_CODE, add: PHONE_CODE }));

// The phone app (&phone=1 shows one linked).
let linkedPhones: LinkedPhone[] = previewParams.has("phone") ? [{ id: "a1", name: "My iPhone", model: "iPhone 17 Pro", linkedAt: Date.now() - 86_400_000, lastSeen: Date.now() - 240_000, here: false, direct: false }] : [];
export const companion = () => simulate(() => Promise.resolve<CompanionView>({ available: true, phones: linkedPhones }));
export const companionCode = () => simulate(() => Promise.resolve<CompanionCode>({ ...PHONE_CODE, link: "wisp://link/preview", worksUntil: Date.now() + 600_000 }));
export const unlinkCompanion = (id: string) => {
  linkedPhones = linkedPhones.filter((phone) => phone.id !== id);
  return companion();
};

// Roles on the preview server: Preview_Player is a Moderator (&software=paper shows LuckPerms).
let previewRoles: ServerRoles = {
  roles: [
    { id: "admin", name: "Admin", powers: ["operator", "wisp-console", "wisp-power"] },
    { id: "moderator", name: "Moderator", powers: ["kick", "ban", "whitelist", "teleport"] },
    { id: "builder", name: "Builder", powers: ["game-mode", "teleport", "time-weather"] },
  ],
  members: [{ name: "Preview_Player", role: "moderator" }],
};
const rolesChanged = (id: string): Promise<RolesChanged> => {
  const server = hostedPreview();
  return server && server.id === id ? Promise.resolve({ server, added: [], restart: false }) : Promise.reject(new Error("That server no longer exists."));
};
export const setServerMember = (id: string, name: string, role: string | null, friend: string | null) =>
  simulate(() => {
    const had = previewRoles.members.find((member) => member.name.toLowerCase() === name.toLowerCase());
    const members = previewRoles.members.filter((member) => member.name.toLowerCase() !== name.toLowerCase());
    if (role) members.push({ name, role, friend: friend ?? had?.friend });
    previewRoles = { ...previewRoles, members };
    return rolesChanged(id);
  });
export const setServerRoles = (id: string, sent: { id?: string; name: string; powers: RolePower[] }[]) =>
  simulate(() => {
    const roles = sent.map((role, index) => ({ id: role.id ?? `${role.name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}-${index}`, name: role.name, powers: role.powers }));
    previewRoles = { roles, members: previewRoles.members.filter((member) => roles.some((role) => role.id === member.role)) };
    return rolesChanged(id);
  });

function hostedPreview(): HostedView | null {
  const state = hostingState;
  if (state !== "running" && state !== "stopped" && state !== "preparing" && state !== "crashed") return null;
  const now = Date.now();
  return {
    id: "preview-server",
    name: "Preview server",
    gameVersion: "26.3",
    loader: "fabric",
    loaderVersion: "0.20.1",
    created: now - 86_400_000,
    lastStarted: now - 3_600_000,
    eula: true,
    friendsJoin: true,
    invited: [],
    openPort: false,
    backups: true,
    state,
    progress: state === "preparing" ? { phase: "downloading", doneBytes: 31_000_000, totalBytes: 62_000_000, doneFiles: 0, totalFiles: 1 } : null,
    players: state === "running" ? ["Preview_Player"] : [],
    maxPlayers: 10,
    port: 25565,
    lanAddress: "192.168.1.20:25565",
    publicAddress: null,
    startedAt: state === "running" ? now - 1_800_000 : null,
    readyAt: state === "running" ? now - 1_780_000 : null,
    exit: state === "crashed" ? { code: 1, crashed: true, reason: null } : null,
    failure: state === "crashed" ? "The server stopped unexpectedly. Its console shows the last thing it said." : null,
    effectiveMemoryMb: 4096,
    automaticMemory: true,
    pickedMemoryMb: 4096,
    modCount: 12,
    motd: "Preview server",
    onlineMode: false,
    whitelist: true,
    worldExists: state !== "preparing",
    instanceName: null,
    accounts: "wisp",
    friendsIn: [],
    reach: null,
    address: previewAddress,
    // &tunnelport=25570 shows playit's tunnel pointing at another port, as Wisp moves it back.
    tunnel: previewAddress && (playitMode === "linked" || playitMode === "built-in") ? "preview-tunnel" : undefined,
    addressWentTo: !previewAddress && previewParams.has("given") ? "Survival with friends" : undefined,
    tunnelPort: previewAddress && (playitMode === "linked" || playitMode === "built-in") ? Number(previewParams.get("tunnelport") ?? 25565) : null,
    // &stuck shows an address playit turned down, &full a playit account with no room for one.
    addressAsking: false,
    addressProblem: !previewAddress && previewParams.has("full")
      ? "All 4 addresses on your playit account are in use: Wisp Survival, Old world, Wisp Playit test and Paper test. Remove one you don't need, and this server gets its address by itself."
      : !previewAddress && previewParams.has("stuck")
        ? "playit.gg didn't answer (it took too long to answer). Check the internet connection and try again."
        : null,
    accountFull: !previewAddress && previewParams.has("full"),
    addressRetryAt: !previewAddress && (previewParams.has("full") || previewParams.has("stuck")) ? Math.ceil(Date.now() / 10_000) * 10_000 : null,
    // &lost shows an address that stopped working while Wisp gets another.
    lostAddress: !previewAddress && previewParams.has("lost") ? "paper-lantern.tun.ply.gg" : undefined,
    playitOff: previewPrivate || undefined,
    code: "WISP-7K2M-9QXA-4F2P",
    roles: previewRoles,
    voiceChat: previewParams.get("voice") === "1",
    voice: previewVoice,
    voiceAsked: previewVoiceAsked,
    phonePlay: previewPhones
      ? {
          host: phonesMode === "here" ? null : "salmon-crop.tun.ply.gg",
          port: 19132,
          lanHost: "192.168.1.20",
          lanPort: 19132,
          state: state === "running" ? (phonesMode === "on" || phonesMode === "here" ? "ready" : "restart") : "stopped",
          problem: null,
          // &knock shows two phone players the whitelist turned away.
          knocks: previewParams.has("knock") ? [".Mr_Fox", ".SkyBuilder77"].filter((name) => !previewLists.whitelist.some((entry) => entry.name === name)) : [],
        }
      : null,
    phonesCannot: phonesMode === "no" ? "A plain Vanilla server can't take phones. A Paper server plays the same and can." : null,
    // &phones=version shows a Fabric server on a version Geyser isn't on.
    phonesNeed:
      phonesMode === "version"
        ? "Phones can join Paper servers on Minecraft 1.20.5 to 26.3 for now, and this one is 26.4.1. Geyser, which lets them in, isn't on it yet: this works once it is."
        : previewParams.get("software") === "paper"
          ? "Minecraft on phones, tablets and Windows, whatever version they're on. Wisp adds what lets them in and keeps it up to date. Consoles mostly can't."
          : "Minecraft on phones, tablets and Windows. On Fabric servers this works on Minecraft 26.3 for now, with mods that add no blocks or items. Consoles mostly can't.",
    phonesFit: phonesMode !== "version",
    software: previewParams.get("software") === "paper" ? "paper" : undefined,
    setAside: previewParams.get("aside") === "1" ? [{ file: "xaeros-minimap-25.2.jar", name: "Xaero's Minimap", sha1: "0".repeat(40), at: now - 600_000 }] : [],
  };
}

export const serverContent = () =>
  simulate(() =>
    Promise.resolve({
      kind: previewParams.get("software") ? ("plugins" as const) : ("mods" as const),
      items: [
        { file: "LuckPerms-Bukkit-5.5.71.jar", name: "LuckPerms", version: "5.5.71", enabled: true, projectId: "Vebnzrzj", fromInstance: false },
        { file: "EssentialsX-2.21.0.jar", name: "Essentials", version: "2.21.0", enabled: false, projectId: null, fromInstance: false },
        ...(previewParams.get("software") ? [] : [{ file: "sodium-fabric-0.6.jar", name: "Sodium", version: "0.6.13", enabled: true, projectId: "AANobbMI", fromInstance: true }]),
      ],
      instanceName: previewParams.get("software") ? null : "Cozy Isles",
      instanceId: previewParams.get("software") ? null : "cozy-isles",
    }),
  );
export const setUpServerAddress = (id: string) =>
  simulate(async () => {
    await new Promise((resolve) => window.setTimeout(resolve, 900));
    previewAddress = "salmon-crop.gl.joinmc.link";
    const server = hostedPreview();
    return server && server.id === id ? server : Promise.reject(new Error("That server no longer exists."));
  });
export const checkServerAddress = () =>
  simulate(async () => {
    await new Promise((resolve) => window.setTimeout(resolve, 700));
    return hostingState === "running" ? { reachable: true, hint: null } : { reachable: false, hint: "Start the server, then check again: the address only answers while it runs." };
  });
const playitMode = previewParams.get("playit");
let playitLinked = playitMode === "linked" || playitMode === "forgotten";
export const playit = () =>
  simulate(() =>
    Promise.resolve({
      builtIn: playitMode === "built-in" || playitLinked,
      linked: playitLinked,
      linking: null,
      running: playitLinked && hostingState === "running",
      connected: playitLinked && hostingState === "running",
      problem:
        playitMode === "forgotten"
          ? "playit.gg doesn't know this computer any more: it was removed there, or the guest account it was linked with ended. Link it again (signing in to playit keeps it)."
          : null,
      guest: playitLinked && previewParams.has("guest"),
      unverified: false,
      overLimit: playitLinked && previewParams.has("overlimit"),
      name: playitLinked ? "Wisp Mac a1b2" : null,
      retryAt: null,
      notice: null,
    }),
  );
let previewPrivate = false;
export const leaveServerPrivate = (id: string) => {
  previewPrivate = true;
  previewAddress = undefined;
  return hostedServer(id);
};
let previewTunnels: PlayitTunnel[] = [
  { id: "t1", name: "Wisp Survival", address: "salmon-crop.tun.ply.gg", kind: "minecraft", here: true, computer: "Wisp Mac a1b2", server: "Survival with friends" },
  { id: "t2", name: "Old world", address: "paper-lantern.tun.ply.gg", kind: "minecraft", here: false, computer: "from-key-91ab", server: null },
  { id: "t3", name: "Wisp Playit test", address: "stone-garden.tun.ply.gg", kind: "minecraft", here: false, computer: "from-key-91ab", server: null },
  { id: "t4", name: "Paper test", address: "river-moss.tun.ply.gg", kind: "minecraft", here: false, computer: null, server: null },
  { id: "t5", name: "simple voice chat", address: "quiet-bell.tun.ply.gg:5822", kind: "voice", here: false, computer: null, server: null },
];
export const playitAccount = () => simulate(() => Promise.resolve({ name: "Wisp Mac a1b2", allowed: 4, used: previewTunnels.filter((one) => one.kind === "minecraft").length, tunnels: previewTunnels }));
export const removePlayitTunnel = (id: string) =>
  simulate(() => {
    previewTunnels = previewTunnels.filter((one) => one.id !== id);
    return Promise.resolve();
  });
export const linkPlayit = () =>
  simulate(() => {
    playitLinked = true;
    return Promise.resolve("https://playit.gg/claim/0a1b2c3d4e");
  });

export const hostedServers = () => simulate(() => Promise.resolve([hostedPreview()].filter((server): server is HostedView => server !== null)));
export const hostedServer = (id: string) =>
  simulate(() => {
    const server = hostedPreview();
    return server && server.id === id ? Promise.resolve(server) : Promise.reject(new Error("That server no longer exists."));
  });
export const serverConsole = (): Promise<ConsoleLine[]> =>
  Promise.resolve(
    hostingState === "running"
      ? [
          { at: Date.now() - 60_000, level: "info", text: "[12:00:01] [Server thread/INFO]: Starting minecraft server version 26.3" },
          { at: Date.now() - 50_000, level: "warn", text: "[12:00:02] [Server thread/WARN]: Can't keep up! Is the server overloaded?" },
          { at: Date.now() - 40_000, level: "info", text: '[12:00:04] [Server thread/INFO]: Done (3.4s)! For help, type "help"' },
          { at: Date.now() - 30_000, level: "input", text: "> list" },
        ]
      : [],
  );
export const serverProperties = (): Promise<[string, string][]> =>
  Promise.resolve([
    ["motd", "Preview server"],
    ["difficulty", "normal"],
    ["gamemode", "survival"],
    ["max-players", "10"],
    ["pvp", "true"],
    ["white-list", "true"],
    ["online-mode", "false"],
    ["view-distance", "10"],
    ["server-port", "25565"],
  ]);
const ago = (seconds: number) => Date.now() - seconds * 1000;
const previewReport: JoinReport = {
  id: "preview-report",
  at: ago(90),
  player: "Preview_Player",
  joined: "Tejas's server",
  how: "friend",
  serverId: "preview-server",
  wisp: "Wisp 0.2.0 on Windows",
  error: "Couldn't reach their computer, directly or through their server's address. Their tunnel or router may be down: ask them to check the address on their server's page.",
  cause: {
    side: "network",
    title: "Couldn't reach the server's computer",
    detail: "Neither a direct connection nor the server's public address got through. The address's tunnel or the router's opening may be down, or something on the way blocks games.",
    playerFix: "Try again in a minute. School, work and some public networks block games: a phone's hotspot is a quick test.",
    hostFix: "Press Check on the server's address. Its Connections tab shows whether playit is connected and what reached the door.",
  },
  steps: [
    { at: ago(118), join: "Tejas's server", level: "info", area: "join", text: "Joining Tejas's server." },
    { at: ago(117), join: "Tejas's server", level: "info", area: "relays", text: "Ask taken by 4 relay(s); waiting for the answer." },
    { at: ago(116), join: "Tejas's server", level: "info", area: "join", text: "They let us in. Ways to reach them: 192.168.1.4:25565 (same network), wap-eating.tun.ply.gg (public)." },
    { at: ago(92), join: "Tejas's server", level: "problem", area: "link", text: "Couldn't connect after 24012 ms: couldn't reach the other computer" },
  ],
};
export const connectionLog = (serverId: string | null): Promise<NetEntry[]> =>
  Promise.resolve(
    serverId === null
      ? previewReport.steps
      : hostingState === "running" || hostingState === "crashed"
        ? [
            { at: ago(600), server: serverId, level: "info", area: "server", text: "Starting. Players join on port 25565 (Wisp's door), which passes them to the server on 127.0.0.1:53114." },
            { at: ago(598), level: "info", area: "playit", text: "Connected to playit.gg: players can come in through the server's playit address." },
            { at: ago(596), server: serverId, level: "warn", area: "router", text: "The router didn't open port 25565 (it may not allow UPnP, or it's behind another router). Friends' Wisps still try a direct link, and a playit address works anyway." },
            { at: ago(560), server: serverId, level: "info", area: "server", text: "Up after 38 s: players can join." },
            { at: ago(420), server: serverId, level: "info", area: "join", text: "Alex asked to join (through the friends relays)." },
            { at: ago(419), server: serverId, level: "info", area: "join", text: "Let Alex in. Ways to reach this computer sent: 192.168.1.4:25565 (same network), wap-eating.tun.ply.gg (public)." },
            { at: ago(400), server: serverId, level: "info", area: "door", text: "A game came in through playit." },
            { at: ago(399), server: serverId, level: "info", area: "players", text: "Alex joined the game." },
            { at: ago(240), level: "problem", area: "playit", text: "Lost playit.gg: the connection to playit.gg dropped. Players can't come in through the playit address until it's back; trying again in 2 s (and on its own after that)." },
            { at: ago(239), server: serverId, level: "warn", area: "door", text: "A game's connection through playit broke after 2 min 41 s (connection reset by peer). If players dropped at that moment, the way in (the tunnel, the router, their internet) cut out, not the server." },
            { at: ago(237), level: "info", area: "playit", text: "Connected to playit.gg: players can come in through the server's playit address." },
            { at: ago(120), server: serverId, level: "info", area: "names", text: "Alex was on the operators under another case; Wisp added them again as Alex." },
            { at: ago(85), server: serverId, level: "problem", area: "report", text: "Preview_Player couldn't join Preview server: Couldn't reach the server's computer (Couldn't reach their computer). They sent their report." },
          ]
        : [],
  );
export const receivedReports = (): Promise<ReceivedReport[]> =>
  Promise.resolve(hostingState === "running" ? [{ from: "Preview_Player", receivedAt: ago(85), report: previewReport, text: "Wisp join report (preview)" }] : []);
export const joinReport = (id: string): Promise<JoinReportView> =>
  id === previewReport.id ? Promise.resolve({ report: previewReport, text: "Wisp join report (preview)", sendTo: "Tejas" }) : Promise.reject(new Error("That report is gone: try joining again."));
export const sampleJoinReport = previewReport;

let previewLook: ServerLookView = { motd: "§aPreview server §c[26.3]\n§6§lWINTER BUILD §e§lCOME AND SEE", icon: null, waiting: false };
export const serverLook = () => simulate(() => Promise.resolve(previewLook));
export const setServerLook = (look: ServerLook) =>
  simulate(() => {
    previewLook = { ...look, waiting: hostingState === "running" };
    return Promise.resolve(previewLook);
  });
export const pickServerIcon = () => Promise.resolve<string | null>(null);
/** The browser has no copy of the game: put a letters.json in local storage to draw with the real ones. */
export const gameLetters = (): Promise<GameLetters | null> => Promise.resolve(readStorage<GameLetters | null>("wisp-preview-letters", null));

const previewLists: Omit<ServerPlayers, "online"> = { whitelist: [{ uuid: "9a439d5f-cb53-3739-aca3-f8e1ccb9148b", name: "Preview_Player" }], ops: [], banned: [], waiting: [] };
export const serverPlayers = (): Promise<ServerPlayers> => Promise.resolve(structuredClone({ ...previewLists, online: hostingState === "running" ? ["Preview_Player"] : [] }));
/** ".Nobody" is a gamertag Xbox doesn't have, and ".Later" one that couldn't be looked up. */
export const setServerPlayer = (list: PlayerList, typed: string, add: boolean) =>
  simulate(async () => {
    await new Promise((resolve) => window.setTimeout(resolve, 500));
    const name = typed.trim().replace(/ /g, "_");
    if (add && name === ".Nobody") throw new Error("Xbox has no player called Nobody. Check the spelling: it's the name Minecraft shows on their phone.");
    previewLists[list] = previewLists[list].filter((entry) => entry.name !== name);
    previewLists.waiting = previewLists.waiting.filter((entry) => entry.list !== list || entry.name !== name);
    if (add && name === ".Later") previewLists.waiting.push({ list, name });
    else if (add) previewLists[list].push({ uuid: "00000000-0000-0000-0009-01eed05d15bf", name });
    return serverPlayers();
  });

// ── Preview unified logs (browser dev mode only) ──

const TIER_ORDER = { quiet: 0, default: 1, detailed: 2, extreme: 3 } as const;
let previewLogSeq = 1;
const dayAgo = (days: number, mins = 0) => Date.now() - days * 86_400_000 - mins * 60_000;
let previewLogs: AppLogEntry[] = [
  { id: "p-01", at: dayAgo(2, 120), level: "info", tier: "default", category: "startup", source: "main", noise: false, summary: "Wisp 0.3.1 starting (windows/x86_64, tester: false)" },
  { id: "p-02", at: dayAgo(2, 118), level: "info", tier: "default", category: "mods", source: "instance_page::set_item_enabled", instanceId: "fabric", instanceName: "Fabric 26.3", noise: false, summary: "Disabled mods/blur.jar.disabled" },
  { id: "p-03", at: dayAgo(1, 240), level: "info", tier: "default", category: "startup", source: "main", noise: false, summary: "Wisp 0.3.1 starting (windows/x86_64, tester: false)" },
  { id: "p-04", at: dayAgo(1, 200), level: "warn", tier: "default", category: "connections", source: "netlog::router", noise: false, summary: "The router didn't open port 25565 (UPnP unavailable)" },
  { id: "p-05", at: dayAgo(0, 45), level: "info", tier: "default", category: "startup", source: "main", noise: false, summary: "Wisp 0.3.1 starting (windows/x86_64, tester: false)" },
  { id: "p-06", at: dayAgo(0, 44), level: "debug", tier: "detailed", category: "startup", source: "setup", noise: false, summary: "Starting background subsystems (hosting, friends, chat, sync, game_fixes)" },
  { id: "p-07", at: dayAgo(0, 43), level: "info", tier: "default", category: "updates", source: "self_update", noise: true, summary: "Checked for updates (up to date)" },
  { id: "p-08", at: dayAgo(0, 40), level: "info", tier: "default", category: "mods", source: "instance_page::set_item_enabled", instanceId: "fabric", instanceName: "Fabric 26.3", noise: false, summary: "Enabled mods/sodium.jar" },
  { id: "p-09", at: dayAgo(0, 35), level: "info", tier: "default", category: "launch", source: "launch", instanceId: "fabric", instanceName: "Fabric 26.3", noise: false, summary: "Launching \"Fabric 26.3\" (Fabric 26.3, 4096 MB RAM)" },
  { id: "p-10", at: dayAgo(0, 34), level: "info", tier: "default", category: "mods", source: "minecraft::mods", instanceId: "fabric", instanceName: "Fabric 26.3", noise: false, summary: "Loaded 2 mods (Fabric)", detail: "fabricloader 0.16.9\nsodium 0.6.0" },
  { id: "p-11", at: dayAgo(0, 33), level: "trace", tier: "extreme", category: "minecraft", source: "minecraft::output", instanceId: "fabric", instanceName: "Fabric 26.3", noise: false, summary: "[12:00:02] [Render thread/INFO]: Sound engine started", detail: "[12:00:02] [Render thread/INFO]: Sound engine started" },
  { id: "p-12", at: dayAgo(0, 32), level: "info", tier: "default", category: "worlds", source: "minecraft", instanceId: "fabric", instanceName: "Fabric 26.3", world: "Survival", noise: false, summary: "Loading world \"Survival\"", detail: "[12:01:01] [Server thread/INFO]: Preparing level \"Survival\"" },
  { id: "p-13", at: dayAgo(0, 20), level: "info", tier: "default", category: "worlds", source: "minecraft", instanceId: "fabric", instanceName: "Fabric 26.3", world: "Survival", noise: false, summary: "Saved and closed world \"Survival\"" },
  { id: "p-14", at: dayAgo(0, 12), level: "info", tier: "default", category: "friends", source: "social::heartbeat", noise: true, summary: "Sent presence heartbeat to friends" },
];

// A long game's worth of output, to page through ("Everything").
previewLogs = [
  ...previewLogs,
  { id: "p-15", at: dayAgo(0, 11), level: "error" as const, tier: "quiet" as const, category: "launch" as const, source: "launch", instanceId: "skyblock", instanceName: "Skyblock+", noise: false, summary: "Launch failed: Java stopped before Minecraft's window opened", detail: "Exit code 1\nCould not find or load main class net.fabricmc.loader.impl.launch.knot.KnotClient" },
  ...Array.from({ length: 1100 }, (_, n): AppLogEntry => ({ id: `q-${String(n).padStart(4, "0")}`, at: dayAgo(0, 10) + n * 400, level: n % 90 === 0 ? "warn" : "trace", tier: n % 90 === 0 ? "default" : "extreme", category: "minecraft", source: "minecraft::output", instanceId: "fabric", instanceName: "Fabric 26.3", noise: false, summary: `[12:0${Math.floor(n / 150)}:${String(Math.floor((n % 150) * 0.4)).padStart(2, "0")}] [Render thread/${n % 90 === 0 ? "WARN" : "INFO"}]: ${n % 90 === 0 ? "Can't keep up! Is the server overloaded? Running 2140ms or 42 ticks behind" : `Loaded chunk section ${n} of the overworld`}` })),
];

const localDateOf = (ms: number, utcOffsetMinutes: number) => {
  const shifted = new Date(ms + utcOffsetMinutes * 60_000);
  return shifted.toISOString().slice(0, 10);
};

export const appLogDays = (utcOffsetMinutes: number): Promise<AppLogDay[]> => {
  const map = new Map<string, AppLogDay>();
  for (const entry of previewLogs) {
    const date = localDateOf(entry.at, utcOffsetMinutes);
    const cur = map.get(date) ?? { date, count: 0, bytes: 0, warnCount: 0, errorCount: 0 };
    cur.count += 1;
    cur.bytes += JSON.stringify(entry).length + 1;
    if (entry.level === "warn") cur.warnCount += 1;
    if (entry.level === "error" || entry.level === "fatal") cur.errorCount += 1;
    map.set(date, cur);
  }
  return Promise.resolve([...map.values()].sort((a, b) => b.date.localeCompare(a.date)));
};

export const queryAppLogs = (query: AppLogQuery): Promise<AppLogPage> => {
  const needle = query.search?.trim().toLowerCase() ?? "";
  const counts = { fatal: 0, error: 0, warn: 0, info: 0, debug: 0, trace: 0 };
  const instances = new Map<string, string>();
  let hiddenNoise = 0;
  const matched = previewLogs.filter((entry) => {
    if (query.startMs != null && entry.at < query.startMs) return false;
    if (query.endMs != null && entry.at >= query.endMs) return false;
    if (entry.instanceId && entry.instanceName) instances.set(entry.instanceId, entry.instanceName);
    if (TIER_ORDER[entry.tier] > TIER_ORDER[query.verbosity]) return false;
    if (query.categories?.length && !query.categories.includes(entry.category)) return false;
    if (query.instanceId && entry.instanceId !== query.instanceId) return false;
    if (needle) {
      const hay = `${entry.summary} ${entry.detail ?? ""} ${entry.source} ${entry.category} ${entry.instanceName ?? ""} ${entry.world ?? ""}`.toLowerCase();
      if (!hay.includes(needle)) return false;
    }
    if (query.hideNoise && entry.noise) {
      hiddenNoise += 1;
      return false;
    }
    counts[entry.level] += 1;
    if (query.levels?.length && !query.levels.includes(entry.level)) return false;
    return !query.beforeId || entry.id < query.beforeId;
  });
  const limit = query.limit ?? 400;
  const slice = matched.slice(-limit);
  return Promise.resolve({
    entries: slice,
    hasMore: matched.length > slice.length,
    hiddenNoise,
    counts,
    instances: [...instances.entries()].map(([id, name]) => ({ id, name })),
  });
};

export const appLogUsage = (): Promise<AppLogUsage> => {
  const days = new Set(previewLogs.map((e) => new Date(e.at).toISOString().slice(0, 10))).size;
  const bytes = previewLogs.reduce((sum, e) => sum + JSON.stringify(e).length + 1, 0);
  return Promise.resolve({ bytes, files: Math.max(days, 1), days });
};

export const clearAppLogs = (startMs: number | null, endMs: number | null): Promise<number> => {
  const before = previewLogs.reduce((sum, e) => sum + JSON.stringify(e).length + 1, 0);
  previewLogs = previewLogs.filter((entry) => {
    if (startMs == null && endMs == null) return false;
    const inStart = startMs == null || entry.at >= startMs;
    const inEnd = endMs == null || entry.at < endMs;
    return !(inStart && inEnd);
  });
  const after = previewLogs.reduce((sum, e) => sum + JSON.stringify(e).length + 1, 0);
  return Promise.resolve(Math.max(0, before - after));
};

export const recordUiLog = (entries: UiLogInput[]): Promise<void> => {
  for (const input of entries) {
    previewLogs.push({
      id: `ui-${previewLogSeq++}`,
      at: input.at ?? Date.now(),
      level: input.level,
      tier: input.tier ?? (input.level === "error" || input.level === "fatal" ? "quiet" : "detailed"),
      category: input.category,
      source: input.source,
      summary: input.summary,
      detail: input.detail ?? null,
      noise: input.noise ?? false,
      instanceId: input.instanceId ?? null,
      instanceName: input.instanceName ?? null,
      data: input.data,
    });
  }
  return Promise.resolve();
};

// ── Storage ── Sizes made up from the preview's instances, so the screen has something to show.

const MB = 1_000_000;
let previewFreed = false;

export function storage(): Promise<StorageReport> {
  const instances = listInstances();
  const worlds = sampleWorlds([...instances].sort((a, b) => (b.lastPlayed ?? b.created) - (a.lastPlayed ?? a.created)));
  const items: StorageItem[] = worlds.map((world, index) => ({ kind: "world", id: world.folder, name: world.name, instanceId: world.instanceId, size: (620 - index * 140) * MB, shared: 0, worlds: 0, mods: 0, lastUsed: world.lastPlayed }));
  instances.forEach((instance, index) => {
    const inWorlds = items.filter((item) => item.instanceId === instance.id).reduce((sum, item) => sum + item.size, 0);
    const mods = instance.resting || instance.loader === "vanilla" ? 0 : (340 - (index % 5) * 60) * MB;
    items.push({ kind: "instance", id: instance.id, name: instance.name, size: inWorlds + mods + 24 * MB, shared: previewFreed ? mods * 0.6 : 0, worlds: inWorlds, mods, lastUsed: instance.lastPlayed });
  });
  const hosted = hostedPreview();
  if (hosted) items.push({ kind: "server", id: hosted.id, name: hosted.name, size: 890 * MB, shared: previewFreed ? 210 * MB : 0, worlds: 540 * MB, mods: 280 * MB, lastUsed: hosted.lastStarted });
  items.sort((a, b) => b.size - a.size);
  const sum = (kind: StorageItem["kind"]) => items.filter((item) => item.kind === kind).reduce((total, item) => total + item.size - item.shared, 0);
  return simulate(() =>
    Promise.resolve({
      usage: { instances: sum("instance"), servers: sum("server"), gameFiles: (previewFreed ? 610 : 1110) * MB, assets: (previewFreed ? 690 : 1140) * MB, java: (previewFreed ? 420 : 780) * MB, restorePoints: 441 * MB, cache: (previewFreed ? 40 : 400) * MB, other: 6 * MB },
      items,
    }),
  );
}

export function planCleanup(): Promise<CleanupPlan> {
  const plan = previewFreed
    ? { downloads: 0, versions: 0, versionNames: [], sounds: 0, java: 0, javaNames: [], repeated: 0, repeatedFiles: 0 }
    : { downloads: 359 * MB, versions: 501 * MB, versionNames: ["26.2", "26.1.2", "1.21.11", "1.20.1"], sounds: 452 * MB, java: 364 * MB, javaNames: [8, 17], repeated: 748 * MB, repeatedFiles: 357 };
  return simulate(() => Promise.resolve({ ...plan, total: plan.downloads + plan.versions + plan.sounds + plan.java + plan.repeated }));
}

export async function freeSpace(): Promise<number> {
  const { total } = await planCleanup();
  await new Promise((resolve) => setTimeout(resolve, 900));
  previewFreed = true;
  return total;
}

export async function restInstance(id: string): Promise<Rested> {
  await new Promise((resolve) => setTimeout(resolve, 900));
  const files = 48;
  const instances = listInstances().map((instance) => (instance.id === id ? { ...instance, resting: { since: Date.now(), files, mods: 41, size: 340 * MB } } : instance));
  localStorage.setItem("wisp.preview.instances", JSON.stringify(instances));
  return { freed: 312 * MB, files, kept: ["OptiFine"] };
}

export async function wakeInstance(id: string): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 900));
  const instances = listInstances().map(({ resting, ...instance }) => (instance.id === id || !resting ? instance : { ...instance, resting }));
  localStorage.setItem("wisp.preview.instances", JSON.stringify(instances));
}

export async function collection(id: string): Promise<Collection> {
  const response = await fetch(`https://api.modrinth.com/v3/collection/${encodeURIComponent(id)}`);
  if (!response.ok) throw new Error("There's no collection at that link, or whoever made it keeps it private.");
  const raw = (await response.json()) as { id: string; name: string; description: string | null; icon_url: string | null; projects: string[] };
  const found = (await (await fetch(`${MODRINTH}/projects?ids=${encodeURIComponent(JSON.stringify(raw.projects))}`)).json()) as (Pick<CollectionProject, "id" | "title" | "description" | "loaders" | "downloads"> & { project_type: CollectionProject["projectType"]; icon_url: string | null; game_versions: string[] })[];
  const projects = found.map((project) => ({ id: project.id, title: project.title, description: project.description, projectType: project.project_type, iconUrl: project.icon_url, loaders: project.loaders, gameVersions: project.game_versions, downloads: project.downloads }));
  return { id: raw.id, name: raw.name, description: raw.description ?? "", iconUrl: raw.icon_url, projects: projects.sort((a, b) => b.downloads - a.downloads) };
}

export async function installProjects(ids: string[]): Promise<AddedMany> {
  await new Promise((resolve) => setTimeout(resolve, 2500));
  return { added: ids.slice(1).map((id) => ({ projectId: id, versionId: id, title: id, versionNumber: "1", projectType: "mod", file: id, iconUrl: null, explicit: true })), had: [], missing: [{ title: "Noisium", why: "no build for Fabric 26.3" }] };
}

export async function nextVersion(id: string): Promise<Readiness | null> {
  const found = listInstances().find((instance) => instance.id === id);
  if (!found || found.loader === "vanilla" || found.modpack || found.resting) return null;
  const all = new URLSearchParams(location.search).has("ready");
  const without = all ? [] : ["Distant Horizons", "Create: Fly", "Xaero's World Map", "Immersive Portals", "Physics Mod", "Let's Do Vinery", "Falling Leaves"];
  return { gameVersion: "26.4", loaderReady: true, ready: 48 - without.length, total: 48, without, unknown: all ? [] : ["my-tweaks.jar"], checked: Date.now() };
}

let previewSetups: SetupsView | null = null;

/** ?setups=follow: the first instance with mods follows Juniper's, and Arlo offers one. */
export async function setups(): Promise<SetupsView> {
  if (previewSetups) return previewSetups;
  const { previewKey } = await import("./friendsPreview");
  const mine = listInstances().filter((instance) => instance.loader !== "vanilla" && !instance.resting);
  const follow = new URLSearchParams(location.search).get("setups") === "follow";
  previewSetups = {
    shared: mine[1] ? [{ instanceId: mine[1].id, with: [{ code: previewKey("Juniper"), following: true, upToDate: true }, { code: previewKey("Sable"), following: null, upToDate: false }] }] : [],
    following: follow
      ? [
          { from: previewKey("Juniper"), id: "a", name: "Cobblemon Together", instanceId: mine[0]?.id ?? null, label: "Fabric 26.3", modpack: null, files: 48, own: ["juniper-tweaks-1.2.jar", "ReplayMod.jar"], at: Date.now() - 3_600_000, changes: 3, behind: true },
          { from: previewKey("Arlo"), id: "b", name: "Castle Builders", instanceId: null, label: "NeoForge 26.3", modpack: "Create Plus", files: 131, own: [], at: Date.now() - 420_000, changes: 0, behind: false },
        ]
      : [],
  };
  return previewSetups;
}

export async function shareSetup(instanceId: string, codes: string[]): Promise<SetupsView> {
  const view = await setups();
  await new Promise((resolve) => setTimeout(resolve, 500));
  const before = view.shared.find((one) => one.instanceId === instanceId)?.with ?? [];
  const now = codes.map((code) => before.find((one) => one.code === code) ?? { code, following: null, upToDate: true });
  previewSetups = { ...view, shared: [...view.shared.filter((one) => one.instanceId !== instanceId), ...(now.length > 0 ? [{ instanceId, with: now }] : [])] };
  return previewSetups;
}

export async function leaveSetup(from: string, id: string): Promise<SetupsView> {
  const view = await setups();
  previewSetups = { ...view, following: view.following.filter((one) => !(one.from === from && one.id === id)) };
  return previewSetups;
}

export async function bringSetup(instanceId: string): Promise<SetupsView> {
  const view = await setups();
  await new Promise((resolve) => setTimeout(resolve, 900));
  previewSetups = { ...view, following: view.following.map((one) => (one.instanceId === instanceId ? { ...one, changes: 0, behind: false } : one)) };
  return previewSetups;
}

/** Spectate, from a world served on this computer: see crates/wisp-core/examples/spectate_serve.rs. */
export async function spectate(what: "open" | "chunks" | "now", body: object): Promise<Response> {
  const port = new URLSearchParams(location.search).get("spectate");
  if (!port) throw new Error("Spectating needs the desktop app.");
  return fetch(`http://127.0.0.1:${port}/${what}`, { method: "POST", body: JSON.stringify(body) });
}

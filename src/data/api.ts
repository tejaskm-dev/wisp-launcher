import { Channel, invoke } from "@tauri-apps/api/core";
import type { Now, Opened, Want } from "../spectate/view";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  AlbumDue,
  AlbumPictures,
  AlbumSet,
  Account,
  CleanupPlan,
  CloudFolder,
  Collection,
  LaunchCheck,
  SyncActivity,
  SyncCheck,
  SyncOverview,
  SyncPlan,
  SyncResolution,
  SignInProgress,
  SyncSignIn,
  SyncVersion,
  Category,
  CurseForgeStatus,
  FixedEvent,
  FixOffer,
  GameLetters,
  HomeSnapshot,
  Instance,
  InstallEvent,
  AddedFile,
  AddedMany,
  InspectedFile,
  InstalledContent,
  SpedUp,
  InstalledRuntime,
  JavaProbe,
  JournalEntry,
  JournalQuery,
  LaunchEvent,
  Loader,
  LoaderTag,
  LoaderVersion,
  NewInstance,
  PatchNote,
  PlayerSkin,
  Project,
  ProjectDetails,
  ProjectSummary,
  ProjectType,
  ProjectVersion,
  PublicServer,
  Readiness,
  Rested,
  RestorePoint,
  RolePower,
  RolesChanged,
  ModAction,
  ModeratedServer,
  ModView,
  SavedServer,
  Screenshot,
  SearchQuery,
  SearchSort,
  SearchResults,
  ServerLook,
  ServerLookView,
  ServerStatus,
  Settings,
  SetupsView,
  Skin,
  SkinImport,
  SkinLayerData,
  SkinLibrary,
  Cosmetic,
  SkinModel,
  SkinTemplate,
  Availability,
  ContentAdded,
  FriendLookup,
  NotificationEvent,
  NotificationList,
  ServerPlatform,
  TypingEvent,
  SocialView,
  StorageReport,
  VersionList,
  WorldEntry,
  WorldExtras,
  InstanceItem,
  ItemUpdate,
  RemovedItem,
  InstanceStats,
  InstanceMemory,
  LocalSettings,
  MovePlan,
  MovedInstance,
  UpdatedAll,
  LogFile,
  PackUpdates,
  PackUpdated,
  AppLogDay,
  AppLogEntry,
  AppLogPage,
  AppLogQuery,
  AppLogUsage,
  UiLogInput,
  ExportOptions,
  ExportedFile,
  ChatMessage,
  ConsoleLine,
  Conversation,
  HostedView,
  AddressCheck,
  AddressJoin,
  CodeLookup,
  PlayitEvent,
  PlayitAccount,
  PlayitView,
  ServerContentUpdate,
  ServerContentView,
  ServerSoftware,
  HostingChange,
  JoinProgress,
  JoinReportView,
  NetEntry,
  ReceivedReport,
  NewHostedServer,
  PlayerList,
  ServerChanges,
  ServerChatSummary,
  ServerPlayers,
  CompanionCode,
  CompanionView,
  PhoneCodes,
  FenceView,
  FoundLauncher,
  LauncherImportOutcome,
  LauncherImportProgress,
  SetupSizes,
  SetupWish,
} from "./types";

/** True inside the desktop app; false when the UI runs in a plain browser via `pnpm dev`. */
export const isDesktop = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type BrowserPreview = typeof import("./browserPreview");

// A plain browser has no Rust commands. During development a small fallback stands in for them;
// production builds only ever run inside the desktop app.
function browserPreview(): Promise<BrowserPreview> {
  if (!import.meta.env.DEV) return Promise.reject(new Error("Wisp only runs inside its desktop app."));
  return import("./browserPreview");
}

function call<T>(command: string, args: Record<string, unknown> | undefined, fallback: (preview: BrowserPreview) => Promise<T>): Promise<T> {
  return isDesktop ? invoke<T>(command, args) : browserPreview().then(fallback);
}

export const getHome = () => call<HomeSnapshot>("get_home", undefined, (p) => p.home());
export const getSettings = () => call<Settings>("get_settings", undefined, (p) => p.getSettings());
export const saveSettings = (next: Settings) => call<Settings>("set_settings", { next }, (p) => p.setSettings(next));
export const getVersions = () => call<VersionList>("get_versions", undefined, (p) => p.versions());
export const createInstance = (request: NewInstance) => call<Instance>("create_instance", { request }, (p) => p.createInstance(request));
export const searchProjects = (query: SearchQuery) => call<SearchResults>("search_projects", { query }, (p) => p.search(query));
export const openInstanceFolder = (id: string) => call<void>("open_instance_folder", { id }, (p) => p.openFolder());
export const getDataFolder = () => call<string>("get_data_folder", undefined, (p) => p.dataFolder());
export const openDataFolder = () => call<void>("open_data_folder", undefined, (p) => p.openFolder());
export const getFeaturedModpacks = () => call<Project[]>("get_featured_modpacks", undefined, (p) => p.featuredModpacks());
export const getJavaNews = () => call<PatchNote[]>("get_java_news", undefined, (p) => p.javaNews());
/** With a world (its folder) or a server (its address), the game goes straight there. */
export const launchInstance = (id: string, world: string | null = null, server: string | null = null) =>
  call<void>("launch_instance", { id, world, server }, (p) => p.launchInstance());
export const stopInstance = (id: string) => call<void>("stop_instance", { id }, () => Promise.resolve());
export const getLaunches = () => call<LaunchEvent[]>("get_launches", undefined, () => Promise.resolve([]));
export const getSystemMemory = () => call<number | null>("get_system_memory", undefined, () => Promise.resolve(16384));
export const getJavaRuntimes = () => call<InstalledRuntime[]>("get_java_runtimes", undefined, () => Promise.resolve([]));
export const deleteJavaRuntime = (component: string, platform: string) =>
  call<void>("delete_java_runtime", { component, platform }, () => Promise.resolve());
export const testJava = (path: string) =>
  call<JavaProbe>("test_java", { path }, () => Promise.reject(new Error("Testing Java needs the desktop app.")));
/** A Modrinth collection, by the id in its link. */
export const getCollection = (id: string) => call<Collection>("get_collection", { id }, (p) => p.collection(id));
/** Adds many Modrinth projects at once; progress arrives as install events under `jobId`. */
export const installProjects = (instanceId: string, projectIds: string[], jobId: string, title: string) =>
  call<AddedMany>("install_projects", { instanceId, projectIds, jobId, title }, (p) => p.installProjects(projectIds));
export const getStorage = () => call<StorageReport>("get_storage", undefined, (p) => p.storage());
export const planCleanup = () => call<CleanupPlan>("plan_cleanup", undefined, (p) => p.planCleanup());
/** Deletes what nothing here needs and stores repeated files once; the bytes freed. */
export const freeSpace = () => call<number>("free_space", undefined, (p) => p.freeSpace());
/** Puts an instance's downloadable mods and packs away until it's played again. */
export const restInstance = (id: string) => call<Rested>("rest_instance", { id }, (p) => p.restInstance(id));
/** Brings a resting instance's files back without starting it. */
export const wakeInstance = (id: string) => call<void>("wake_instance", { id }, (p) => p.wakeInstance(id));
/** Installs Apple's Rosetta (macOS asks for a password). False when the prompt was cancelled. */
export const installRosetta = () => call<boolean>("install_rosetta", undefined, () => Promise.resolve(false));
/** Whether this copy of Wisp can sign in with Microsoft (it's registered there; tester builds aren't). */
export const canSignIn = () => call<boolean>("can_sign_in", undefined, (p) => p.canSignIn());
/** Signs in with Microsoft in the browser. Rejects with a `SignInStopped`. */
export function signInWithMicrosoft(onProgress: (progress: SignInProgress) => void): Promise<Account> {
  if (!isDesktop) return browserPreview().then((p) => p.signInWithMicrosoft(onProgress));
  const channel = new Channel<SignInProgress>();
  channel.onmessage = onProgress;
  return invoke<Account>("sign_in_with_microsoft", { onProgress: channel });
}
export const cancelSignIn = () => call<void>("cancel_microsoft_sign_in", undefined, (p) => p.cancelSignIn());
export const addOfflineAccount = (name: string) => call<Account>("add_offline_account", { name }, (p) => p.addOfflineAccount(name));
export const removeAccount = (id: string) => call<void>("remove_account", { id }, (p) => p.removeAccount(id));

export const getLoaderGameVersions = (loader: Loader) =>
  call<string[] | null>("get_loader_game_versions", { loader }, (p) => p.loaderGameVersions(loader));
export const getLoaderVersions = (loader: Loader, gameVersion: string) =>
  call<LoaderVersion[]>("get_loader_versions", { loader, gameVersion }, (p) => p.loaderVersions(loader, gameVersion));
export const updateInstance = (id: string, patch: { name?: string; icon?: string }) =>
  call<Instance>("update_instance", { id, patch }, (p) => p.updateInstance(id, patch));
export const deleteInstance = (id: string) => call<void>("delete_instance", { id }, (p) => p.deleteInstance(id));
export const getProject = (id: string) => call<ProjectDetails>("get_project", { id }, (p) => p.project(id));
export const getProjectVersions = (id: string, loaders: string[] = [], gameVersions: string[] = []) =>
  call<ProjectVersion[]>("get_project_versions", { id, loaders, gameVersions }, (p) => p.projectVersions(id, loaders, gameVersions));
export const getProjects = (ids: string[]) => call<ProjectSummary[]>("get_projects", { ids }, (p) => p.projects(ids));
export const getCategories = () => call<Category[]>("get_categories", undefined, (p) => p.categories());
export const getLoaderTags = () => call<LoaderTag[]>("get_loader_tags", undefined, (p) => p.loaderTags());
export const getInstanceContent = (id: string) =>
  call<InstalledContent[]>("get_instance_content", { id }, () => Promise.resolve([]));
/** `world` adds a data pack to that world (its folder) instead of the instance. */
export const installProject = (instanceId: string, projectId: string, versionId: string | null, world: string | null = null) =>
  call<InstalledContent[]>("install_project", { instanceId, projectId, versionId, world }, (p) => p.needsDesktop("Installing"));
export const removeContent = (instanceId: string, projectId: string, world: string | null = null) =>
  call<void>("remove_content", { instanceId, projectId, world }, () => Promise.resolve());
export const getInstanceWorlds = (id: string) => call<WorldEntry[]>("get_instance_worlds", { id }, () => Promise.resolve([]));
export const getCurseforgeStatus = () =>
  call<CurseForgeStatus>("get_curseforge_status", undefined, () => Promise.resolve({ available: false, builtIn: false }));
export const getCurseforgeCategories = (projectType: ProjectType) =>
  call<Category[]>("get_curseforge_categories", { projectType }, () => Promise.resolve([]));
/** Starts a modpack install in the background; progress arrives through `onInstallEvent`. */
export const installModpack = (projectId: string, versionId: string | null, title: string) =>
  call<string>("install_modpack", { projectId, versionId, title }, (p) => p.needsDesktop("Installing modpacks"));
/** Installs a modpack file (a .mrpack, or a CurseForge zip) as a new instance; returns the job id. */
export const installModpackFile = (path: string, title: string) =>
  call<string>("install_modpack_file", { path, title }, (p) => p.needsDesktop("Installing modpack files"));
/** Adds the performance mods to an instance (moving a vanilla one to Fabric first). */
export const speedUpInstance = (instanceId: string) => call<SpedUp>("speed_up_instance", { instanceId }, (p) => p.needsDesktop("Speeding up instances"));
/** A file picker for modpacks, mods and packs: the files picked, none if cancelled. */
export const pickImportFiles = () => call<string[]>("pick_import_files", undefined, (p) => p.needsDesktop("Adding files"));
/** What each file is, before anything is done with it. */
export const inspectImportFiles = (paths: string[]) => call<InspectedFile[]>("inspect_import_files", { paths }, () => Promise.resolve(paths.map(guessFile)));

/** The browser preview can't open files: it goes by the name alone. */
function guessFile(path: string): InspectedFile {
  const fileName = path.split(/[\\/]/).pop() ?? path;
  const extension = fileName.split(".").pop()?.toLowerCase();
  const kind = extension === "mrpack" ? "modpack" : extension === "jar" ? "mod" : "unknown";
  const pack = kind === "modpack" ? { name: fileName.replace(/\.mrpack$/i, ""), version: null, gameVersion: "1.21.1", loader: "fabric" as const, from: "modrinth" as const } : null;
  return { path, fileName, kind, name: null, version: null, loaders: kind === "mod" ? ["fabric"] : [], pack, problem: null };
}
/** Adds mods, resource packs and shader packs to an instance. */
export const addContentFiles = (instanceId: string, files: string[]) =>
  call<AddedFile[]>("add_content_files", { instanceId, files }, (p) => p.needsDesktop("Adding files"));
export const getInstalls = () => call<InstallEvent[]>("get_installs", undefined, () => Promise.resolve([]));

// ── Worlds ──

export const getWorldExtras = (instanceId: string, folder: string) =>
  call<WorldExtras>("get_world_extras", { instanceId, folder }, (p) => p.needsDesktop("World details"));
export const openWorldFolder = (instanceId: string, folder: string) => call<void>("open_world_folder", { instanceId, folder }, (p) => p.openFolder());
/** Opens a file picker for world zips; returns the new worlds' folders (empty if cancelled). */
export const importWorld = (instanceId: string) => call<string[]>("import_world", { instanceId }, (p) => p.needsDesktop("Importing worlds"));
/** Worlds dropped on the window: zips or world folders. */
export const importWorldPaths = (instanceId: string, files: string[]) =>
  call<string[]>("import_world_paths", { instanceId, files }, (p) => p.needsDesktop("Importing worlds"));
// ── Other launchers on this computer (src-tauri/src/launchers.rs) ──

export const findLaunchers = () => call<{ launchers: FoundLauncher[]; already: Record<string, string> }>("find_launchers", undefined, (p) => p.findLaunchers());
/** Lets the player pick a folder and looks in it; null if they closed the picker. */
export const pickLauncherFolder = () => call<FoundLauncher | null>("pick_launcher_folder", undefined, (p) => p.needsDesktop("Choosing a folder"));
export const measureLaunchers = () => call<Record<string, SetupSizes>>("measure_launchers", undefined, (p) => p.measureLaunchers());
export const importFromLaunchers = (wishes: SetupWish[]) => call<LauncherImportOutcome[]>("import_from_launchers", { wishes }, (p) => p.importFromLaunchers(wishes));
export const stopLauncherImport = () => call<void>("stop_launcher_import", undefined, (p) => p.stopLauncherImport());

/** Calls `handler` as things are brought over from other launchers. */
export function onLauncherImport(handler: (progress: LauncherImportProgress) => void): () => void {
  if (!isDesktop) {
    const onEvent = (event: Event) => handler((event as CustomEvent<LauncherImportProgress>).detail);
    window.addEventListener("wisp-launcher-import", onEvent);
    return () => window.removeEventListener("wisp-launcher-import", onEvent);
  }
  const stop = listen<LauncherImportProgress>("launcher-import", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** Saves a world as a zip; returns where, or null if cancelled. */
export const exportWorld = (instanceId: string, folder: string) =>
  call<string | null>("export_world", { instanceId, folder }, (p) => p.needsDesktop("Exporting worlds"));
/** Moves a world to the Trash. */
export const deleteWorld = (instanceId: string, folder: string) => call<void>("delete_world", { instanceId, folder }, (p) => p.needsDesktop("Deleting worlds"));

// ── Screenshots ──

export const getScreenshots = () => call<Screenshot[]>("get_screenshots", undefined, () => Promise.resolve([]));
/** Moves a screenshot to the Trash. */
export const deleteScreenshot = (instanceId: string, file: string) => call<void>("delete_screenshot", { instanceId, file }, () => Promise.resolve());
/** Puts a picture on the clipboard. Wisp does it itself: the web view may refuse one that took a moment to make. */
export const copyPicture = async (picture: Promise<Blob>): Promise<void> => {
  if (isDesktop) return invoke<void>("copy_picture", await (await picture).arrayBuffer());
  return navigator.clipboard.write([new ClipboardItem({ "image/png": picture })]);
};
/** A screenshot's bytes, for the clipboard. */
export const getScreenshotBytes = (instanceId: string, file: string) =>
  call<ArrayBuffer>("get_screenshot_bytes", { instanceId, file }, () => Promise.reject(new Error("Copying needs the desktop app.")));
export const revealScreenshot = (instanceId: string, file: string) => call<void>("reveal_screenshot", { instanceId, file }, () => Promise.resolve());
export const openScreenshotsFolder = (instanceId: string) => call<void>("open_screenshots_folder", { instanceId }, (p) => p.openFolder());

// ── Journal and restore points ──

/** The pictures Wisp drew of sessions, by their entries. */
export const albumPictures = () => call<Record<string, AlbumPictures>>("album_pictures", undefined, (p) => p.albumPictures());
/** Sessions whose pictures can still be drawn, the newest first (none while they're off). */
export const albumDue = () => call<AlbumDue[]>("album_due", undefined, () => Promise.resolve([]));
export const albumOpen = (entry: string) => call<AlbumSet>("album_open", { entry }, () => Promise.reject(new Error("Drawing needs the desktop app.")));
export const albumChunks = (dimension: string, chunks: [number, number][]) => call<ArrayBuffer>("album_chunks", { dimension, chunks }, () => Promise.reject(new Error("Drawing needs the desktop app.")));
/** Keeps a picture: a JPEG in base64. */
export const albumKeep = (entry: string, kind: "spot" | "home", picture: string) => call<void>("album_keep", { entry, kind, picture }, () => Promise.resolve());
export const albumClose = () => call<void>("album_close", undefined, () => Promise.resolve());
export const albumBytes = (entry: string, kind: "spot" | "home") => call<ArrayBuffer>("album_bytes", { entry, kind }, () => Promise.reject(new Error("Copying needs the desktop app.")));
/** Deletes every picture Wisp drew. */
export const albumForget = () => call<void>("album_forget", undefined, () => Promise.resolve());

export const getJournal = (query: JournalQuery = {}) => call<JournalEntry[]>("get_journal", { query }, (p) => p.journal(query));
export const addNote = (instanceId: string | null, world: string | null, text: string, session: string | null = null) =>
  call<JournalEntry>("add_note", { instanceId, world, text, session }, (p) => p.addNote(instanceId, world, text));
export const editNote = (id: string, text: string) => call<void>("edit_note", { id, text }, (p) => p.editNote(id, text));
export const deleteNote = (id: string) => call<void>("delete_note", { id }, (p) => p.deleteNote(id));
export const getRestorePoints = () => call<RestorePoint[]>("get_restore_points", undefined, () => Promise.resolve([]));
export const getRestorePointUsage = () => call<number>("get_restore_point_usage", undefined, () => Promise.resolve(0));
export const createRestorePoint = (instanceId: string, folder: string, label: string | null = null) =>
  call<RestorePoint>("create_restore_point", { instanceId, folder, label }, (p) => p.needsDesktop("Restore points"));
/** Puts a world back the way a restore point has it (the world as it is now is kept first). */
export const restoreWorld = (id: string) => call<RestorePoint>("restore_world", { id }, (p) => p.needsDesktop("Restoring worlds"));
/** Returns the bytes freed. */
export const deleteRestorePoint = (id: string) => call<number>("delete_restore_point", { id }, (p) => p.needsDesktop("Restore points"));

// ── Skins ──

export const getSkins = () => call<SkinLibrary>("get_skins", undefined, (p) => p.skins());
/** A skin's PNG as a data URL (the viewer and editor read its pixels, so it can't come from another origin). */
/** The editor's layers for a skin (each PNG as base64), if it was saved with them. */
export const getSkinLayers = (id: string) => call<SkinLayerData[] | null>("get_skin_layers", { id }, (p) => p.skinLayers(id));
/** Keeps the editor's layers beside a skin; an empty list forgets them. */
export const setSkinLayers = (id: string, layers: SkinLayerData[]) => call<void>("set_skin_layers", { id, layers }, (p) => p.setSkinLayers(id, layers));
export const getSkinDataUrl = (id: string) =>
  call<string>("get_skin_png", { id }, (p) => p.skinDataUrl(id)).then((png) => (png.startsWith("data:") ? png : `data:image/png;base64,${png}`));
/** `png` is base64 (or a data URL). With no model, Wisp guesses it from the picture. */
export const addSkin = (name: string, model: SkinModel | null, png: string, source: string | null = null) =>
  call<Skin>("add_skin", { name, model, png, source }, (p) => p.addSkin(name, model, png, source));
export const updateSkin = (id: string, patch: { name?: string; model?: SkinModel; png?: string }) =>
  call<Skin>("update_skin", { id, ...patch }, (p) => p.updateSkin(id, patch));
export const deleteSkin = (id: string) => call<void>("delete_skin", { id }, (p) => p.deleteSkin(id));
export const setActiveSkin = (id: string | null) => call<void>("set_active_skin", { id }, (p) => p.setActiveSkin(id));
/** Keeps the outer layer of a skin picture (base64 or a data URL) as a cosmetic. */
export const addCosmetic = (name: string, png: string) => call<Cosmetic>("add_cosmetic", { name, png }, (p) => p.addCosmetic(name, png));
export const getCosmeticDataUrl = (id: string) =>
  call<string>("get_cosmetic_png", { id }, (p) => p.cosmeticDataUrl(id)).then((png) => (png.startsWith("data:") ? png : `data:image/png;base64,${png}`));
export const renameCosmetic = (id: string, name: string) => call<void>("rename_cosmetic", { id, name }, (p) => p.renameCosmetic(id, name));
export const deleteCosmetic = (id: string) => call<void>("delete_cosmetic", { id }, (p) => p.deleteCosmetic(id));
/** Wears a cosmetic over the worn skin, in Wisp and in game (null takes it off). */
export const wearCosmetic = (id: string | null) => call<void>("wear_cosmetic", { id }, (p) => p.wearCosmetic(id));
export const fetchPlayerSkin = (username: string) =>
  call<PlayerSkin>("fetch_player_skin", { username }, () => Promise.reject(new Error("Looking up players needs the desktop app.")));
export const pickSkinFiles = () => call<SkinImport>("pick_skin_files", undefined, (p) => p.needsDesktop("Importing skin files"));
export const importSkinPaths = (files: string[]) => call<SkinImport>("import_skin_paths", { files }, (p) => p.needsDesktop("Importing skin files"));
/** The template an image tool paints, and its prompt. */
export const getSkinTemplate = (model: SkinModel) => call<SkinTemplate>("get_skin_template", { model }, (p) => p.needsDesktop("The skin template"));
/** Saves the template where the player picks; resolves with where (null if cancelled). */
export const saveSkinTemplate = (model: SkinModel) => call<string | null>("save_skin_template", { model }, (p) => p.needsDesktop("Saving the template"));
/** A skin from the image tool's painting; with `outer`, its follow-up painting of what sits on top, as the outer layer. */
export const skinFromPainting = (picture: string, model: SkinModel, outer?: string) =>
  call<string>("skin_from_painting", { picture, model, outer: outer ?? null }, (p) => p.needsDesktop("Reading paintings"));

export const exportSkin = (id: string) => call<string | null>("export_skin", { id }, (p) => p.needsDesktop("Exporting skins"));

// ── Friends (src-tauri/src/social.rs) ──
// In a plain browser, `?friends=on` stands in with made-up friends (src/data/friendsPreview.ts).

type FriendsPreview = typeof import("./friendsPreview");
const friendsPreview = <T>(use: (preview: FriendsPreview) => T | Promise<T>): Promise<T> => {
  if (!import.meta.env.DEV) return Promise.reject(new Error("Wisp only runs inside its desktop app."));
  if (typeof location === "undefined" || !new URLSearchParams(location.search).has("friends")) return Promise.reject(new Error("Friends needs the desktop app."));
  return import("./friendsPreview").then(use);
};
const social = <T>(command: string, args: Record<string, unknown> | undefined, preview: (p: FriendsPreview) => T | Promise<T>) => call<T>(command, args, () => friendsPreview(preview));

export const getSocial = () => social<SocialView>("get_social", undefined, (p) => p.view());
export const setSocialEnabled = (enabled: boolean) => social<SocialView>("set_social_enabled", { enabled }, (p) => p.change((v) => (v.enabled = enabled)));
export const setSocialProfile = (name: string, face: string | null) => social<SocialView>("set_social_profile", { name, face }, (p) => p.change((v) => (v.profile = { name, face })));
export const setShareActivity = (share: boolean) => social<SocialView>("set_share_activity", { share }, (p) => p.change((v) => (v.shareActivity = share)));
export const setAvailability = (availability: Availability) => social<SocialView>("set_availability", { availability }, (p) => p.change((v) => (v.availability = availability)));
/** The words friends see beside your status (empty takes them away). */
export const setStatusText = (text: string) => social<SocialView>("set_status_text", { text }, (p) => p.change((v) => (v.statusText = text.trim() || null)));
export const setReadReceipts = (on: boolean) => social<SocialView>("set_read_receipts", { on }, (p) => p.change((v) => (v.readReceipts = on)));
/** Who a friend code (or full key) belongs to. */
export const lookUpFriend = (code: string) => social<FriendLookup>("look_up_friend", { code }, (p) => p.lookUp(code));
export const findFriendsByName = (name: string) => social<FriendLookup[]>("find_friends_by_name", { name }, (p) => p.findByName(name));
export const setFindableByName = (on: boolean) => social<SocialView>("set_findable_by_name", { on }, (p) => p.change((v) => (v.findableByName = on)));
/** Sends a friend request to a friend code or key (someone who already asked you is accepted). */
export const addFriend = (code: string, note: string | null) => social<SocialView>("add_friend", { code, note }, (p) => p.add(code));
export const acceptFriend = (code: string) => social<SocialView>("accept_friend", { code }, (p) => p.accept(code));
export const declineFriend = (code: string) => social<SocialView>("decline_friend", { code }, (p) => p.change((v) => (v.incoming = v.incoming.filter((r) => r.code !== code))));
/** Removes a friend, or takes back a request. */
export const removeFriend = (code: string) => social<SocialView>("remove_friend", { code }, (p) => p.remove(code));
export const blockFriend = (code: string) => social<SocialView>("block_friend", { code }, (p) => p.block(code));
export const unblockFriend = (code: string) => social<SocialView>("unblock_friend", { code }, (p) => p.change((v) => (v.blocked = v.blocked.filter((b) => b.code !== code))));
export const setFriendNickname = (code: string, nickname: string) => social<SocialView>("set_friend_nickname", { code, nickname }, (p) => p.edit(code, { nickname: nickname.trim() || undefined }));
export const setFriendFavorite = (code: string, favorite: boolean) => social<SocialView>("set_friend_favorite", { code, favorite }, (p) => p.edit(code, { favorite }));
export const setFriendMuted = (code: string, muted: boolean) => social<SocialView>("set_friend_muted", { code, muted }, (p) => p.edit(code, { muted }));
/** The invite link Wisp was opened with, and each one opened while it runs. */
export function onInvite(handler: (code: string) => void): () => void {
  if (!isDesktop) {
    // "?invite=<code>" tries one in the browser preview.
    const code = new URLSearchParams(window.location.search).get("invite");
    if (code) handler(code);
    return () => {};
  }
  let stopped = false;
  const take = () => void invoke<string | null>("take_invite").then((code) => code && !stopped && handler(code), () => {});
  const stop = listen("invite", take);
  void stop.then(take);
  return () => {
    stopped = true;
    void stop.then((unlisten) => unlisten());
  };
}
export const createParty = (name: string) => social<SocialView>("create_party", { name }, (p) => p.createParty(name));
export const inviteToParty = (code: string, partyId: string) => social<SocialView>("invite_to_party", { code, partyId }, (p) => p.view());
export const joinParty = (partyId: string) => social<SocialView>("join_party", { partyId }, (p) => p.joinGroup(partyId));
export const declineParty = (partyId: string) => social<SocialView>("decline_party", { partyId }, (p) => p.change((v) => (v.invites = v.invites.filter((i) => i.party.id !== partyId))));
export const leaveParty = (partyId: string) => social<SocialView>("leave_party", { partyId }, (p) => p.change((v) => (v.groups = v.groups.filter((group) => group.id !== partyId))));
/** A group's name, picture, and whether everyone in it can invite friends (you lead it). */
export const editParty = (partyId: string, name: string, picture: string | null, open: boolean) => social<SocialView>("edit_party", { partyId, name, picture, open }, (p) => p.change((v) => (v.groups = v.groups.map((group) => (group.id === partyId ? { ...group, name, picture, open } : group)))));
/** Takes someone out of a group you lead. */
export const putOutOfParty = (partyId: string, code: string) => social<SocialView>("put_out_of_party", { partyId, code }, (p) => p.change((v) => (v.groups = v.groups.map((group) => (group.id === partyId ? { ...group, members: group.members.filter((member) => member !== code), membersShown: group.membersShown.filter((member) => member.code !== code) } : group)))));
export const declineServerInvite = (from: string, serverId: string) =>
  social<SocialView>("decline_server_invite", { from, serverId }, (p) => p.change((v) => (v.serverInvites = v.serverInvites.filter((i) => !(i.from === from && i.server.id === serverId)))));
/** A conversation's messages, oldest first; reading it marks it read. */
export const getChat = (conversation: Conversation) => social<ChatMessage[]>("get_chat", { conversation }, (p) => p.chat(conversation));
/** Sends a message: it comes back at once as sending, and its ticks move as it goes. */
export const sendChat = (conversation: Conversation, text: string, replyTo: string | null = null) => social<ChatMessage[]>("send_chat", { conversation, text, replyTo }, (p) => p.send(conversation, text, replyTo));
export const retryChat = (conversation: Conversation, id: string) => social<ChatMessage[]>("retry_chat", { conversation, id }, (p) => p.retry(conversation, id));
/** Takes one of your messages out of the conversation here. */
export const deleteChatMessage = (conversation: Conversation, id: string) => social<ChatMessage[]>("delete_chat_message", { conversation, id }, (p) => p.deleteMessage(conversation, id));
/** Says you're writing (Wisp sends it at most every few seconds). */
export const sendTyping = (conversation: Conversation) => social<void>("send_typing", { conversation }, () => undefined);
/** The conversation on screen (null when you look elsewhere): its messages are read as they come. */
export const setOpenConversation = (conversation: Conversation | null) => social<void>("set_open_conversation", { conversation }, (p) => p.open(conversation));

// Servers' chat (src-tauri/src/server_chat.rs). The chat commands above take `server:` conversations too.
/** The servers you're in, each with its chat. Works with Friends off. */
export const getServerChats = () => social<ServerChatSummary[]>("get_server_chats", undefined, (p) => p.serverChats());
export const setServerChatMuted = (conversation: Conversation, muted: boolean) => social<ServerChatSummary[]>("set_server_chat_muted", { conversation, muted }, (p) => p.muteServerChat(conversation, muted));
/** Takes a friend's or another server off the list, and deletes its chat kept here. */
export const forgetServerChat = (conversation: Conversation) => social<ServerChatSummary[]>("forget_server_chat", { conversation }, (p) => p.forgetServerChat(conversation));
/** Whether friends on a server you host can follow its chat from their Wisp. */
export const setServerChatShared = (serverId: string, shared: boolean) => social<ServerChatSummary[]>("set_server_chat_shared", { serverId, shared }, (p) => p.shareServerChat(serverId, shared));
/** Whether a player may write on a server you host from their Wisp. */
export const setServerChatSilenced = (serverId: string, name: string, silenced: boolean) => social<ServerChatSummary[]>("set_server_chat_silenced", { serverId, name, silenced }, (p) => p.silenceOnServer(serverId, name, silenced));

/** Joins a friend's server: matches their instance, connects, and starts the game. Resolves with the instance playing it. */
export const joinFriendServer = (code: string, serverId: string) => social<string>("join_friend_server", { code, serverId }, () => Promise.reject(new Error("Joining needs the desktop app.")));
/** The last steps of joins, for "Copy details" when one fails. */
export const getJoinLog = () => call<string[]>("get_join_log", undefined, () => Promise.resolve([]));

/** The made-up friends' own events, where the desktop app's come from Rust. */
function previewEvents(listen: (preview: FriendsPreview) => () => void): () => void {
  const stop = friendsPreview(listen).catch(() => () => {});
  return () => void stop.then((unlisten) => unlisten());
}

/** Calls `handler` when the servers you're in change: one comes up, who's on, a new line. */
export function onServerChats(handler: () => void): () => void {
  if (!isDesktop) return previewEvents((p) => p.onServerChats(handler));
  const stop = listen<null>("server-chats", () => handler());
  return () => void stop.then((unlisten) => unlisten());
}

/** Calls `handler` with each chat message's conversation as it arrives (or a receipt moves its ticks). */
export function onChat(handler: (conversation: Conversation) => void): () => void {
  if (!isDesktop) return previewEvents((p) => p.onChat(handler));
  const stop = listen<Conversation>("chat", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** Calls `handler` while a friend writes. */
export function onTyping(handler: (typing: TypingEvent) => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen<TypingEvent>("typing", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

// ── Notifications (src-tauri/src/notifications.rs) ──

const noNotifications = (): Promise<NotificationList> => (typeof location !== "undefined" && new URLSearchParams(location.search).has("friends") ? friendsPreview((p) => p.notifications()) : Promise.resolve({ items: [], unread: 0 }));
export const getNotifications = () => call<NotificationList>("get_notifications", undefined, noNotifications);
export const markNotificationRead = (id: string) => call<NotificationList>("mark_notification_read", { id }, () => friendsPreview((p) => p.markRead(id)).catch(noNotifications));
export const markAllNotificationsRead = () => call<NotificationList>("mark_all_notifications_read", undefined, () => friendsPreview((p) => p.markAllRead()).catch(noNotifications));
export const dismissNotification = (id: string) => call<NotificationList>("dismiss_notification", { id }, () => friendsPreview((p) => p.dismiss(id)).catch(noNotifications));
export const clearNotifications = () => call<NotificationList>("clear_notifications", undefined, () => friendsPreview((p) => p.clear()).catch(noNotifications));
/** A desktop notification, to check they show. */
export const testDesktopNotification = () => call<void>("test_desktop_notification", undefined, () => Promise.reject(new Error("Desktop notifications need the desktop app.")));

/** Calls `handler` with each new notification, and whenever the list changes. */
// ── The same setup as a friend (src-tauri/src/setups.rs) ──

export const getSetups = () => call<SetupsView>("get_setups", undefined, (p) => p.setups());
/** Shares an instance with exactly these friends; none stops sharing it. */
export const shareSetup = (instanceId: string, codes: string[]) => call<SetupsView>("share_setup", { instanceId, codes }, (p) => p.shareSetup(instanceId, codes));
/** Makes an instance that follows a friend's, in the background. Resolves to the install job's id. */
export const takeSetup = (from: string, id: string) => call<string>("take_setup", { from, id }, (p) => p.needsDesktop("Setting it up"));
/** Turns a setup down, or stops following it (the instance stays). */
export const leaveSetup = (from: string, id: string) => call<SetupsView>("leave_setup", { from, id }, (p) => p.leaveSetup(from, id));
/** Brings a friend's changes in now instead of at the next Play. */
export const bringSetup = (instanceId: string) => call<SetupsView>("bring_setup", { instanceId }, (p) => p.bringSetup(instanceId));

export function onSetupsChange(handler: () => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen("setups", () => handler());
  return () => void stop.then((unlisten) => unlisten());
}

export function onNotification(handler: (event: NotificationEvent) => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen<NotificationEvent>("notification", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

// ── The connection log (src-tauri/src/connections.rs) ──

/** A hosted server's connection log (its ways in, who asked to join, reports), or with null, this player's joins. Oldest first. */
export const getConnectionLog = (serverId: string | null) => call<NetEntry[]>("get_connection_log", { serverId }, (p) => p.connectionLog(serverId));
/** Reports players sent about one of your servers, oldest first. */
export const getReceivedReports = (serverId: string) => call<ReceivedReport[]>("get_received_reports", { serverId }, (p) => p.receivedReports());
/** A failed join's report, with who it can go to. */
export const getJoinReport = (id: string) => call<JoinReportView>("get_join_report", { id }, (p) => p.joinReport(id));
/** Sends a failed join's report to whoever runs the server. Resolves with who got it. */
export const sendJoinReport = (id: string) => call<string>("send_join_report", { id }, () => new Promise((resolve) => setTimeout(() => resolve("Tejas"), 600)));

/** Calls `handler` with each new connection log entry. */
export function onConnectionEntry(handler: (entry: NetEntry) => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen<NetEntry>("connections", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** Calls `handler` as joining a friend's server goes along. */
export function onJoinProgress(handler: (progress: JoinProgress) => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen<JoinProgress>("join", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

// ── Servers hosted on this computer (src-tauri/src/hosting.rs) ──

const hostingNeedsDesktop = () => Promise.reject(new Error("Hosting a server needs the desktop app."));
export const getHostedServers = () => call<HostedView[]>("get_hosted_servers", undefined, (p) => p.hostedServers());
// Watching a server's world (see src/spectate/view.ts).
export const spectateOpen = (id: string, dimension: string) => call<Opened>("spectate_open", { id, dimension }, (p) => p.spectate("open", { dimension }).then((answer) => answer.json()));
export const spectateChunks = (id: string, dimension: string, chunks: Want[]) => call<ArrayBuffer>("spectate_chunks", { id, dimension, chunks }, (p) => p.spectate("chunks", { dimension, chunks }).then((answer) => answer.arrayBuffer()));
export const spectateNow = (id: string) => call<Now>("spectate_now", { id }, (p) => p.spectate("now", {}).then((answer) => answer.json()));
/** A player's skin, if one is known: a PNG in base64. */
export const spectateSkin = (name: string) => call<{ png: string; model: SkinModel } | null>("spectate_skin", { name }, () => Promise.resolve(null));
export const getHostedServer = (id: string) => call<HostedView>("get_hosted_server", { id }, (p) => p.hostedServer(id));
export const createHostedServer = (request: NewHostedServer) => call<HostedView>("create_hosted_server", { request }, hostingNeedsDesktop);
export const updateHostedServer = (id: string, changes: ServerChanges) => call<HostedView>("update_hosted_server", { id, changes }, hostingNeedsDesktop);
export const deleteHostedServer = (id: string) => call<void>("delete_hosted_server", { id }, hostingNeedsDesktop);
export const openServerFolder = (id: string) => call<void>("open_server_folder", { id }, hostingNeedsDesktop);
export const startHostedServer = (id: string) => call<HostedView>("start_hosted_server", { id }, hostingNeedsDesktop);
export const stopHostedServer = (id: string) => call<HostedView>("stop_hosted_server", { id }, hostingNeedsDesktop);
export const restartHostedServer = (id: string) => call<HostedView>("restart_hosted_server", { id }, hostingNeedsDesktop);
export const agreeServerEula = (id: string) => call<HostedView>("agree_server_eula", { id }, hostingNeedsDesktop);
export const sendServerCommand = (id: string, command: string) => call<void>("send_server_command", { id, command }, hostingNeedsDesktop);
export const getServerConsole = (id: string) => call<ConsoleLine[]>("get_server_console", { id }, (p) => p.serverConsole());
export const getServerProperties = (id: string) => call<[string, string][]>("get_server_properties", { id }, (p) => p.serverProperties());
export const setServerProperties = (id: string, values: [string, string][]) => call<[string, string][]>("set_server_properties", { id, values }, hostingNeedsDesktop);
export const getServerPlayers = (id: string) => call<ServerPlayers>("get_server_players", { id }, (p) => p.serverPlayers());
export const setServerPlayer = (id: string, list: PlayerList, name: string, add: boolean) => call<ServerPlayers>("set_server_player", { id, list, name, add }, (p) => p.setServerPlayer(list, name, add));
/** Gives a player a role, changes theirs, or takes it away (role null). */
export const setServerMember = (id: string, name: string, role: string | null, friend: string | null = null) =>
  call<RolesChanged>("set_server_member", { id, name, role, friend }, (p) => p.setServerMember(id, name, role, friend));
/** Sets the server's roles (a new one has no id yet). */
export const setServerRoles = (id: string, rolesSent: { id?: string; name: string; powers: RolePower[] }[]) =>
  call<RolesChanged>("set_server_roles", { id, rolesSent }, (p) => p.setServerRoles(id, rolesSent));
/** Friends' servers we have a role on. */
export const getModeratedServers = () => call<ModeratedServer[]>("get_moderated_servers", undefined, (p) => p.moderatedServers());
/** Asks a friend's Wisp to do something on their server (or, with "look", how it is). */
export const moderateServer = (host: string, serverId: string, action: ModAction) => call<ModView>("moderate_server", { host, serverId, action }, (p) => p.moderateServer(action));
/** The mods on a server that would keep phones out. */
export const checkPhones = (id: string) => call<string[]>("check_phones", { id }, (p) => p.checkPhones());
/** Lets phones and tablets in, or not any more. */
export const setPhones = (id: string, on: boolean) => call<HostedView>("set_phones", { id, on }, (p) => p.setPhones(id, on));
/** The Wisp phone app: which phones are linked, and the code that links one. */
export const getCompanion = () => call<CompanionView>("get_companion", undefined, (p) => p.companion());
export const newCompanionCode = () => call<CompanionCode>("new_companion_code", undefined, (p) => p.companionCode());
export const forgetCompanionCode = () => call<void>("forget_companion_code", undefined, () => Promise.resolve());
export const unlinkCompanion = (id: string) => call<CompanionView>("unlink_companion", { id }, (p) => p.unlinkCompanion(id));
export function onCompanion(handler: () => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen("companion", handler);
  return () => void stop.then((unlisten) => unlisten());
}

/** The codes phones scan to join. */
export const getPhoneCode = (id: string) => call<PhoneCodes | null>("get_phone_code", { id }, (p) => p.phoneCode());
/** The newest Minecraft version phones can join servers on now. */
export const getPhonesVersion = () => call<string>("get_phones_version", undefined, () => Promise.resolve("26.3"));
/** Sets Simple Voice Chat up: its port, a playit address for it, its settings. */
export const setUpVoiceChat = (id: string) => call<HostedView>("set_up_voice_chat", { id }, (p) => p.setUpVoiceChat(id));
/** "Not now": Wisp doesn't ask about voice chat on this server again. */
export const dismissVoiceChat = (id: string) => call<HostedView>("dismiss_voice_chat", { id }, (p) => p.dismissVoiceChat(id));
export const removeVoiceChat = (id: string) => call<HostedView>("remove_voice_chat", { id }, hostingNeedsDesktop);
export const setServerWorld = (id: string, source: { instanceId: string; folder: string }) => call<HostedView>("set_server_world", { id, source }, hostingNeedsDesktop);
export const getServerBackups = (id: string) => call<RestorePoint[]>("get_server_backups", { id }, () => Promise.resolve([]));
export const backUpServer = (id: string) => call<RestorePoint>("back_up_server", { id }, hostingNeedsDesktop);
export const restoreServerBackup = (id: string, backup: string) => call<void>("restore_server_backup", { id, backup }, hostingNeedsDesktop);
/** Starts the game straight into one of your servers. Resolves with the instance playing it. */
export const playHostedServer = (id: string) => call<string>("play_hosted_server", { id }, hostingNeedsDesktop);
export const inviteToServer = (id: string, code: string) => call<HostedView>("invite_to_server", { id, code }, hostingNeedsDesktop);
/** Finds the server a join code belongs to. */
export const lookUpServerCode = (code: string) =>
  call<CodeLookup>("look_up_server_code", { code }, () =>
    Promise.resolve({
      code: "WISP-7K2M-9QXA-4F2P",
      server: { name: "Preview island", gameVersion: "26.3", loader: "fabric", software: null, addresses: ["salmon-crop.gl.joinmc.link"], online: true, players: 2, maxPlayers: 10, mods: 40, at: Date.now() },
    }),
  );
/** Joins a server by its join code, mods and skin along. */
export const joinServerCode = (code: string, allowHostFiles = false) => call<AddressJoin>("join_server_code", { code, allowHostFiles }, hostingNeedsDesktop);
/** Joins a server hosted with Wisp by its address, its mods and your skin along. */
export const joinServerAddress = (address: string, allowHostFiles = false) => call<AddressJoin>("join_server_address", { address, allowHostFiles }, () => Promise.resolve({ kind: "plain" } as const));
/** Adds plugin or mod files (and data packs) to a server: the ones given, or picked now. */
export const addServerFiles = (id: string, files: string[] | null = null) => call<string[]>("add_server_files", { id, files }, hostingNeedsDesktop);
/** Makes a server from a modpack file (it becomes the server's instance on its first start). */
export const createServerFromModpack = (request: { path: string; name: string; properties: [string, string][]; eula: boolean; public?: boolean; listIcon?: string | null }) =>
  call<HostedView>("create_server_from_modpack", { request }, hostingNeedsDesktop);
export const putBackServerMod = (id: string, file: string) => call<HostedView>("put_back_server_mod", { id, file }, hostingNeedsDesktop);
/** Asks for a picture and makes it an icon (a PNG data URL) to show before saving; null when cancelled. */
export const pickServerIcon = () => call<string | null>("pick_server_icon", undefined, (p) => p.pickServerIcon());
/** A picture dropped on the page, as an icon. */
export const readServerIcon = (path: string) => call<string>("read_server_icon", { path }, hostingNeedsDesktop);
export const getServerLook = (id: string) => call<ServerLookView>("get_server_look", { id }, (p) => p.serverLook());
export const setServerLook = (id: string, look: ServerLook) => call<ServerLookView>("set_server_look", { id, motd: look.motd, icon: look.icon }, (p) => p.setServerLook(look));
/** Minecraft's letters, from the copy of the game that's here (null without one). */
export const getGameLetters = (version: string | null) => call<GameLetters | null>("get_game_letters", { version }, (p) => p.gameLetters());
export const getServerSoftwareVersions = (software: ServerSoftware) => call<string[]>("get_server_software_versions", { software }, () => Promise.resolve(["26.3", "1.21.11", "1.21.4"]));
export const getServerContent = (id: string) => call<ServerContentView>("get_server_content", { id }, (p) => p.serverContent());
export const searchServerContent = (id: string, query: string, offset = 0, sort: SearchSort = "relevance", categories: string[] = []) =>
  call<SearchResults>("search_server_content", { id, query, offset, sort, categories }, (p) =>
    p.search({ source: "modrinth", query, projectType: "mod", sort, loaders: [], categories, gameVersion: null, environment: null, offset, limit: 24 }),
  );
export const getServerContentUpdates = (id: string) => call<ServerContentUpdate[]>("get_server_content_updates", { id }, () => Promise.resolve([]));
/** Installs newer builds: of these files, or of everything. */
export const updateServerContent = (id: string, files: string[] | null = null) => call<ServerContentView>("update_server_content", { id, files }, hostingNeedsDesktop);
/** Adds a plugin or mod (with what it needs): to the server, or to its instance so players get it too. */
export const installServerContent = (id: string, projectId: string) => call<ContentAdded>("install_server_content", { id, projectId }, hostingNeedsDesktop);
/** Changes what a stopped server runs: Paper and its kin for plugins, a loader for mods, or plain Minecraft. */
export const setServerPlatform = (id: string, platform: ServerPlatform) => call<HostedView>("set_server_platform", { id, platform }, hostingNeedsDesktop);
export const setServerContentEnabled = (id: string, file: string, enabled: boolean) => call<ServerContentView>("set_server_content_enabled", { id, file, enabled }, hostingNeedsDesktop);
export const removeServerContent = (id: string, file: string) => call<ServerContentView>("remove_server_content", { id, file }, hostingNeedsDesktop);
/** A playit tunnel and address for the server (builds that run playit's agent). */
export const setUpServerAddress = (id: string) => call<HostedView>("set_up_server_address", { id }, (p) => p.setUpServerAddress(id));
export const checkServerAddress = (id: string) => call<AddressCheck>("check_server_address", { id }, (p) => p.checkServerAddress());

// ── playit.gg (src-tauri/src/playit.rs) ──

export const getPlayit = () => call<PlayitView>("get_playit", undefined, (p) => p.playit());
/** Everything on the linked playit account. */
export const getPlayitAccount = () => call<PlayitAccount>("get_playit_account", undefined, (p) => p.playitAccount());
/** Removes an address from the account, to make room. */
export const removePlayitTunnel = (id: string) => call<void>("remove_playit_tunnel", { id }, (p) => p.removePlayitTunnel(id));
export const reconnectPlayit = () => call<void>("reconnect_playit", undefined, () => new Promise((resolve) => window.setTimeout(resolve, 900)));
/** A new playit address in place of the one the server has. */
export const renewServerAddress = (id: string) => call<HostedView>("renew_server_address", { id }, (p) => p.setUpServerAddress(id));
/** No public address, until it's asked for again. */
export const leaveServerPrivate = (id: string) => call<HostedView>("leave_server_private", { id }, (p) => p.leaveServerPrivate(id));
/** Opens playit's page to link this computer; resolves with the page's address (none when it's linked and works). */
export const linkPlayit = () => call<string>("link_playit", undefined, (p) => p.linkPlayit());
export const unlinkPlayit = () => call<void>("unlink_playit", undefined, () => Promise.resolve());
export function onPlayit(handler: (event: PlayitEvent) => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen<PlayitEvent>("playit", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** Calls `handler` whenever a hosted server changes, with what changed. */
export function onHostingChange(handler: (change: HostingChange) => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen<HostingChange>("hosting", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** Calls `handler` whenever friends change. */
export function onSocialChange(handler: () => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen<null>("social", () => handler());
  return () => void stop.then((unlisten) => unlisten());
}

// ── Pictures from Wisp's data folder, served by the wisp:// protocol (src-tauri/src/protocol.rs) ──

const PROTOCOL = typeof navigator !== "undefined" && /Windows/.test(navigator.userAgent) ? "http://wisp.localhost" : "wisp://localhost";
const encodePath = (path: string) => path.split("/").map(encodeURIComponent).join("/");

/** A picture in the data folder (a world icon, a screenshot), whole. `version` busts the cache when it changes. */
export function fileUrl(path: string, version: number | string = 0): string {
  return `${PROTOCOL}/file/${encodePath(path)}?v=${version}`;
}

/** A JPEG thumbnail of a picture in the data folder, at most `width` pixels wide. */
export function thumbUrl(path: string, width: number, version: number | string = 0): string {
  return `${PROTOCOL}/thumb/${width}/${encodePath(path)}?v=${version}`;
}


/** Calls `handler` whenever the journal changes (a session ended, a note was added…). */
export function onJournalChange(handler: () => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen("journal", () => handler());
  return () => void stop.then((unlisten) => unlisten());
}

export type FileDrop = { type: "over"; paths: string[] } | { type: "drop"; paths: string[] } | { type: "leave" };

/** Files dragged over or dropped on the window (desktop only: the browser preview has no paths). */
export function onFileDrop(handler: (drop: FileDrop) => void): () => void {
  if (!isDesktop) return () => {};
  let known: string[] = [];
  const stop = getCurrentWebview().onDragDropEvent((event) => {
    const payload = event.payload;
    if (payload.type === "enter") {
      known = payload.paths;
      handler({ type: "over", paths: known });
    } else if (payload.type === "drop") {
      handler({ type: "drop", paths: payload.paths });
    } else if (payload.type === "leave") {
      handler({ type: "leave" });
    }
  });
  return () => void stop.then((unlisten) => unlisten());
}

/** Calls `handler` for every modpack install update; returns a function that stops listening. */
export function onInstallEvent(handler: (event: InstallEvent) => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen<InstallEvent>("install", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

// ── Servers ──

/** Each server's status, in the order asked (from memory if asked in the last minute, unless `refresh`). */
export const getServerStatuses = (addresses: string[], refresh = false) =>
  call<ServerStatus[]>("get_server_statuses", { addresses, refresh }, (p) => p.serverStatuses(addresses));
export const getPublicServers = () => call<PublicServer[]>("get_public_servers", undefined, (p) => p.publicServers());
export const addServer = (instanceId: string, name: string, address: string) =>
  call<SavedServer>("add_server", { instanceId, name, address }, (p) => p.addServer(instanceId, name, address));
export const removeServer = (instanceId: string, address: string) => call<void>("remove_server", { instanceId, address }, (p) => p.removeServer(instanceId, address));

// ── Settings shared between instances ──

/** Ids of the instances that keep their own settings instead of sharing them. */
export const getInstancesKeepingSettings = () => call<string[]>("get_instances_keeping_settings", undefined, () => Promise.resolve([]));
export const setInstanceKeepsSettings = (id: string, keep: boolean) =>
  call<void>("set_instance_keeps_settings", { id, keep }, (p) => p.needsDesktop("Keeping an instance's settings apart"));
/** Gives every other instance all of this one's settings, from their next start. Returns how many settings. */
export const shareInstanceSettings = (id: string) => call<number>("share_instance_settings", { id }, (p) => p.needsDesktop("Sharing an instance's settings"));

// ── Fixes ──

export const undoFix = (entryId: string) => call<void>("undo_fix", { entryId }, (p) => p.needsDesktop("Undoing a fix"));
/** Does a fix Wisp offered; returns its journal entry, for Undo. */
export const applyFix = (instanceId: string, action: FixOffer["action"]) => call<string | null>("apply_fix", { instanceId, action }, (p) => p.needsDesktop("Fixing"));

/** Calls `handler` when Wisp fixes (or finds) problems with an instance. */
export function onFixed(handler: (event: FixedEvent) => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen<FixedEvent>("fixed", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** Calls `handler` for every launch update; returns a function that stops listening. */
export function onLaunchEvent(handler: (event: LaunchEvent) => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen<LaunchEvent>("launch", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/**
 * A tester build: made for a closed group of people who own Minecraft, with offline accounts on.
 * Never released. It updates from a tester channel of its own, never from the public one (which
 * would take offline accounts away).
 */
export const testerBuild = import.meta.env.VITE_WISP_TESTER === "1";
/** This tester build's number, when it has one (tester builds made before tester updates don't). */
export const testerBuildNumber = testerBuild ? (import.meta.env.VITE_WISP_TESTER_BUILD ?? null) : null;

/** This tester build's code, to invite someone with; null outside tester builds. */
export const getTesterCode = () => call<string | null>("get_tester_code", undefined, (p) => p.testerCode());

/** Whether text could be a tester code: WISP- (or not) and 24 letters and digits, dashes anywhere. */
export function looksLikeTesterCode(text: string): boolean {
  let symbols = text.toUpperCase().replace(/[^0-9A-Z]/g, "");
  if (symbols.length === 28 && symbols.startsWith("WISP")) symbols = symbols.slice(4);
  return /^[0-9A-TV-Z]{24}$/.test(symbols);
}

/**
 * Switches this copy of Wisp to tester builds with a tester code: the code is checked against the
 * tester feed, then the newest tester build downloads and installs in this one's place. Wisp has to
 * restart after; on Windows the installer does that itself.
 */
export function joinTesterBuilds(code: string, onProgress: (done: number, total: number | null) => void): Promise<void> {
  if (!isDesktop) return browserPreview().then((p) => p.joinTesterBuilds(code, onProgress));
  const channel = new Channel<{ done: number; total: number | null }>();
  channel.onmessage = (progress) => onProgress(progress.done, progress.total);
  return invoke<void>("join_tester_builds", { code, onProgress: channel });
}

/** How a version reads to people: "0.1.9", or "tester build 145" for a tester build's "0.1.8+145". */
export function versionLabel(version: string): string {
  const build = /\+(\d+)$/.exec(version);
  return testerBuild && build ? `tester build ${build[1]}` : version;
}
/** Developer and tester builds can make offline accounts; public releases need Microsoft sign-in. */
export const canAddOfflineAccounts = import.meta.env.DEV || testerBuild;

/** Opens a web page in the default browser (never inside Wisp's own window). */
export function openExternal(url: string): Promise<void> {
  if (isDesktop) return openUrl(url);
  window.open(url, "_blank", "noopener");
  return Promise.resolve();
}

export function modrinthUrl(project: Pick<Project, "projectType" | "slug">): string {
  return `https://modrinth.com/${project.projectType}/${project.slug}`;
}

/** Where a project lives on the web: its Modrinth page, or its CurseForge one. */
export function projectUrl(project: Pick<ProjectDetails, "id" | "projectType" | "slug" | "title" | "links">): { site: string; url: string } {
  if (project.id.startsWith("curseforge:")) {
    const page = project.links.find((link) => link.label === "CurseForge")?.url;
    return { site: "CurseForge", url: page ?? `https://www.curseforge.com/minecraft/search?search=${encodeURIComponent(project.title)}` };
  }
  return { site: "Modrinth", url: modrinthUrl(project) };
}

// ── Cloud sync ──

export const getSync = () => call<SyncOverview>("get_sync", undefined, (p) => p.sync());
/** The cloud folders on this computer (iCloud Drive, OneDrive...), the likeliest first. */
export const getSyncFolders = () => call<CloudFolder[]>("get_sync_folders", undefined, (p) => p.syncFolders());
/** Lets the player pick any folder; null when they cancelled. */
export const pickSyncFolder = () => call<string | null>("pick_sync_folder", undefined, (p) => p.pickSyncFolder());
/** Turns sync on with a cloud folder (Wisp's folder goes inside it) and syncs. */
export const startSync = (path: string) => call<SyncOverview>("start_sync", { path }, (p) => p.startSync());
export const stopSync = () => call<SyncOverview>("stop_sync", undefined, (p) => p.stopSync());
export const syncNow = () => call<SyncOverview>("sync_now", undefined, (p) => p.syncNow());
export const resolveSync = (key: string, resolution: SyncResolution) => call<SyncOverview>("resolve_sync", { key, resolution }, (p) => p.settleSyncItem(key));
export const bringSyncItem = (key: string) => call<SyncOverview>("bring_sync_item", { key }, (p) => p.settleSyncItem(key));
export const removeSyncItem = (key: string) => call<SyncOverview>("remove_sync_item", { key }, (p) => p.dropSyncItem(key));
export const openSyncFolder = () => call<void>("open_sync_folder", undefined, () => Promise.resolve());
/** Just before Play: brings the newest copy and says what to decide first. */
export const checkLaunch = (instanceId: string) =>
  call<LaunchCheck>("check_launch", { instanceId }, (p) => p.launchCheck());

/** Whenever sync finishes something (with where everything stands now). */
export function onSyncChange(handler: (overview: SyncOverview) => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen<SyncOverview>("sync", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** What's moving right now, as it moves (null when it's done). */
export function onSyncActivity(handler: (activity: SyncActivity | null) => void): () => void {
  if (!isDesktop) {
    // The preview acts one out when its URL asks for it (?sync=syncing), and is silent otherwise.
    const stop = browserPreview().then((p) => p.onSyncActivity(handler), () => () => {});
    return () => void stop.then((end) => end());
  }
  const stop = listen<SyncActivity | null>("sync-activity", (event) => handler(event.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** What turning sync on with a folder would move, and whether it would work. Writes nothing. */
export const planSync = (path: string) => call<SyncPlan>("plan_sync", { path }, (p) => p.planSync(path));
/** The versions of a world or instance the cloud holds, newest first. */
export const getSyncHistory = (key: string) => call<SyncVersion[]>("get_sync_history", { key }, (p) => p.syncHistory(key));
/**
 * Brings an older version back. A world comes back beside the current one with `asCopy`, or
 * replaces it everywhere; an instance always goes back everywhere.
 */
export const restoreSyncVersion = (key: string, commit: string, asCopy: boolean) =>
  call<SyncOverview>("restore_sync_version", { key, commit, asCopy }, (p) => p.restoreSyncVersion(key, commit, asCopy));
/** Reads every file in the sync folder, and writes damaged ones again. Slow. */
export const checkSync = () => call<SyncCheck>("check_sync", undefined, (p) => p.checkSync());
/** The clouds this build can sign in to without their app (none in most builds). */
export const getSyncSignIns = () => call<SyncSignIn[]>("get_sync_sign_ins", undefined, (p) => p.syncSignIns());
export const signInSync = (kind: SyncSignIn["kind"]) => call<SyncOverview>("sign_in_sync", { kind }, (p) => p.startSync());

// ── An instance's own page (src-tauri/src/instance_page.rs) ──

/** Everything in an instance, named (Modrinth's names where it knows the files). */
export const getInstanceItems = (id: string) => call<InstanceItem[]>("get_instance_items", { id }, (p) => p.instanceItems(id));
export const getInstanceUpdates = (id: string) => call<ItemUpdate[]>("get_instance_updates", { id }, (p) => p.instanceUpdates(id));
/** Turns a mod or pack on or off; resolves to where its file is now. */
export const setItemEnabled = (id: string, file: string, enabled: boolean) =>
  call<string>("set_item_enabled", { id, file, enabled }, (p) => p.needsDesktop("Turning mods on and off"));
export const removeItem = (id: string, file: string, name: string) => call<RemovedItem>("remove_item", { id, file, name }, (p) => p.needsDesktop("Removing mods"));
export const putBackItem = (id: string, removedId: string) => call<string>("put_back_item", { id, removedId }, (p) => p.needsDesktop("Putting mods back"));
export const installItemVersion = (id: string, file: string, versionId: string) =>
  call<InstalledContent[]>("install_item_version", { id, file, versionId }, (p) => p.needsDesktop("Changing versions"));
export const updateAllItems = (id: string) => call<UpdatedAll>("update_all_items", { id }, (p) => p.needsDesktop("Updating mods"));
export const getInstanceStats = (id: string) => call<InstanceStats>("get_instance_stats", { id }, () => Promise.resolve({ playtimeMs: 0, sessions: 0 }));
export const getLocalSettings = (id: string) => call<LocalSettings>("get_local_settings", { id }, () => Promise.resolve({}));
export const setLocalSettings = (id: string, settings: LocalSettings) =>
  call<void>("set_local_settings", { id, settings }, (p) => p.needsDesktop("Instance settings"));
export const setInstanceMemory = (id: string, memoryMb: number | null) =>
  call<Instance>("set_instance_memory", { id, memoryMb }, (p) => p.setInstanceMemory(id, memoryMb));
/** What an instance's next start gets for memory, and where that comes from. */
export const getInstanceMemory = (id: string) => call<InstanceMemory>("get_instance_memory", { id }, (p) => p.instanceMemory(id));
/** Whether a pack's mods (or a server's) are kept away from the player's files. */
export const getFence = (whose: "instance" | "server", id: string) => call<FenceView>("get_fence", { whose, id }, (p) => p.fence());
export const setFence = (whose: "instance" | "server", id: string, on: boolean) => call<FenceView>("set_fence", { whose, id, on }, (p) => p.setFence(on));
/** Lets it use a folder that a link in its own leads to. */
export const letFenceLink = (whose: "instance" | "server", id: string, folder: string) => call<FenceView>("let_fence_link", { whose, id, folder }, (p) => p.letFenceLink(folder));
export const setInstanceJava = (id: string, javaMajor: number | null) =>
  call<Instance>("set_instance_java", { id, javaMajor }, (p) => p.needsDesktop("Instance settings"));
export const planInstanceMove = (id: string, gameVersion: string, loader: Loader) =>
  call<MovePlan>("plan_instance_move", { id, gameVersion, loader }, (p) => p.needsDesktop("Changing versions"));
/** How many of its mods have a build for the newest Minecraft; null when it's on it already. */
export const getNextVersion = (id: string) => call<Readiness | null>("get_next_version", { id }, (p) => p.nextVersion(id));
export const moveInstance = (id: string, gameVersion: string, loader: Loader, loaderVersion: string | null) =>
  call<MovedInstance>("move_instance", { id, gameVersion, loader, loaderVersion }, (p) => p.needsDesktop("Changing versions"));
export const duplicateInstance = (id: string, name: string, withWorlds: boolean) =>
  call<Instance>("duplicate_instance", { id, name, withWorlds }, (p) => p.needsDesktop("Copying instances"));
/** Resolves to null when the save dialog was closed. */
export const exportInstance = (id: string, options: ExportOptions) =>
  call<ExportedFile | null>("export_instance", { id, options }, (p) => p.needsDesktop("Exporting modpacks"));
export const getInstanceLogs = (id: string) => call<LogFile[]>("get_instance_logs", { id }, () => Promise.resolve([]));
export const readInstanceLog = (id: string, name: string) => call<string>("read_instance_log", { id, name }, (p) => p.needsDesktop("Reading logs"));
export const checkPackUpdates = (id: string) => call<PackUpdates>("check_pack_updates", { id }, () => Promise.resolve({ sameGame: null, newerGame: null }));
export const updateInstancePack = (id: string, versionId: string, gameVersions: string[]) =>
  call<PackUpdated>("update_instance_pack", { id, versionId, gameVersions }, (p) => p.needsDesktop("Updating modpacks"));

// ── Complete application logs (src-tauri/src/logs.rs) ──

/** Available local calendar days containing logs, newest first. */
export const getAppLogDays = (utcOffsetMinutes: number) =>
  call<AppLogDay[]>("get_app_log_days", { utcOffsetMinutes }, (p) => p.appLogDays(utcOffsetMinutes));

/** Queries log entries matching filters, ordered oldest → newest for live tail display. */
export const queryAppLogs = (query: AppLogQuery) =>
  call<AppLogPage>("query_app_logs", { query }, (p) => p.queryAppLogs(query));

export const getAppLogUsage = () =>
  call<AppLogUsage>("get_app_log_usage", undefined, (p) => p.appLogUsage());

/** Exports matching entries via the system save dialog. Resolves to null when cancelled. */
export const exportAppLog = (query: AppLogQuery, format: "txt" | "jsonl", label?: string) =>
  call<string | null>("export_app_log", { query, format, label }, (p) => p.needsDesktop("Exporting logs"));

/** Clears all logs, or only entries inside `[startMs, endMs)`. Returns bytes freed. */
export const clearAppLogs = (startMs?: number | null, endMs?: number | null) =>
  call<number>("clear_app_logs", { startMs: startMs ?? null, endMs: endMs ?? null }, (p) => p.clearAppLogs(startMs ?? null, endMs ?? null));

export const openLogsFolder = () =>
  call<void>("open_logs_folder", undefined, (p) => p.needsDesktop("Opening the logs folder"));

/** Sends a batch of UI/frontend events to Wisp's unified log. */
export const recordUiLog = (entries: UiLogInput[]) =>
  call<void>("record_ui_log", { entries }, (p) => p.recordUiLog(entries));

/** Calls `handler` with each batch of newly recorded log entries. */
export function onAppLog(handler: (entries: AppLogEntry[]) => void): () => void {
  if (!isDesktop) return () => {};
  const stop = listen<AppLogEntry[]>("app-log", (event) => handler(event.payload));
  // Entries are only sent while someone's looking.
  void invoke("watch_app_logs", { on: true });
  return () => {
    void invoke("watch_app_logs", { on: false });
    void stop.then((unlisten) => unlisten());
  };
}

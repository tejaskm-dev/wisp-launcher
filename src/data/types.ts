// Mirrors the types in crates/wisp-core. Keep both sides in step until the TypeScript side is generated.

export type PageId =
  | "home"
  | "instances"
  | "worlds"
  | "discover"
  | "screenshots"
  | "journal"
  | "timeline"
  | "servers"
  | "skins"
  | "friends"
  | "sync"
  | "settings"
  | "project"
  | "world"
  | "instance"
  | "hosted";

export interface Account {
  id: string;
  /** Minecraft username. */
  name: string;
  uuid: string;
  /** Offline accounts play singleplayer and offline-mode servers only. */
  kind: "offline" | "microsoft";
}

/** How far a Microsoft sign-in is: in the browser, then Xbox's and Minecraft's own checks. */
export interface SignInProgress {
  stage: "browser" | "xbox" | "minecraft";
  /** The page that opened, in case the browser didn't. */
  page: string;
}

/** Why a sign-in stopped. `kind` is null when it's this computer's doing. */
export interface SignInStopped {
  kind:
    | "cancelled"
    | "timed-out"
    | "not-approved"
    | "not-registered"
    | "no-xbox"
    | "xbox-terms"
    | "country"
    | "age"
    | "child"
    | "blocked"
    | "no-game"
    | "no-name"
    | "expired"
    | "offline"
    | "busy"
    | null;
  message: string;
}

export interface DeviceInfo {
  name: string;
  os: string;
}

export type Loader = "vanilla" | "fabric" | "quilt" | "forge" | "neoforge";

export interface Instance {
  id: string;
  name: string;
  gameVersion: string;
  loader: Loader;
  loaderVersion: string | null;
  /** Unix time in milliseconds. */
  created: number;
  lastPlayed: number | null;
  /** "wisp:<n>" for a built-in icon, or an image URL (a modpack's icon). */
  icon: string | null;
  modpack: ModpackOrigin | null;
  /** Memory for this instance in MB, instead of the one in Settings (Wisp's fixes set it). */
  memoryMb?: number | null;
  /** A newer Java than Minecraft asks for, when a mod needs one. */
  javaMajor?: number | null;
  /** Its mods and packs are put away until it's played again (crates/wisp-core/src/resting.rs). */
  resting?: Resting;
}

export interface Resting {
  /** Unix milliseconds. */
  since: number;
  files: number;
  /** Of those, the mods that are turned on. */
  mods: number;
  /** What bringing them back downloads at most. */
  size: number;
}

/** What resting did. */
export interface Rested {
  freed: number;
  files: number;
  /** Mods and packs that stayed because Modrinth doesn't have them. */
  kept: string[];
}

/** An instance's memory as its next start will have it (src-tauri/src/instance_page.rs). */
export interface InstanceMemory {
  /** What the game gets, in MB. */
  mb: number;
  /** Set for this instance (by hand, or by a fix after it ran out). */
  own: boolean;
  /** Wisp's setting, in Settings > Game. */
  settingMb: number;
  /** What Wisp picks when the instance has none of its own: the setting, or more for a big modpack. */
  automaticMb: number;
  /** The mods turned on, which the automatic memory goes by. */
  mods: number;
  /** The computer's memory, when it can be read. */
  systemMb: number | null;
}

export interface ModpackOrigin {
  projectId: string;
  versionId: string;
  title: string;
  versionNumber: string;
}

export interface NewInstance {
  name: string;
  gameVersion: string;
  loader: Loader;
  /** A specific loader version; null uses the recommended one. */
  loaderVersion: string | null;
  icon: string | null;
}

export interface LoaderVersion {
  version: string;
  stable: boolean;
  recommended: boolean;
}

/** Where a world's copy on this computer stands against the cloud. */
export type WorldSync =
  | { kind: "local" }
  | { kind: "synced"; at: number }
  | { kind: "uploading"; progress: number; totalBytes: number }
  | { kind: "cloud-newer" }
  | { kind: "conflict" }
  /** Being played on another computer right now. */
  | { kind: "in-use"; device: string }
  /** A cloud app is still bringing the newest copy. */
  | { kind: "waiting" };

export type GameMode = "survival" | "creative" | "adventure" | "spectator" | "unknown";

/** A world in an instance (crates/wisp-core/src/home.rs). */
export interface WorldSummary {
  /** "<instance id>/<folder>". */
  id: string;
  instanceId: string;
  instanceName: string;
  /** The world's folder in the instance's saves/. */
  folder: string;
  name: string;
  /** icon.png, relative to Wisp's data folder. */
  icon: string | null;
  /** The latest screenshot taken in it, relative to Wisp's data folder. */
  cover: string | null;
  /** "Fabric 26.3". */
  loader: string;
  modCount: number;
  /** Unix time in milliseconds. */
  lastPlayed: number;
  lastDevice: string | null;
  lastDeviceIsThis: boolean;
  /** The newest note left about this world. */
  note: string | null;
  noteAt: number | null;
  sync: WorldSync;
  gameMode: GameMode;
  hardcore: boolean;
  cheats: boolean;
  difficulty: string | null;
  /** The Minecraft version that last saved it. */
  version: string | null;
  /** Seconds spent in it. */
  playSeconds: number | null;
}

export interface WorldExtras {
  sizeBytes: number;
  restorePoints: RestorePoint[];
}

export type SnapshotReason = "auto" | "manual" | "before-restore" | "sync";

/** A restore point: a copy of a world to go back to (crates/wisp-core/src/snapshots.rs). */
export interface RestorePoint {
  /** A SHA-1, like a commit hash. */
  id: string;
  instanceId: string;
  /** The world's folder. */
  world: string;
  /** The world's name when it was taken. */
  name: string;
  createdAt: number;
  reason: SnapshotReason;
  label: string | null;
  files: number;
  totalBytes: number;
  /** What it added to the store (files no earlier restore point had). */
  addedBytes: number;
}

/** A screenshot from an instance (src-tauri/src/library.rs). */
export interface Screenshot {
  /** "<instance id>/<file>". */
  id: string;
  instanceId: string;
  instanceName: string;
  file: string;
  /** Relative to Wisp's data folder. */
  path: string;
  takenAt: number;
  sizeBytes: number;
  width: number | null;
  height: number | null;
  /** The world it was taken in, when the journal knows. */
  world: string | null;
  worldFolder: string | null;
}

/** What a player did in one session (crates/wisp-core/src/album.rs). */
export interface Tally {
  mined: number;
  /** The block mined most, e.g. "minecraft:deepslate". */
  mostMined?: string;
  /** In metres. */
  travelled: number;
  deaths: number;
  mobs: number;
  /** By their names in the game. */
  advancements?: string[];
}

export interface Spot {
  dimension: string;
  at: [number, number, number];
}

/** The pictures Wisp drew of a session, as paths in the data folder. */
export interface AlbumPictures {
  /** Where it ended. */
  spot?: string;
  /** Its world's home, from the same place every time. */
  home?: string;
}

/** Where to stand for a picture. */
export interface Outlook {
  dimension: string;
  from: [number, number, number];
  around: number;
  down: number;
}

/** A session whose pictures can still be drawn. */
export interface AlbumDue {
  entry: string;
  instanceId: string;
  world: string;
}

export interface AlbumSet {
  /** The texture sheet, unless it's the one that came last. */
  sheet: string | null;
  size: [number, number];
  time: number;
  spot: Outlook | null;
  home: Outlook | null;
}

/** Something that happened, as the journal records it (crates/wisp-core/src/journal.rs). */
export type JournalEvent =
  | {
      kind: "session";
      startedAt: number;
      endedAt: number;
      crashed: boolean;
      worlds: string[];
      newWorlds: string[];
      screenshots: string[];
      /** Servers joined, as addresses. */
      servers?: string[];
      device: string;
      label: string;
      /** What was done in it, where the game's own statistics are on this computer. */
      tally?: Tally | null;
      /** Where the player stood at the end. */
      leftAt?: Spot | null;
      /** The one of this computer's own servers it was played on. */
      hosted?: string | null;
    }
  | { kind: "note"; text: string; session?: string | null }
  | { kind: "restore-point"; snapshot: string; reason: SnapshotReason; files: number; totalBytes: number; addedBytes: number; label?: string | null }
  | { kind: "restored"; snapshot: string }
  | { kind: "content-added"; projectId: string; title: string; projectType: string; version: string; dependencies: number }
  | { kind: "content-removed"; projectId: string; title: string; projectType: string }
  | { kind: "instance-created"; name: string; label: string }
  | { kind: "modpack-installed"; title: string; version: string }
  | { kind: "modpack-updated"; title: string; from: string; to: string }
  | { kind: "version-changed"; from: string; to: string }
  | { kind: "instance-duplicated"; from: string }
  | { kind: "world-imported"; name: string }
  | { kind: "world-exported"; name: string }
  | { kind: "world-deleted"; name: string }
  /** Wisp fixed what stopped (or would have stopped) the game. */
  | { kind: "fixed"; found: string[]; fixed: string[]; changes: FixChange[]; afterCrash: boolean }
  | { kind: "fix-undone"; fix: string };

/** A change Wisp made to fix something; enough to put it back. */
export type FixChange =
  | { kind: "disabled"; file: string; name: string }
  | { kind: "added"; projectId: string; title: string; version: string; files: string[] }
  | { kind: "replaced"; previous: { title: string; versionNumber: string }; backup: string; current: { title: string; versionNumber: string } }
  | { kind: "loader-changed"; from: string | null; to: string }
  | { kind: "config-moved"; from: string; to: string }
  | { kind: "memory-changed"; from: number | null; to: number }
  | { kind: "java-changed"; from: number | null; to: number }
  | { kind: "unfenced" };

/** Something Wisp can do with a click, left to the player because it can affect worlds. */
export interface FixOffer {
  label: string;
  detail: string;
  action: { kind: "disable"; file: string; name: string } | { kind: "unfence" };
}

/** What Wisp found wrong with an instance, what it fixed, and what's left. */
export interface FixReport {
  found: string[];
  fixed: string[];
  changes: FixChange[];
  offers: FixOffer[];
  unsolved: string[];
  /** The journal entry that records the changes, for Undo. */
  entry?: string | null;
}

export interface FixedEvent {
  instanceId: string;
  report: FixReport;
}

export type JournalKind = JournalEvent["kind"];

export interface JournalEntry {
  id: string;
  at: number;
  instanceId?: string | null;
  /** The world (its folder) it's about. */
  world?: string | null;
  event: JournalEvent;
}

export interface JournalQuery {
  instanceId?: string | null;
  world?: string | null;
  kinds?: JournalKind[];
  before?: number | null;
  limit?: number | null;
}

export type SkinModel = "classic" | "slim";

/** The template an image tool paints (base64 PNG) and the prompt that goes with it. */
export interface SkinTemplate {
  png: string;
  prompt: string;
  /** The follow-up for the outer layer: the same painting with only what sits on top. */
  outerPrompt: string;
}

export interface Skin {
  id: string;
  name: string;
  model: SkinModel;
  added: number;
  updated: number;
  /** "file", "player:<name>", "editor". */
  source: string | null;
}

export interface SkinLibrary {
  skins: Skin[];
  active: string | null;
  /** Outer layers kept to wear over any skin. */
  cosmetics?: Cosmetic[];
  /** The cosmetic worn over the skin, if any. */
  wornCosmetic?: string | null;
}

/** A skin's outer layer kept on its own, to wear over any skin. */
export interface Cosmetic {
  id: string;
  name: string;
  added: number;
}

/** A player's current skin from Mojang. */
/** One of the skin editor's layers, as kept beside a skin. */
export interface SkinLayerData {
  name: string;
  visible: boolean;
  opacity: number;
  /** A 64×64 PNG: base64, or a data URL when sent from the page. */
  png: string;
}

export interface PlayerSkin {
  name: string;
  model: SkinModel;
  /** Base64 PNG. */
  png: string;
}

/** What a friend is up to (crates/wisp-core/src/social.rs). */
export type FriendStatus =
  | { state: "online" }
  | { state: "playing"; label: string | null; world: string | null; since: number }
  | { state: "offline" };

export interface SocialProfile {
  name: string;
  /** Their skin's face, as a tiny PNG data URL. */
  face: string | null;
}

/** How someone wants to come across, whatever they're doing. */
export type Availability = "online" | "away" | "busy" | "invisible";

export interface Friend {
  /** Their friend key (npub…), what everything is sent to. */
  code: string;
  profile: SocialProfile;
  since: number;
  lastSeen: number | null;
  /** The name you gave them, if any. */
  nickname?: string;
  favorite?: boolean;
  /** Their messages don't alert (they're still kept). */
  muted?: boolean;
  /** The nickname if given, else their own name. */
  name: string;
  status: FriendStatus;
  availability: Availability;
  /** Their own words beside their status. */
  note: string | null;
  /** Their servers you can join right now. */
  hosting: ServerCard[];
  /** Chat messages from them you haven't read. */
  unread: number;
  /** Their short friend code, to pass on. */
  friendCode?: string;
}

/** Someone you blocked: nothing they send gets through. */
export interface BlockedPerson {
  code: string;
  name: string;
  at: number;
}

/** Who a friend code belongs to, before sending a request. */
export interface FriendLookup {
  /** Their full key, what the request goes to. */
  key: string;
  friendCode: string;
  name: string | null;
  face: string | null;
  already: "me" | "friend" | "asked" | "asking" | "blocked" | null;
  /** Found by Minecraft name: the name as they spell it. */
  minecraft?: string | null;
  /** Found by Minecraft name: when their Wisp last filed it. */
  seen?: number | null;
}

export interface FriendRequest {
  code: string;
  profile: SocialProfile;
  note: string | null;
  at: number;
}

export interface Party {
  id: string;
  name: string;
  /** The leader's friend code. */
  leader: string;
  members: string[];
  created: number;
  /** Everyone in it can invite friends, not just who leads it. */
  open?: boolean;
  /** Its picture, by name (components/friends/GroupFace). None: its people's faces. */
  picture?: string | null;
}

export interface PartyMember {
  code: string;
  name: string;
  face: string | null;
  status: FriendStatus;
  me: boolean;
  leader: boolean;
}

export interface PartyView extends Party {
  membersShown: PartyMember[];
  leading: boolean;
  /** Who leads it if you go. Nobody: it would end. */
  nextLeader: string | null;
  /** How many people it holds. */
  limit: number;
  chat: ChatSummary;
}

export interface PartyInvite {
  party: Party;
  from: string;
  at: number;
}

/** Friends, as the Friends page shows them (src-tauri/src/social.rs). */
export interface SocialView {
  enabled: boolean;
  relaysConnected: number;
  relays: string[];
  /** Your full friends key (npub…). */
  code: string;
  /** Your short friend code (XXXX-XXXX-XXXX), what people type to add you. */
  friendCode: string;
  profile: SocialProfile;
  shareActivity: boolean;
  availability: Availability;
  statusText: string | null;
  /** Friends see when you've read their messages. */
  readReceipts: boolean;
  /** Others can find you by your Minecraft name, and which name that is. */
  findableByName: boolean;
  minecraftName: string | null;
  blocked: BlockedPerson[];
  friends: Friend[];
  incoming: FriendRequest[];
  outgoing: FriendRequest[];
  /** The groups you're in, the one last written in first. */
  groups: PartyView[];
  invites: PartyInvite[];
  /** Invites to friends' servers. */
  serverInvites: ServerInvite[];
  /** Every conversation with messages, most recent first. */
  conversations: ChatSummary[];
}

/** A server a friend hosts, as you see it (crates/wisp-core/src/social.rs). */
export interface ServerCard {
  id: string;
  name: string;
  gameVersion: string;
  /** "vanilla", "fabric", "quilt", "forge" or "neoforge". */
  loader: string;
  loaderVersion: string | null;
  /** Up and taking players right now. */
  online: boolean;
  /** On its way up: joining waits for it. */
  starting?: boolean;
  players: number;
  maxPlayers: number;
  /** How many mods joining brings along. */
  mods: number;
  /** A plugin server's software; players join with plain Minecraft. */
  software?: string;
}

/** What a line in a conversation is: a message, or a card for something that happened. */
export type ChatKind = { type: "server-invite"; server: ServerCard } | { type: "party-invite"; partyId: string; partyName: string } | { type: "notice" };

/** How far one of your own messages has got. */
export type Delivery = "sending" | "sent" | "failed";

export interface ServerInvite {
  server: ServerCard;
  /** Who invited you (their friend code). */
  from: string;
  at: number;
}

export interface ChatMessage {
  id: string;
  /** The sender's friend key. */
  from: string;
  text: string;
  at: number;
  /** Missing for a plain message. */
  kind?: ChatKind;
  /** Only on your own messages. */
  delivery?: Delivery;
  /** Who it reached (their keys). */
  deliveredTo?: string[];
  /** Who read it. */
  readBy?: string[];
  /** The message it answers. */
  replyTo?: string;
  // Only in a server's chat (src-tauri/src/server_chat.rs), where `from` is "me" or "mc:<player>":
  /** "/me waves": shown as "Alex waves", not as something said. */
  action?: boolean;
  /** Said from Wisp rather than in the game. */
  viaWisp?: boolean;
  /** Why it didn't go, in the host's words. */
  problem?: string;
}

/** Someone writing in a conversation, right now. */
export interface TypingEvent {
  conversation: Conversation;
  from: string;
  name: string;
}

// ── Notifications (crates/wisp-core/src/notifications.rs) ──

export type NotificationCategory = "friend-requests" | "messages" | "invites" | "friend-activity" | "servers" | "joining" | "system";

/** Where clicking a notification takes you. */
export type NotificationTarget =
  | { to: "friends" }
  | { to: "conversation"; conversation: Conversation }
  | { to: "requests" }
  | { to: "hosted-server"; serverId: string }
  | { to: "instance"; instanceId: string }
  | { to: "page"; page: string };

/** A button on a notification, done without opening anything. */
export type NotificationAction =
  | { kind: "accept-friend"; code: string }
  | { kind: "decline-friend"; code: string }
  | { kind: "join-party"; partyId: string }
  | { kind: "join-server"; code: string; serverId: string }
  | { kind: "open-chat"; conversation: Conversation }
  | { kind: "get-setup"; code: string; setupId: string };

export interface WispNotification {
  id: string;
  category: NotificationCategory;
  title: string;
  body: string | null;
  at: number;
  read: boolean;
  /** Who it's about (a friend key), for their face. */
  actor: string | null;
  target: NotificationTarget | null;
  actions: NotificationAction[];
  group: string | null;
  /** How many folded into this one. */
  count: number;
}

/** A friend an instance is shared with (src-tauri/src/setups.rs). */
export interface SharedWith {
  code: string;
  /** Null until they answer. */
  following: boolean | null;
  upToDate: boolean;
}

/** A friend's setup: offered, or followed by one of our instances. */
export interface FollowedSetup {
  from: string;
  id: string;
  name: string;
  /** Ours, once taken. */
  instanceId: string | null;
  /** "Fabric 26.3" */
  label: string;
  modpack: string | null;
  files: number;
  /** What they have that Modrinth doesn't. */
  own: string[];
  at: number;
  changes: number;
  behind: boolean;
}

export interface SetupsView {
  shared: { instanceId: string; with: SharedWith[] }[];
  following: FollowedSetup[];
}

export interface NotificationList {
  items: WispNotification[];
  unread: number;
}

/** How a new notification shows itself beyond the list. */
export type NotificationAlert = "quiet" | "in-app" | "desktop";

export interface NotificationEvent {
  /** Null when only the list changed (read, cleared). */
  notification: WispNotification | null;
  alert: NotificationAlert;
  unread: number;
}

export interface NotificationPrefs {
  /** Desktop notifications while Wisp isn't in front. */
  desktop: boolean;
  friendRequests: boolean;
  messages: boolean;
  invites: boolean;
  friendActivity: boolean;
  servers: boolean;
  quietWhilePlaying: boolean;
  sound: boolean;
}

/** "party:<id>", "friend:<code>", or a server's: "server:own:…", "server:friend:…", "server:address:…". */
export type Conversation = string;

export interface ChatSummary {
  conversation: Conversation;
  unread: number;
  last: ChatMessage | null;
}

/** A server you're in, as the Friends page lists it (src-tauri/src/server_chat.rs). */
export interface ServerChatSummary {
  conversation: Conversation;
  kind: "own" | "friend" | "address";
  name: string;
  /** The server's id, for ones hosted with Wisp. */
  serverId: string | null;
  /** Who hosts it (friend code, name), for a friend's. */
  host: string | null;
  hostName: string | null;
  /** Where it is, for other servers. */
  address: string | null;
  /** "unknown": other servers when you aren't on them. */
  state: "running" | "starting" | "stopped" | "unknown";
  /** Who's on, when known; `online` can be known without the names. */
  players: string[];
  online: number | null;
  maxPlayers: number | null;
  /** The Minecraft name you speak as, once known. */
  player: string | null;
  canSend: boolean;
  /** Why you can't send right now: a full, plain sentence to show in place of the composer. */
  why: string | null;
  /** The number to say once in the game's chat to show which player you are, playing on a phone. */
  proof?: string | null;
  /** Something about reading worth saying above the chat, or null. */
  notice: string | null;
  muted: boolean;
  unread: number;
  last: ChatMessage | null;
  /** You're playing on it right now, from this Wisp. */
  playing: boolean;
  /** Servers you host: friends on it can follow the chat from their Wisp. Null otherwise. */
  shared: boolean | null;
  /** Servers you host: players who may not write from Wisp. */
  silenced: string[];
}

/** What joining a friend's server is doing (src-tauri/src/hosting.rs). */
/** What a server's join code says about it (wisp_core::codes). */
export interface CodeCard {
  name: string;
  gameVersion: string;
  loader: string;
  software?: string | null;
  addresses: string[];
  online: boolean;
  /** On its way up: joining waits for it. */
  starting?: boolean;
  players: number;
  maxPlayers: number;
  mods: number;
  at: number;
}

export interface CodeLookup {
  /** The code, tidied up. */
  code: string;
  server: CodeCard | null;
}

/** How joining a server by its address went (src-tauri/src/hosting.rs). */
export type AddressJoin =
  | { kind: "plain" }
  | { kind: "joined"; instanceId: string }
  | { kind: "needs-consent"; server: string; files: string[] };

/** Another launcher on this computer (crates/wisp-core/src/launchers). */
export interface FoundLauncher {
  id: string;
  kind: string;
  name: string;
  folder: string;
  /** Its own icon, from this computer, as a data URL. */
  icon: string | null;
  /** The launcher (its id) that plays from the very same folder, listed before this one. */
  sameAs: string | null;
  setups: FoundSetup[];
}

/** One instance (or profile, or installation) of another launcher. */
export interface FoundSetup {
  id: string;
  name: string;
  /** Null: the newest Minecraft. */
  gameVersion: string | null;
  loader: Loader;
  loaderVersion: string | null;
  icon: string | null;
  lastPlayed: number | null;
  worlds: { folder: string; name: string; lastPlayed: number | null }[];
  mods: number;
  packs: number;
  screenshots: number;
  servers: number;
  settings: boolean;
}

/** Bytes. */
export interface SetupSizes {
  worlds: Record<string, number>;
  mods: number;
  packs: number;
  screenshots: number;
}

export interface SetupWish {
  setup: string;
  name: string | null;
  worlds: string[];
  mods: boolean;
  packs: boolean;
  screenshots: boolean;
  settings: boolean;
  servers: boolean;
}

export interface LauncherImportProgress {
  setup: string;
  /** Which one it is, from 0. */
  index: number;
  count: number;
  doneBytes: number;
  totalBytes: number;
}

export interface LauncherImportOutcome {
  setup: string;
  instance: Instance | null;
  worlds: number;
  /** What stayed behind, or why nothing came, a sentence each. */
  problems: string[];
}

export interface JoinProgress {
  code: string;
  serverId: string;
  step: "asking" | "waiting" | "connecting" | "mods" | "launching" | "done" | "failed";
  doneBytes: number;
  totalBytes: number;
  message: string | null;
  /** When it failed: what most likely went wrong, and the report to send the host. */
  report?: JoinReport;
}

// ── The connection log (src-tauri/src/connections.rs, wisp-core netlog.rs) ──

export type NetLevel = "info" | "warn" | "problem";

/** One thing that happened on the way in to a server, or in a join. */
export interface NetEntry {
  at: number;
  /** The hosted server it's about. */
  server?: string;
  /** On the joining side: whose server, or which address or code. */
  join?: string;
  level: NetLevel;
  /** "door", "router", "playit", "link", "join", "relays", "skins", "names", "players", "report", "server", "check". */
  area: string;
  text: string;
}

export interface JoinCause {
  side: "player" | "host" | "network" | "unknown";
  title: string;
  detail: string;
  playerFix?: string;
  hostFix?: string;
}

/** What a player's Wisp found when joining didn't work. */
export interface JoinReport {
  id: string;
  at: number;
  player: string;
  joined: string;
  how: "friend" | "address" | "code";
  serverId?: string;
  wisp: string;
  error: string;
  cause: JoinCause;
  steps: NetEntry[];
}

export interface JoinReportView {
  report: JoinReport;
  /** As text, for copying. */
  text: string;
  /** Who it can be sent to, if anyone. */
  sendTo: string | null;
}

/** A report a player sent about one of your servers. */
export interface ReceivedReport {
  from: string;
  receivedAt: number;
  report: JoinReport;
  text: string;
}

// ── Servers hosted on this computer (src-tauri/src/hosting.rs) ──

export type HostedState = "stopped" | "preparing" | "starting" | "running" | "stopping" | "crashed";

export interface ServerExit {
  code: number | null;
  crashed: boolean;
  /** Why, when the server said: it needs the EULA agreed to, or its port is taken. */
  reason: "eula" | "port" | null;
}

/** How friends reach a server over the link between Wisps. */
export interface LinkReach {
  /** This computer's address as the internet sees it. */
  public: string | null;
  /** The router changes ports per destination: direct links rarely get through it. */
  strictRouter: boolean;
  /** The router opened a way in (UPnP). */
  routerOpened: boolean;
}

/** Something a server role lets its members do. */
export type RolePower = "operator" | "kick" | "ban" | "whitelist" | "game-mode" | "teleport" | "give" | "time-weather" | "wisp-console" | "wisp-power";

export interface ServerRole {
  id: string;
  name: string;
  powers: RolePower[];
}

export interface RoleMember {
  /** As the player writes it. */
  name: string;
  /** A role's id. */
  role: string;
  /** Their friend code, when they're a friend with Wisp (then they can use their role from their own Wisp). */
  friend?: string;
}

export interface ServerRoles {
  roles: ServerRole[];
  members: RoleMember[];
  /** Players Wisp made operators for their role. */
  opped?: string[];
  /** LuckPerms commands waiting for the server to be up. */
  queued?: string[];
  /** LuckPerms isn't out for this Minecraft version yet: roles go by operator levels until it is. */
  levelsOnly?: boolean;
}

/** A friend's server we have a role on. */
export interface ModeratedServer {
  /** The host's friend code. */
  host: string;
  hostName: string;
  serverId: string;
  serverName: string;
  role: string;
  powers: RolePower[];
  since: number;
  /** The friend seems to be there. When they don't, asking most likely gets no answer. */
  hostOn: boolean;
}

/** A friend's server as our role lets us see it. */
export interface ModView {
  name: string;
  state: "stopped" | "preparing" | "starting" | "running" | "stopping" | "crashed";
  players: string[];
  maxPlayers: number;
  role: string;
  powers: RolePower[];
  whitelist: string[];
  banned: string[];
  console: string[];
  /** Phones can join it. Missing from a Wisp older than this one. */
  phones?: boolean;
}

/** What we ask a friend's Wisp to do on their server. */
export type ModAction =
  | { kind: "look" }
  | { kind: "kick"; name: string }
  | { kind: "ban"; name: string }
  | { kind: "pardon"; name: string }
  | { kind: "whitelist"; name: string; add: boolean }
  | { kind: "command"; command: string }
  | { kind: "start" }
  | { kind: "stop" }
  | { kind: "restart" };

/** What a change to roles did. */
export interface RolesChanged {
  server: HostedView;
  /** Plugins or mods Wisp added so roles work. */
  added: string[];
  /** Some of it applies when the server restarts. */
  restart: boolean;
}

export interface HostedServer {
  id: string;
  name: string;
  gameVersion: string;
  loader: Loader;
  loaderVersion: string | null;
  created: number;
  lastStarted: number | null;
  /** Its own memory in MB; absent when Wisp picks. */
  memoryMb?: number;
  /** The instance people play it with. */
  instanceId?: string;
  eula: boolean;
  friendsJoin: boolean;
  invited: string[];
  openPort: boolean;
  backups: boolean;
  icon?: string;
  /** The address people join from anywhere: a playit tunnel's, or your own. */
  address?: string;
  /** The playit tunnel behind `address`, when Wisp made it and keeps it right. */
  tunnel?: string;
  /** You took the playit address away (or use your own): Wisp makes none by itself. */
  playitOff?: boolean;
  /** The playit account was full, so this stopped server gave its address to the one named. */
  addressWentTo?: string;
  /** The playit address it had, which reaches nothing any more, until it has another. */
  lostAddress?: string;
  /** A plugin server (Paper and its kin) instead of the loader's own. */
  software?: ServerSoftware;
  startWithWisp?: boolean;
  /** Its host wants pictures of its world in their Journal too. */
  pictures?: boolean;
  /** Restarts every so many hours while it runs. */
  restartEveryHours?: number;
  aikarFlags?: boolean;
  jvmArgs?: string;
  /** Its own Java (8, 17, 21, 25); absent lets Wisp pick. */
  javaMajor?: number;
  /** Its roles and who has them. */
  roles: ServerRoles;
  /** Simple Voice Chat, once Wisp set it up: its port here, and where players' voice comes in. */
  voice?: { port: number; tunnel?: string; address?: string };
  /** The host said "Not now" to setting up voice chat. */
  voiceAsked?: boolean;
}

export type ServerSoftware = "paper" | "purpur" | "folia" | "spigot";

/** A plugin or mod in a server's own folder. */
export interface ServerItem {
  file: string;
  name: string;
  version: string;
  enabled: boolean;
  projectId: string | null;
  /** Copied in from the server's instance (changed there). */
  fromInstance: boolean;
}

/** Where an added plugin or mod went: the server, or its instance (players get it too). */
export interface ContentAdded {
  content: ServerContentView;
  wentTo: "server" | "instance";
}

/** What a server can run. */
export type ServerPlatform = "vanilla" | "paper" | "purpur" | "folia" | "spigot" | "fabric" | "quilt" | "forge" | "neoforge";

/** A newer build of something in a server. */
export interface ServerContentUpdate {
  file: string;
  projectId: string;
  versionId: string;
  version: string;
}

export interface ServerContentView {
  /** What the server takes; null for plain Vanilla. */
  kind: "plugins" | "mods" | null;
  items: ServerItem[];
  /** The instance its mods come from, when it has one. */
  instanceName: string | null;
  instanceId: string | null;
}

/** A mod Wisp keeps out of a server: it only runs in the game (it crashed the server as it loaded). */
export interface SetAsideMod {
  file: string;
  name: string;
  sha1: string;
  at: number;
}

export interface HostedView extends HostedServer {
  state: HostedState;
  /** Setting up: downloads and installers. */
  progress: LaunchUpdate | null;
  players: string[];
  maxPlayers: number;
  port: number;
  lanAddress: string | null;
  publicAddress: string | null;
  startedAt: number | null;
  readyAt: number | null;
  exit: ServerExit | null;
  failure: string | null;
  effectiveMemoryMb: number;
  automaticMemory: boolean;
  /** What Wisp would pick. */
  pickedMemoryMb: number;
  modCount: number;
  motd: string;
  onlineMode: boolean;
  whitelist: boolean;
  worldExists: boolean;
  instanceName: string | null;
  /**
   * How players sign in: Microsoft accounts checked by Mojang, accounts checked by Wisp's skin
   * server (developer and tester builds, which play offline accounts), or nobody checked.
   */
  accounts: "mojang" | "wisp" | "offline";
  /** Friends let in this run. */
  friendsIn: string[];
  reach: LinkReach | null;
  setAside: SetAsideMod[];
  /** Its join code: anyone with Wisp joins with it. */
  code: string | null;
  /** Where playit's tunnel sends players on this computer, as playit last said (Wisp points it back at `port` when it isn't). */
  tunnelPort: number | null;
  /** Wisp is asking playit for its address right now. */
  addressAsking: boolean;
  /** Why playit's address couldn't be made or checked, the last time Wisp tried. */
  addressProblem: string | null;
  /** That's because the playit account has no room for another: you make some on playit.gg. */
  accountFull: boolean;
  /** When Wisp asks playit for the address again by itself. */
  addressRetryAt: number | null;
  /** Simple Voice Chat is in its mods or plugins. */
  voiceChat: boolean;
  /** Phones and tablets, once they're turned on. */
  phonePlay: PhonePlay | null;
  /** Why this kind of server can't take phones at all. */
  phonesCannot: string | null;
  /** What phones need to join it, in words, and whether they could on its version now. */
  phonesNeed: string;
  phonesFit: boolean;
}

/** What keeps a pack's mods (or a server's plugins) away from the player's files. */
export interface FenceView {
  /** This computer can do it; otherwise there's nothing to show. */
  works: boolean;
  on: boolean;
  /** Folders elsewhere that links in its folder lead to, which it can't use. */
  links: string[];
}

/** Where phones join a server, and whether they can yet. */
export interface PhonePlay {
  /** What they type, from anywhere (and its port). */
  host: string | null;
  port: number;
  /** The same on this network. */
  lanHost: string | null;
  lanPort: number;
  /** "restart": it runs from before phones were turned on. */
  state: "stopped" | "restart" | "starting" | "ready" | "broken";
  /** Why they can't come in from anywhere. */
  problem: string | null;
  /** Phone players the whitelist turned away, by their name on the server (".Mr_Fox"). */
  knocks: string[];
}

/** A code to scan: an SVG path of its dark squares, `size` across. */
/** A phone with the Wisp app, linked to this computer. */
export interface LinkedPhone {
  id: string;
  name: string;
  model: string;
  linkedAt: number;
  lastSeen: number;
  /** Wisp is open on it now. */
  here: boolean;
  direct: boolean;
}

export interface CompanionView {
  /** Phones can link to this computer (off only when Wisp couldn't get ready for it). */
  available: boolean;
  phones: LinkedPhone[];
}

/** What a phone scans to link: works once. */
export interface CompanionCode {
  link: string;
  size: number;
  path: string;
  worksUntil: number;
}

export interface PhoneCode {
  size: number;
  path: string;
}

/** The codes phones scan to join a server. */
export interface PhoneCodes {
  /** Joins straight away: iPhones and iPads, where Minecraft can't add servers from a link. */
  play: PhoneCode;
  /** Adds the server to Minecraft's list: Android and Windows. */
  add: PhoneCode;
}

/** How a server looks in every player's Multiplayer list. */
export interface ServerLook {
  /** Its message, with the game's colour codes in it. */
  motd: string;
  /** Its icon (a PNG data URL), if it has one. */
  icon: string | null;
}
export interface ServerLookView extends ServerLook {
  /** Changed since the server started: players see it once it restarts. */
  waiting: boolean;
}

/** One picture of Minecraft's letters, and which letters are in it. */
export interface LetterSheet {
  png: string;
  height: number;
  ascent: number;
  rows: string[];
}
/** Minecraft's letters out of the copy of the game on this computer. */
export interface GameLetters {
  sheets: LetterSheet[];
  noIcon: string | null;
}

/** playit.gg on this computer (src-tauri/src/playit.rs). */
export interface PlayitView {
  /** This build runs playit's agent itself (tester builds). */
  builtIn: boolean;
  linked: boolean;
  /** The claim page, while Wisp waits for you to approve it. */
  linking: string | null;
  running: boolean;
  /** Connected to playit.gg right now (it reconnects by itself when it isn't). */
  connected: boolean;
  /** Something wrong with the link to show (playit.gg forgot this computer), if anything. */
  problem: string | null;
  /** A guest playit account: playit can end it, and every address with it. */
  guest: boolean;
  /** The playit account's email isn't confirmed: no new addresses until it is. */
  unverified: boolean;
  /** playit switched this computer off: the account has more computers than its plan allows. */
  overLimit: boolean;
  /** What this computer is called on playit.gg, so it isn't the one removed there. */
  name: string | null;
  /** When Wisp connects to playit.gg again by itself, while it can't. */
  retryAt: number | null;
  /** playit's licence, shown in About by builds that carry its agent. */
  notice: string | null;
}

/** What the playit account holds, all its computers together. */
export interface PlayitAccount {
  /** What this computer is called there. */
  name: string | null;
  allowed: number;
  used: number;
  tunnels: PlayitTunnel[];
}

export interface PlayitTunnel {
  id: string;
  name: string;
  address: string | null;
  kind: "minecraft" | "phones" | "voice" | "other";
  /** This computer carries it. */
  here: boolean;
  /** The computer that carries it, as playit.gg calls it. */
  computer: string | null;
  /** The server here it belongs to. */
  server: string | null;
}

export type PlayitEvent =
  | { kind: "step"; step: "visit" | "approve" | "approved" }
  | { kind: "linked" }
  | { kind: "failed"; message: string };

export interface AddressCheck {
  reachable: boolean;
  hint: string | null;
}

export interface NewHostedServer {
  name: string;
  gameVersion: string;
  loader: Loader;
  loaderVersion: string | null;
  instanceId: string | null;
  world: { instanceId: string; folder: string } | null;
  properties: [string, string][];
  /** Ticked "I agree to the Minecraft EULA". */
  eula: boolean;
  software: ServerSoftware | null;
  /** Who can join: false is friends with Wisp only (Wisp makes it no public address by itself). */
  public?: boolean;
  /** Its icon in the game's server list (a PNG data URL). */
  listIcon?: string | null;
}

export interface ServerChanges {
  name?: string;
  friendsJoin?: boolean;
  openPort?: boolean;
  backups?: boolean;
  memoryMb?: number;
  automaticMemory?: boolean;
  /** The address people join from anywhere ("" takes it away). */
  address?: string;
  startWithWisp?: boolean;
  /** Its host wants pictures of its world in their Journal too. */
  pictures?: boolean;
  /** 0 turns scheduled restarts off. */
  restartEveryHours?: number;
  aikarFlags?: boolean;
  /** "" takes them away. */
  jvmArgs?: string;
  /** 0 lets Wisp pick. */
  javaMajor?: number;
}

export interface ConsoleLine {
  at: number;
  text: string;
  level: "info" | "warn" | "error" | "input" | "wisp";
}

export type HostingChange =
  | { serverId: string; kind: "changed" }
  | { serverId: string; kind: "progress"; update: LaunchUpdate }
  | { serverId: string; kind: "lines"; lines: ConsoleLine[] }
  | { serverId: string; kind: "players"; players: string[] }
  | { serverId: string; kind: "failed"; message: string }
  | { serverId: string; kind: "fixed"; message: string };

export type PlayerList = "whitelist" | "ops" | "banned";

export interface PlayerEntry {
  uuid: string;
  name: string;
}

export interface ServerPlayers {
  whitelist: PlayerEntry[];
  ops: PlayerEntry[];
  banned: PlayerEntry[];
  online: string[];
  /** Phone players who go on a list once the server knows who they are. */
  waiting: { list: PlayerList; name: string }[];
}

export interface SocialNotice {
  title: string;
  body: string | null;
}

export interface SkinImport {
  added: Skin[];
  failed: string[];
}

export type SyncStatus =
  | { state: "off" }
  | { state: "on"; label: string; kind: FolderKind; phase: SyncPhase; lastSynced: number | null; message: string | null; conflicts: number };

// ── Cloud sync (crates/wisp-core/src/sync) ──

/** Which app keeps the sync folder in step with the cloud. */
export type FolderKind = "icloud" | "onedrive" | "google-drive" | "dropbox" | "box" | "nextcloud" | "syncthing" | "pcloud" | "folder";

/** "needs-update": a newer Wisp wrote the folder, so this one leaves it alone. */
export type SyncPhase = "off" | "idle" | "working" | "waiting" | "unreachable" | "failed" | "needs-update";

/** What's already synced in a cloud folder from other computers. */
export interface RemoteSummary {
  devices: string[];
  instances: number;
  worlds: number;
  lastSeen: number | null;
}

/** A cloud folder found on this computer. */
export interface CloudFolder {
  kind: FolderKind;
  label: string;
  path: string;
  existing: RemoteSummary | null;
}

export interface SyncFolder {
  path: string;
  kind: FolderKind;
  label: string;
  since: number;
}

export interface SyncDevice {
  id: string;
  name: string;
  os: string;
  seen: number;
  /** Names of the instances it's playing right now. */
  playing: string[];
  this: boolean;
}

/** One version to pick when a world changed on two computers. */
export interface SyncChoice {
  commit: string;
  device: string;
  at: number;
}

export type SyncItemState =
  | { kind: "synced"; at: number; device: string }
  | { kind: "pending"; why?: string | null }
  | { kind: "cloud-newer"; at: number; device: string }
  | { kind: "conflict"; choices: SyncChoice[]; hereAt: number | null }
  | { kind: "in-use"; device: string }
  /** `since` is when the wait began; `stuck` once it's been over an hour (the other computer has been asked to send again). */
  | { kind: "waiting"; files: number; since?: number | null; stuck?: boolean }
  | { kind: "cloud-only"; at: number; device: string; bytes: number; needsInstance: boolean }
  | { kind: "removed"; device: string }
  | { kind: "failed"; message: string; advice?: string | null }
  /** Synced by a newer Wisp than this one. */
  | { kind: "needs-update" };

export interface SyncItem {
  key: string;
  kind: "world" | "instance";
  name: string;
  /** The instance on this computer, when there is one. */
  instanceId: string | null;
  /** A world's folder. */
  world: string | null;
  state: SyncItemState;
  bytes?: number | null;
  /** How many versions the cloud holds. */
  versions?: number;
  /** The instance it belongs to, also when that one isn't on this computer. */
  instanceName?: string | null;
}

/** The one thing wrong with sync as a whole, with what to do about it. */
export interface SyncTrouble {
  kind: "unreachable" | "needs-update" | "disk-full" | "folder-full" | "not-allowed" | "clock" | "other";
  title: string;
  advice: string;
  action: "retry" | "open-folder" | "check-updates" | "pick-folder" | null;
}

/** Something sync did. */
export interface SyncEvent {
  at: number;
  kind: "sent" | "brought" | "settled" | "kept-both" | "repaired" | "finished" | "restored" | "removed" | "problem";
  text: string;
  key: string | null;
}

export interface SyncOverview {
  phase: SyncPhase;
  folder: SyncFolder | null;
  message: string | null;
  lastSynced: number | null;
  devices: SyncDevice[];
  items: SyncItem[];
  usage: number | null;
  /** What sync settled by itself in this run, a sentence each. */
  settled?: string[];
  trouble?: SyncTrouble | null;
  /** What sync did lately, newest first. */
  log?: SyncEvent[];
}

/** What turning sync on with a folder would do (nothing is written to find out). */
export interface SyncPlan {
  label: string;
  kind: FolderKind;
  worlds: number;
  instances: number;
  /** At most this much goes up. */
  sendBytes: number;
  cloudWorlds: number;
  cloudInstances: number;
  bringBytes: number;
  freeHere: number | null;
  /** Turning on would fail, and why. */
  problem: string | null;
}

/** One version of a world or instance the cloud holds. */
export interface SyncVersion {
  commit: string;
  at: number;
  device: string;
  thisDevice: boolean;
  files: number;
  bytes: number;
  /** Exactly what's on this computer now. */
  current: boolean;
  newest: boolean;
  /** Files of it that aren't in the folder (yet); it can't come back until they are. */
  missing: number;
}

/** What reading every file in the sync folder found. */
export interface SyncCheck {
  files: number;
  bytes: number;
  damaged: number;
  missing: number;
  repaired: number;
}

/** A cloud this build can sign in to without its app. */
export interface SyncSignIn {
  kind: "onedrive" | "google-drive";
  label: string;
}

/** Something moving through sync right now. */
export interface SyncActivity {
  key: string;
  name: string;
  direction: "up" | "down";
  done: number;
  total: number;
  /** "placing": its files are here and are being put in place. */
  step?: "checking" | "sending" | "bringing" | "placing";
}

export type SyncResolution = { keep: "here" } | { keep: "cloud"; commit: string } | { keep: "both"; commit: string };

/** What the player should decide before an instance starts. */
export interface LaunchCheck {
  conflicts: SyncItem[];
  /** Another computer playing this instance right now. */
  inUse: string | null;
  /** Files still on their way from the cloud. */
  waiting: number;
  /** Their last update was cut off and isn't finished yet; playing isn't safe until it is. */
  unfinished?: SyncItem[];
  /** Their newest copy couldn't be brought here (each one's state says why). */
  failed?: SyncItem[];
}

export interface HomeSnapshot {
  account: Account | null;
  device: DeviceInfo;
  /** Most recently used first. */
  instances: Instance[];
  worlds: WorldSummary[];
  /** Every server in every instance's list, most recently played first. */
  servers: ServerSummary[];
  sync: SyncStatus;
}

/** A server from the instances' server lists; one saved in several shows up once. */
export interface ServerSummary {
  address: string;
  name: string;
  /** PNG data URL, as the game last saw it. */
  icon: string | null;
  /** Instances whose list has it; the first is the one Play uses. */
  instanceIds: string[];
  lastPlayed: number | null;
  /** `through-wisp`: no address of its own, so Play asks its host's Wisp. `hosted-here`: it has a card of its own. */
  kind: "listed" | "through-wisp" | "hosted-here";
}

export interface SavedServer {
  name: string;
  address: string;
  icon: string | null;
}

/** A run of a server's message of the day in one style. */
export interface MotdSpan {
  text: string;
  color?: string;
  bold?: boolean;
  italic?: boolean;
  underlined?: boolean;
  strikethrough?: boolean;
  obfuscated?: boolean;
}

/** What a server says about itself on the server list. */
export interface ServerStatus {
  address: string;
  online: boolean;
  motd: MotdSpan[];
  version: string | null;
  protocol: number | null;
  players: number | null;
  maxPlayers: number | null;
  sample: string[];
  icon: string | null;
  pingMs: number | null;
  error: string | null;
  /** Hosted with Wisp: joining from Wisp brings its mods and your skin along. */
  wisp?: boolean;
}

/** A public server on Discover; its status comes live from the server. */
export interface PublicServer {
  name: string;
  address: string;
  description: string;
  tags: string[];
  languages: string[];
}

export type IntroMode = "full" | "quick" | "off";

export interface SyncPrefs {
  worlds: boolean;
  /** Instances themselves: version, loader, mods and mod configs. */
  instances: boolean;
  options: boolean;
  servers: boolean;
  resourcePacks: boolean;
  screenshots: boolean;
  /** A world changed on two computers is settled without asking: the copy played last wins, the other is kept. */
  settleConflicts: boolean;
}

export type StartPage = "home" | "instances" | "discover" | "last";
export type WhilePlaying = "keep-open" | "minimize" | "hide";
export type MotionPreference = "system" | "reduced" | "full";
/**
 * Classic is the dashboard; Modern ("Wisp" in the app) puts the world you're about to play over a
 * living scene; Azure is that shrine in cold moonlight; Native is chunky voxel materials over a wide
 * world picture. Mirrors `Look` in crates/wisp-core/src/settings.rs.
 */
export type Look = "classic" | "modern" | "azure" | "native";
/** The Native look's button style: what its buttons, panels and fields are made of. */
export type Material = "moss" | "oak" | "birch" | "sakura" | "sandstone" | "snow" | "copper" | "verdigris" | "amethyst" | "crimson" | "deepslate";
/** The wide world picture behind the Native look. */
export type NativeView = "river" | "birch" | "mesa" | "snow" | "coast";
export type WindowMode = "default" | "custom" | "fullscreen";

export interface JournalPrefs {
  /** Take a restore point of each world played, when the game closes. */
  autoRestorePoints: boolean;
  /** Automatic restore points kept per world. */
  keepRestorePoints: number;
  /** Offer to leave a note when the game closes. */
  askForNote: boolean;
  /** Draw pictures of the player's worlds for the album. Off until they ask for it. */
  pictures: boolean;
}

export interface HomeSections {
  worlds: boolean;
  quickActions: boolean;
  modpacks: boolean;
  news: boolean;
}

export interface GameWindow {
  mode: WindowMode;
  width: number;
  height: number;
}

export interface LaunchHooks {
  preLaunch: string;
  wrapper: string;
  postExit: string;
}

export interface NewInstanceOptions {
  /** An instance whose settings and keybinds (options.txt) new instances copy. */
  copyOptionsFrom: string | null;
  skipWelcome: boolean;
  skipTutorial: boolean;
  autoJumpOff: boolean;
}

/** Mirrors `Settings` in crates/wisp-core/src/settings.rs. */
export interface Settings {
  /** The welcome has been through (or skipped), so Wisp opens straight on its pages. */
  welcomed: boolean;
  /** Which notifications alert, and how. */
  notifications: NotificationPrefs;
  intro: IntroMode;
  sidebarCollapsed: boolean;
  startPage: StartPage;
  whilePlaying: WhilePlaying;
  motion: MotionPreference;
  look: Look;
  /** The Native look's button style. */
  material: Material;
  /** The Native look's background picture. */
  nativeView: NativeView;
  home: HomeSections;
  memoryMb: number;
  gameWindow: GameWindow;
  jvmArgs: string;
  /** Custom Java executables by major version: "8", "17", "21", "25". */
  javaPaths: Record<string, string>;
  /** A CurseForge API key, for copies of Wisp built without one. */
  curseforgeApiKey: string;
  hooks: LaunchHooks;
  newInstances: NewInstanceOptions;
  /** Settings changed in one instance reach the others on this computer when they next start. */
  shareOptions: boolean;
  concurrentDownloads: number;
  externalImages: boolean;
  sync: SyncPrefs;
  journal: JournalPrefs;
  logs: LogPrefs;
}

/** A Java runtime Wisp installed (crates/wisp-core/src/launch/java.rs). */
export interface InstalledRuntime {
  component: string;
  platform: string;
  major: number | null;
  version: string;
  sizeBytes: number;
}

/** What `java -version` said about a Java someone picked. */
export interface JavaProbe {
  version: string;
  major: number;
  description: string;
}

export interface StorageUsage {
  instances: number;
  servers: number;
  gameFiles: number;
  assets: number;
  java: number;
  restorePoints: number;
  cache: number;
  other: number;
}

/** An instance, world or server and the room it takes (crates/wisp-core/src/storage.rs). */
export interface StorageItem {
  kind: "instance" | "world" | "server";
  /** The instance's or server's id; a world's folder. */
  id: string;
  name: string;
  /** The instance a world is in. */
  instanceId?: string;
  size: number;
  /** How much of that something else here uses too, so deleting this one doesn't free it. */
  shared: number;
  worlds: number;
  mods: number;
  /** Unix milliseconds. */
  lastUsed: number | null;
}

export interface StorageReport {
  usage: StorageUsage;
  /** Biggest first. */
  items: StorageItem[];
}

/** What "Free up" would free, in bytes (crates/wisp-core/src/cleanup.rs). */
export interface CleanupPlan {
  downloads: number;
  versions: number;
  versionNames: string[];
  sounds: number;
  java: number;
  javaNames: number[];
  repeated: number;
  repeatedFiles: number;
  total: number;
}

/** A mod or shader loader as Modrinth lists it (for filters). */
export interface LoaderTag {
  name: string;
  /** SVG markup from Modrinth: sanitise before showing. */
  icon: string;
  projectTypes: string[];
}

export interface GameVersion {
  id: string;
  kind: "release" | "snapshot" | "old_beta" | "old_alpha" | (string & {});
  /** RFC 3339 */
  released: string;
}

export interface VersionList {
  latestRelease: string;
  latestSnapshot: string;
  /** Newest first. */
  versions: GameVersion[];
}

export type ProjectType = "modpack" | "mod" | "resourcepack" | "shader" | "datapack" | "plugin" | "world" | "other";
/** Where projects come from. CurseForge project ids look like "curseforge:238222". */
export type Source = "modrinth" | "curseforge";
export type SearchSort = "relevance" | "downloads" | "follows" | "newest" | "updated";

export interface SearchQuery {
  source: Source;
  query: string;
  projectType: ProjectType;
  sort: SearchSort;
  /** Any of these loaders. */
  loaders: string[];
  /** All of these categories. */
  categories: string[];
  /** Only projects that support this Minecraft version, e.g. "26.3". */
  gameVersion: string | null;
  /** Only projects that run on this side. */
  environment: "client" | "server" | null;
  offset: number;
  limit: number;
}

export interface Project {
  id: string;
  slug: string;
  title: string;
  author: string;
  description: string;
  projectType: ProjectType;
  downloads: number;
  follows: number;
  /** RFC 3339 */
  updated: string;
  loaders: string[];
  gameVersion: string | null;
  tags: string[];
  imageUrl: string | null;
  iconUrl: string | null;
  /** 0xRRGGBB */
  color: number | null;
}

export interface SearchResults {
  hits: Project[];
  total: number;
  offset: number;
}

export interface ProjectDetails {
  id: string;
  slug: string;
  title: string;
  description: string;
  /** Markdown, with some HTML. */
  body: string;
  projectType: ProjectType;
  downloads: number;
  followers: number;
  published: string;
  updated: string;
  categories: string[];
  loaders: string[];
  /** Oldest first. */
  gameVersions: string[];
  clientSide: string;
  serverSide: string;
  license: { id: string; name: string; url: string | null } | null;
  iconUrl: string | null;
  color: number | null;
  gallery: { url: string; rawUrl: string; title: string | null; description: string | null; featured: boolean }[];
  links: { label: string; url: string }[];
  authors: string[];
}

export interface ProjectVersion {
  id: string;
  projectId: string;
  name: string;
  versionNumber: string;
  versionType: "release" | "beta" | "alpha" | (string & {});
  loaders: string[];
  gameVersions: string[];
  datePublished: string;
  downloads: number;
  changelog: string;
  files: { url: string; filename: string; primary: boolean; size: number; sha1: string | null }[];
  dependencies: { projectId: string | null; versionId: string | null; dependencyType: string }[];
}

export interface ProjectSummary {
  id: string;
  slug: string;
  title: string;
  projectType: ProjectType;
  iconUrl: string | null;
}

export interface Category {
  /** Modrinth's slug, or CurseForge's numeric id. */
  name: string;
  projectType: string;
  header: string;
  /** An SVG icon (Modrinth). */
  icon: string;
  /** Words to show when `name` is an id (CurseForge). */
  label?: string | null;
  /** A picture icon (CurseForge). */
  iconUrl?: string | null;
}

/** A world in an instance, for picking where a data pack goes. */
export interface WorldEntry {
  folder: string;
  lastPlayed: number | null;
}

export interface CurseForgeStatus {
  /** A key is set (in Settings or built in), so CurseForge can be searched. */
  available: boolean;
  builtIn: boolean;
}

/** What a file you bring in turned out to be (from what's inside it, not just its name). */
export type ImportKind = "modpack" | "mod" | "resource-pack" | "shader-pack" | "data-pack" | "world" | "unknown";

/** What a modpack file makes. */
export interface PackSummary {
  name: string | null;
  version: string | null;
  gameVersion: string;
  loader: Loader;
  from: "modrinth" | "curse-forge";
}

/** A file looked over before it's brought in. */
export interface InspectedFile {
  path: string;
  fileName: string;
  kind: ImportKind;
  /** From the file's own metadata, when it has some. */
  name: string | null;
  version: string | null;
  /** For a mod: the loaders it's made for. */
  loaders: string[];
  /** For a modpack: what it makes. */
  pack: PackSummary | null;
  /** Why a modpack can't be read, when it can't. */
  problem: string | null;
}

/** What "Speed up" did to an instance. */
export interface SpedUp {
  /** The instance as it is now (a vanilla one moves to Fabric). */
  instance: Instance;
  added: InstalledContent[];
  /** Already in the instance. */
  had: string[];
  /** No build for this version and loader, or clashing with something already there. */
  skipped: string[];
  movedToFabric: boolean;
}

/** How adding one file to an instance went. */
export interface AddedFile {
  path: string;
  added: { content: InstalledContent; note: string | null } | null;
  error: string | null;
}

export interface InstalledContent {
  projectId: string;
  versionId: string;
  title: string;
  versionNumber: string;
  projectType: ProjectType;
  /** Path inside the game folder. */
  file: string;
  iconUrl: string | null;
  /** False when it came along as a dependency. */
  explicit: boolean;
  /** For a data pack, the world (folder) it's in. */
  world?: string | null;
}

export type InstallUpdate =
  | { phase: "preparing" }
  | { phase: "downloading"; doneBytes: number; totalBytes: number; doneFiles: number; totalFiles: number }
  | { phase: "unpacking" }
  | { phase: "done"; instanceId: string; skipped?: string[] }
  | { phase: "failed"; message: string };

export interface InstallEvent {
  jobId: string;
  title: string;
  update: InstallUpdate;
}

/** A Modrinth collection (crates/wisp-core/src/modrinth.rs). */
export interface Collection {
  id: string;
  name: string;
  description: string;
  iconUrl: string | null;
  /** Most downloaded first. */
  projects: CollectionProject[];
}

export interface CollectionProject {
  id: string;
  title: string;
  description: string;
  projectType: ProjectType;
  iconUrl: string | null;
  loaders: string[];
  gameVersions: string[];
  downloads: number;
}

/** What adding many projects at once did (crates/wisp-core/src/content.rs). */
export interface AddedMany {
  added: InstalledContent[];
  /** Titles of the ones it had already. */
  had: string[];
  missing: { title: string; why: string }[];
}

export interface PatchNote {
  id: string;
  title: string;
  version: string;
  kind: "release" | "snapshot" | (string & {});
  /** RFC 3339 */
  date: string;
  summary: string;
  imageUrl: string | null;
}

/** What the launcher is doing for one instance (crates/wisp-core/src/launch/mod.rs). */
export type LaunchUpdate =
  | { phase: "checking" }
  /** Before the launcher starts: bringing the newest copy from the sync folder (the window's own step). */
  | { phase: "syncing"; folder: string; waiting?: number }
  | { phase: "downloading"; doneBytes: number; totalBytes: number; doneFiles: number; totalFiles: number }
  | { phase: "installing"; loader: string }
  | { phase: "starting" }
  | { phase: "running"; startedAt: number }
  /** The game closed and Wisp is taking a restore point of a world that was played. */
  | { phase: "saving"; world: string }
  /** Wisp found something that would stop the game (or just did) and is fixing it. */
  | { phase: "fixing"; message: string }
  | { phase: "exited"; code: number | null; crashed: boolean; logTail: string[]; help?: FixReport }
  /** `fix` names something Wisp can do about it: install Rosetta for Intel-only versions. */
  | { phase: "failed"; message: string; fix?: "install-rosetta" };

export interface LaunchEvent {
  instanceId: string;
  /** The world (its folder) the game opened straight into, if any. */
  world: string | null;
  /** The server the game joined straight away, if any. */
  server?: string | null;
  update: LaunchUpdate;
}

// ── An instance's own page ──

export type ItemKind = "mod" | "resource-pack" | "shader" | "data-pack";
/** Who put a file there: the modpack the instance came from, Wisp, or the player by hand. */
export type ItemOrigin = "pack" | "wisp" | "yours";

/** One mod, resource pack, shader pack or data pack in an instance. */
export interface InstanceItem {
  kind: ItemKind;
  /** Where it is in the game folder: "mods/sodium.jar", with ".disabled" while it's off. */
  file: string;
  enabled: boolean;
  /** An unzipped pack: listed, but it can't be turned off. */
  folder: boolean;
  size: number;
  name: string;
  version: string;
  description: string;
  /** Modrinth's picture of the project. */
  iconUrl: string | null;
  /** A picture taken from the file itself, as a path in the data folder. */
  iconFile: string | null;
  projectId: string | null;
  versionId: string | null;
  origin: ItemOrigin;
  /** The world a data pack is in. */
  world: string | null;
  /** Something other mods need rather than something picked for itself. */
  library: boolean;
  /** The mods that can't run without it. */
  neededBy: string[];
  sha1: string;
}

export interface ItemUpdate {
  file: string;
  projectId: string;
  versionId: string;
  versionNumber: string;
}

/** A file taken out of an instance, waiting in case it's wanted back. */
export interface RemovedItem {
  id: string;
  file: string;
  at: number;
}

export interface InstanceStats {
  playtimeMs: number;
  sessions: number;
}

/** What an instance does differently on this computer (never synced). Unset means Wisp's setting. */
export interface LocalSettings {
  jvmArgs?: string | null;
  gameWindow?: GameWindow | null;
  hooks?: LaunchHooks | null;
  /** "screenshot:<file>", "none", or unset for its newest screenshot. */
  banner?: string | null;
}

export interface MoveItem {
  file: string;
  name: string;
  versionId?: string | null;
  versionNumber?: string | null;
}

/** What moving to another Minecraft version or loader does to an instance's mods. */
export interface MovePlan {
  updates: MoveItem[];
  unchanged: MoveItem[];
  withoutBuild: MoveItem[];
  unknown: MoveItem[];
}

export interface MovedInstance {
  instance: Instance;
  /** `turnedOn`: mods an earlier move turned off that have a build for this version. */
  moved: { updated: string[]; turnedOff: string[]; turnedOn: string[]; failed: [string, string][] };
  restorePoints: number;
}

/** How far an instance's mods are with the newest Minecraft (crates/wisp-core/src/next_version.rs). */
export interface Readiness {
  gameVersion: string;
  /** The mod loader runs on it. */
  loaderReady: boolean;
  /** Mods with a build for it, out of the turned-on ones Modrinth knows. */
  ready: number;
  total: number;
  without: string[];
  /** Mods Modrinth doesn't have. */
  unknown: string[];
  checked: number;
}

export interface UpdatedAll {
  updated: string[];
  failed: [string, string][];
}

export type LogKind = "latest" | "older" | "crash";

export interface LogFile {
  /** Relative to the game folder. */
  name: string;
  kind: LogKind;
  size: number;
  modified: number;
}

export interface PackRelease {
  versionId: string;
  versionNumber: string;
  gameVersions: string[];
  published: string;
}

export interface PackUpdates {
  /** The newest version for the instance's Minecraft version. */
  sameGame: PackRelease | null;
  /** The newest of all, when it's for another Minecraft version. */
  newerGame: PackRelease | null;
}

export interface PackUpdated {
  from: string;
  to: string;
  added: number;
  removed: number;
  movedTo: string | null;
}

export interface ExportOptions {
  version: string;
  configs: boolean;
  options: boolean;
}

export interface ExportedFile {
  path: string;
  downloads: number;
  bundled: number;
  bytes: number;
}

// ── Complete application logs (crates/wisp-core/src/applog.rs, src-tauri/src/logs.rs) ──

export type AppLogLevel = "trace" | "debug" | "info" | "warn" | "error" | "fatal";

export type LogVerbosity = "quiet" | "default" | "detailed" | "extreme";

export type LogCategory =
  | "startup"
  | "settings"
  | "instances"
  | "mods"
  | "worlds"
  | "minecraft"
  | "launch"
  | "sync"
  | "hosting"
  | "connections"
  | "friends"
  | "accounts"
  | "skins"
  | "updates"
  | "fixes"
  | "ui"
  | "system";

export interface LogPrefs {
  verbosity: LogVerbosity;
  hideNoise: boolean;
  retentionDays: number;
  maxTotalMb: number;
}

export interface AppLogEntry {
  id: string;
  at: number;
  level: AppLogLevel;
  tier: LogVerbosity;
  category: LogCategory;
  source: string;
  instanceId?: string | null;
  instanceName?: string | null;
  serverId?: string | null;
  world?: string | null;
  noise: boolean;
  summary: string;
  detail?: string | null;
  data?: unknown;
}

export interface AppLogDay {
  /** Local calendar date: YYYY-MM-DD. */
  date: string;
  count: number;
  bytes: number;
  warnCount: number;
  errorCount: number;
}

export interface AppLogUsage {
  bytes: number;
  files: number;
  days: number;
}

export interface AppLogLevelCounts {
  fatal: number;
  error: number;
  warn: number;
  info: number;
  debug: number;
  trace: number;
}

export interface AppLogInstanceRef {
  id: string;
  name: string;
}

export interface AppLogQuery {
  startMs?: number | null;
  endMs?: number | null;
  verbosity: LogVerbosity;
  levels?: AppLogLevel[];
  categories?: LogCategory[];
  instanceId?: string | null;
  hideNoise: boolean;
  search?: string | null;
  /** Only entries recorded before this one: ids go up in the order entries are recorded. */
  beforeId?: string | null;
  limit?: number;
}

export interface AppLogPage {
  entries: AppLogEntry[];
  hasMore: boolean;
  hiddenNoise: number;
  counts: AppLogLevelCounts;
  instances: AppLogInstanceRef[];
}

export interface UiLogInput {
  at?: number;
  level: AppLogLevel;
  tier?: LogVerbosity;
  category: LogCategory;
  source: string;
  summary: string;
  detail?: string | null;
  noise?: boolean;
  instanceId?: string | null;
  instanceName?: string | null;
  data?: unknown;
}

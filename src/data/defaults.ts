import type { HomeSnapshot, Settings } from "./types";

/** Mirrors `Settings::default()` in crates/wisp-core/src/settings.rs. */
export const DEFAULT_SETTINGS: Settings = {
  notifications: { desktop: true, friendRequests: true, messages: true, invites: true, friendActivity: false, servers: true, quietWhilePlaying: true, sound: false },
  welcomed: false,
  intro: "full",
  sidebarCollapsed: false,
  startPage: "home",
  whilePlaying: "hide",
  motion: "system",
  look: "modern",
  material: "moss",
  nativeView: "river",
  home: { worlds: true, quickActions: true, modpacks: true, news: true },
  memoryMb: 4096,
  gameWindow: { mode: "default", width: 1280, height: 720 },
  jvmArgs: "",
  javaPaths: {},
  curseforgeApiKey: "",
  hooks: { preLaunch: "", wrapper: "", postExit: "" },
  newInstances: { copyOptionsFrom: null, skipWelcome: false, skipTutorial: false, autoJumpOff: false },
  shareOptions: true,
  concurrentDownloads: 16,
  externalImages: true,
  sync: { worlds: true, instances: true, options: true, servers: true, resourcePacks: true, screenshots: false, settleConflicts: true },
  journal: { autoRestorePoints: true, keepRestorePoints: 10, askForNote: true, pictures: false },
  logs: { verbosity: "default", hideNoise: true, retentionDays: 30, maxTotalMb: 100 },
};

/** Used if reading the local library fails, so every screen still renders its empty states. */
export const EMPTY_HOME: HomeSnapshot = {
  account: null,
  device: { name: "This computer", os: "" },
  instances: [],
  servers: [],
  worlds: [],
  sync: { state: "off" },
};

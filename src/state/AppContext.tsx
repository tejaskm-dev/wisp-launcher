import { createContext, useContext } from "react";
import type { InstallTarget } from "../components/install/InstallDialog";
import type { Account, Collection, HomeSnapshot, InstallEvent, LaunchUpdate, NewInstance, PageId, Settings } from "../data/types";

/** The tabs of an instance's page. */
export type InstanceTab = "content" | "worlds" | "screenshots" | "journal" | "servers" | "logs" | "settings";
import type { Toast } from "./useToasts";

export interface AppContextValue {
  page: PageId;
  navigate: (page: PageId) => void;
  /** Null while the library is loading. */
  home: HomeSnapshot | null;
  /** Reloads the library without showing skeletons (after creating an instance, say). */
  refreshHome: () => Promise<void>;
  /** Null while settings are loading. */
  settings: Settings | null;
  /** Applies at once and saves shortly after. Pass a function to build the patch from the current settings. */
  updateSettings: (patch: SettingsPatch) => void;
  notify: (toast: Omit<Toast, "id">) => void;
  /** For features whose interface exists but whose launcher work isn't built yet. */
  comingSoon: (feature: string) => void;
  openNewInstance: () => void;
  /** Plays the startup animation again (the preview button in Settings). */
  replayIntro: () => void;
  /** Goes through the welcome again (Settings, Appearance). */
  replayWelcome: () => void;
  /** The latest launch update per instance id, for instances starting, running or just failed. */
  launches: Record<string, LaunchUpdate>;
  /** The world (its folder) each launch opens straight into, when one was asked for. */
  launchWorlds: Record<string, string | null>;
  /** The server (its address) each launch joins straight away, when one was asked for. */
  launchServers: Record<string, string | null>;
  /** Starts an instance (asking for an account first if there isn't one), straight into a world or server if given. */
  play: (instanceId: string, world?: string | null, server?: string | null) => void;
  /** Stops a running game, or cancels a launch still downloading. */
  stop: (instanceId: string) => void;
  /** Clears a failed or crashed launch from view. */
  dismissLaunch: (instanceId: string) => void;
  /** Whether this copy of Wisp can sign in with Microsoft. */
  canSignIn: boolean;
  /** Asks for an account: Microsoft sign-in where it's on, else an offline name where those are allowed. */
  addAccount: (kind?: Account["kind"]) => void;
  /** Opens a Modrinth project's page. */
  openProject: (projectId: string) => void;
  /** Opens a world's page ("<instance id>/<folder>"). */
  openWorld: (worldId: string) => void;
  /** Opens an instance's page, on one of its tabs. */
  openInstance: (instanceId: string, tab?: InstanceTab) => void;
  /** Opens the page of a server hosted on this computer. */
  openHosted: (serverId: string) => void;
  /** Opens the "Host a server" dialog, starting from an instance (and one of its worlds) when given. */
  hostServer: (from?: { instanceId?: string | null; world?: string | null }) => void;
  /** The instance Discover was last opened for (its page's Add), so installs offer it first. */
  discoverFor: string | null;
  openDiscoverFor: (instanceId: string) => void;
  /** Imports worlds (from dropped files, or a file picker), asking which instance if there's a choice. */
  importWorlds: (files?: string[] | null) => void;
  /** Opens "Bring your stuff": everything from the other launchers on this computer. */
  bringOver: () => void;
  /** Opens the install dialog for a project (or a specific version of it). */
  requestInstall: (target: InstallTarget) => void;
  /** Modpack installs running in the background, by job id. */
  installs: Record<string, InstallEvent>;
  startModpackInstall: (target: InstallTarget) => void;
  /** Installs a modpack file (a .mrpack, or a CurseForge zip) as a new instance, in the background. */
  startModpackFileInstall: (path: string, title: string) => void;
  /** Puts a Modrinth collection's projects into an instance, or a new one, in the background. */
  addCollection: (collection: Collection, projectIds: string[], into: { instanceId: string } | { create: NewInstance }) => void;
  /** Makes an instance that follows a friend's setup, in the background. */
  getSetup: (from: string, id: string, title: string) => void;
  dismissInstall: (jobId: string) => void;
  /**
   * Brings in files you have (dropped, or from a file picker when none are given): modpacks become
   * instances, mods and packs go into one (`instanceId` comes first in the list when given).
   */
  importFiles: (files?: string[] | null, instanceId?: string | null) => void;
  /** Goes up whenever the journal changes, so pages showing it reload. */
  journalVersion: number;
  now: number;
}

export type SettingsPatch = Partial<Settings> | ((current: Settings) => Partial<Settings>);

export const AppContext = createContext<AppContextValue | null>(null);

export function useApp(): AppContextValue {
  const value = useContext(AppContext);
  if (!value) throw new Error("useApp must be used inside AppContext");
  return value;
}

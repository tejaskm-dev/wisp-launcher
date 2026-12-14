/**
 * The Skins page's code, most of it three.js for the 3D stage. The app loads it when the page
 * opens; pointing at the account menu (the way there) loads it a moment early.
 */
export const loadSkinsPage = () => import("../pages/SkinsPage");

/** Starts loading the Skins page ahead of time. A failure is ignored: opening the page tries again. */
export function preloadSkinsPage() {
  loadSkinsPage().catch(() => {});
}

/** The code of the pages the sidebar opens, so pointing at an entry can fetch it early. */
export const sidebarPageCode = {
  instances: () => import("../pages/InstancesPage"),
  worlds: () => import("../pages/WorldsPage"),
  discover: () => import("../pages/DiscoverPage"),
  journal: () => import("../pages/JournalPage"),
  friends: () => import("../pages/FriendsPage"),
  sync: () => import("../pages/SyncPage"),
  settings: () => import("../pages/SettingsPage"),
} as const;

/**
 * Starts loading a page's code when the pointer reaches its sidebar entry, so the page is ready by
 * the click and opens with its entrance instead of a blank moment. Loaded once; a failure is
 * ignored (opening the page tries again).
 */
export function preloadPage(id: string) {
  const load = (sidebarPageCode as Record<string, (() => Promise<unknown>) | undefined>)[id];
  load?.().catch(() => {});
}

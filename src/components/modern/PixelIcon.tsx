import { cn } from "../../lib/cn";
import { useLook } from "../../lib/look";
import type { Look } from "../../data/types";

/**
 * The pixel icons (generated art), by file name: Wisp's own set in assets/modern/icons, and each other
 * look's set, when it has one, in assets/<look>/icons under the same names. A look without its own
 * picture of an icon borrows Wisp's.
 */
const FILES = import.meta.glob<string>("../../assets/{modern,azure,native}/icons/*.webp", { eager: true, import: "default" });
type IconSet = Record<string, string>;
const SETS: Record<string, IconSet> = {};
for (const [path, url] of Object.entries(FILES)) {
  // "../../assets/azure/icons/home.webp" is Azure's "home".
  const parts = path.split("/");
  const look = parts[parts.length - 3];
  const name = parts[parts.length - 1].slice(0, -".webp".length);
  (SETS[look] ??= {})[name] = url;
}
const WISP_ICONS: IconSet = SETS.modern ?? {};
const iconsFor = (look: Look): IconSet => (look === "azure" || look === "native" ? { ...WISP_ICONS, ...SETS[look] } : WISP_ICONS);

// The same pictures as CSS variables (--px-home, --px-search, ...), so kit.css can lay them over the
// line icons in shared components without bundling each picture twice. Each look's own set overrides
// Wisp's under its data-skin.
if (typeof document !== "undefined" && !document.querySelector("style[data-pixel-icons]")) {
  const style = document.createElement("style");
  style.dataset.pixelIcons = "";
  const vars = (set: IconSet) =>
    Object.entries(set)
      .map(([name, url]) => `--px-${name}:url("${url}")`)
      .join(";");
  style.textContent = [`:root{${vars(WISP_ICONS)}}`, ...(["azure", "native"] as const).filter((look) => SETS[look]).map((look) => `:root[data-skin="${look}"]{${vars(SETS[look])}}`)].join("");
  document.head.append(style);
}

export type PixelIconName =
  | "home"
  | "crate"
  | "globe"
  | "compass"
  | "book"
  | "friends"
  | "gear"
  | "search"
  | "chime"
  | "play"
  | "download"
  | "folder"
  | "trash"
  | "plus"
  | "close"
  | "chevron"
  | "cloud"
  | "server"
  | "lantern"
  | "skin"
  | "camera"
  | "mods"
  | "link"
  | "more";

/** One of the look's pixel icons, where line icons would look foreign beside the pixel art. */
export function PixelIcon({ name, size = 22, className }: { name: PixelIconName; size?: number; className?: string }) {
  const icons = iconsFor(useLook());
  return <img src={icons[name]} alt="" aria-hidden="true" draggable={false} width={size} height={size} className={cn("pixel-icon shrink-0 select-none", className)} />;
}

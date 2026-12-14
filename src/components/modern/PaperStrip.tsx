import { m } from "motion/react";
import { useState, type FocusEvent, type PointerEvent } from "react";
import endPiece from "../../assets/azure/strip/end.webp";
import marker from "../../assets/azure/strip/marker.webp";
import markerHover from "../../assets/azure/strip/marker-hover.webp";
import paper from "../../assets/azure/strip/paper.webp";
import rod from "../../assets/azure/strip/rod.webp";
import type { PageId } from "../../data/types";
import { cn } from "../../lib/cn";
import { easeOutExpo } from "../../lib/motion";
import { isMac, modKey } from "../../lib/platform";
import { preloadPage } from "../../lib/preload";
import { useApp } from "../../state/AppContext";
import { NAV_ITEMS, navParent } from "../sidebar/nav";
import { RailTooltip, type RailTip } from "../sidebar/RailTooltip";
import { useLookArt } from "./art";
import type { Entrance } from "./Scene";
import "./modern.css";

/** The banner's width on screen; its pieces are all cut at the paper's width (89 px), so they scale together. */
const WIDTH = 60;
const SCALE = WIDTH / 89;
/** The rod, a little wider than the paper, with its cord and knot above. */
const ROD = { width: WIDTH * 1.6, height: (WIDTH * 1.6 * 78) / 172 };
/** How far the paper's top tucks up behind the rod. */
const TUCK = 12;
/** The pointed end and its tassel; its top is still plain paper, so the last row can sit over it. */
const END = { height: 242 * SCALE, plain: 30 * SCALE };
/** Row height plus the gap: how far the marker moves per page. */
const ROW = 40;
const STEP = 44;
/** The cord between the pages and Settings. */
const RULE = 13;
/** Space above the first icon, under the rod. */
const LEAD = 14;
const MARKER = { width: 72 * 0.6, height: 78 * 0.6 };

/** The banner's own icons: moon silver, and lit cyan for the page you're on. */
const ICONS = import.meta.glob<string>("../../assets/azure/strip/{icon,lit}-*.webp", { eager: true, import: "default" });
const ICON_OF: Record<string, string> = {
  home: "home",
  instances: "crate",
  worlds: "globe",
  discover: "compass",
  journal: "book",
  friends: "friends",
  settings: "gear",
};
const icon = (kind: "icon" | "lit", page: PageId) => ICONS[`../../assets/azure/strip/${kind}-${ICON_OF[page] ?? "home"}.webp`];

const ITEMS: { id: PageId; label: string }[] = [...NAV_ITEMS.map((item) => ({ id: item.id, label: item.label })), { id: "settings", label: "Settings" }];

/**
 * Azure's navigation: a narrow banner of indigo washi paper hanging from a rod, icons only. The page
 * you're on is pinned on a scrap of moon-white paper and its icon lights cyan. It drops in on its
 * cord when Wisp starts, and swings a little when you change page.
 */
export function PaperStrip({ entrance }: { entrance: Entrance }) {
  const { page, navigate } = useApp();
  const art = useLookArt();
  const pace = entrance === "full" ? 1 : entrance === "quick" ? 0.45 : 0;
  const [tip, setTip] = useState<RailTip | null>(null);

  const pages = ITEMS.length - 1;
  const parent = page === "settings" ? "settings" : navParent(page);
  const activeIndex = ITEMS.findIndex((item) => item.id === parent);
  const rowTop = (index: number) => LEAD + (index === pages ? pages * STEP - (STEP - ROW) + RULE : index * STEP);
  const navHeight = rowTop(pages) + ROW;
  // The plain paper runs to the last row; the pointed end's plain top takes the rest.
  const body = Math.max(0, navHeight + 8 - END.plain);

  const showTip = (element: HTMLElement, label: string, hint: string) => {
    const box = element.getBoundingClientRect();
    setTip({ label, hint, left: box.right + 22, centerY: box.top + box.height / 2 });
  };

  return (
    <>
      <m.aside aria-label="Sidebar" className="relative z-20 flex w-[128px] shrink-0 flex-col items-start">
        {/* The window drags from the top strip; macOS draws its traffic lights there. */}
        <div data-tauri-drag-region className="absolute inset-x-0 top-0 h-12" />

        <m.a
          href="#home"
          aria-label="Wisp home"
          onClick={(event) => {
            event.preventDefault();
            navigate("home");
          }}
          initial={entrance ? { opacity: 0, y: -6 } : false}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.6 * pace, delay: 0.05 * pace, ease: easeOutExpo }}
          className={cn("group relative flex w-fit items-center self-center rounded-xl", isMac ? "mt-10" : "mt-3")}
        >
          <img
            src={art.wordmark}
            alt=""
            draggable={false}
            className="block h-[48px] w-auto max-w-none origin-left drop-shadow-[0_6px_14px_rgba(0,0,0,0.55)] transition-transform duration-300 ease-out-expo group-hover:-translate-y-0.5 group-hover:-rotate-2"
            style={{ aspectRatio: art.wordmarkRatio }}
          />
        </m.a>

        {/* The banner hangs from its rod: it drops in and swings to rest, pivoting on the knot. */}
        <m.div
          className="relative ml-[34px]"
          style={{ width: WIDTH, marginTop: ROD.height - TUCK + 14, originX: 0.5, originY: 0 }}
          initial={entrance ? { opacity: 0, y: -60, rotate: -6 } : false}
          animate={{ opacity: 1, y: 0, rotate: 0 }}
          transition={{
            opacity: { duration: 0.3 * pace, delay: 0.2 * pace },
            y: { type: "spring", stiffness: 140, damping: 13, delay: 0.2 * pace },
            rotate: { type: "spring", stiffness: 70, damping: 6, delay: 0.25 * pace },
          }}
        >
          <div className="drop-shadow-[0_16px_24px_rgba(0,0,0,0.5)]">
            <div style={{ height: body, backgroundImage: `url(${paper})`, backgroundSize: "100% auto", backgroundRepeat: "repeat-y" }} />
            {/* The pointed end and its tassel: the tassel swings when you change page. */}
            <m.img
              key={activeIndex}
              src={endPiece}
              alt=""
              draggable={false}
              className="-mt-px block w-full"
              style={{ height: END.height, originX: 0.5, originY: 0 }}
              initial={{ rotate: 0 }}
              animate={{ rotate: [0, 1.6, -1.2, 0.5, 0] }}
              transition={{ duration: 1.4, ease: "easeOut" }}
            />
          </div>
          <img
            src={rod}
            alt=""
            draggable={false}
            className="pointer-events-none absolute left-1/2 z-10 max-w-none -translate-x-1/2"
            style={{ width: ROD.width, height: ROD.height, top: -(ROD.height - TUCK) }}
          />

          <nav aria-label="Main" className="absolute inset-x-0 top-0" style={{ height: navHeight }}>
            {activeIndex >= 0 && (
              <m.span
                aria-hidden="true"
                className="strip-marker absolute left-1/2"
                style={{ width: MARKER.width, height: MARKER.height, marginLeft: -MARKER.width / 2 }}
                initial={false}
                animate={{ y: rowTop(activeIndex) + (ROW - MARKER.height) / 2 + 1 }}
                transition={{ type: "spring", stiffness: 420, damping: 32 }}
              >
                <m.img
                  key={activeIndex}
                  src={marker}
                  alt=""
                  draggable={false}
                  className="size-full"
                  style={{ originX: 0.5, originY: 0.05 }}
                  initial={{ rotate: -5 }}
                  animate={{ rotate: [-5, 3, -1, 0] }}
                  transition={{ duration: 0.7, ease: "easeOut" }}
                />
              </m.span>
            )}
            <span aria-hidden="true" className="strip-cord absolute inset-x-[10px] block" style={{ top: rowTop(pages) - RULE / 2 - 3 }} />
            {ITEMS.map((item, index) => {
              const shortcut = item.id === "settings" ? `${modKey},` : `${modKey}${index + 1}`;
              const active = index === activeIndex;
              return (
                <m.a
                  key={item.id}
                  href={`#${item.id}`}
                  aria-current={active ? "page" : undefined}
                  aria-label={item.label}
                  onClick={(event) => {
                    event.preventDefault();
                    navigate(item.id);
                  }}
                  onPointerEnter={(event: PointerEvent<HTMLElement>) => {
                    preloadPage(item.id);
                    showTip(event.currentTarget, item.label, shortcut);
                  }}
                  onPointerLeave={() => setTip(null)}
                  onFocus={(event: FocusEvent<HTMLElement>) => {
                    preloadPage(item.id);
                    showTip(event.currentTarget, item.label, shortcut);
                  }}
                  onBlur={() => setTip(null)}
                  initial={entrance ? { opacity: 0, scale: 0.6 } : false}
                  animate={{ opacity: 1, scale: 1 }}
                  transition={{ duration: 0.45, delay: entrance ? (0.7 + index * 0.06) * pace : 0, ease: easeOutExpo }}
                  className="group absolute inset-x-0 z-10 flex items-center justify-center outline-none"
                  style={{ top: rowTop(index), height: ROW }}
                >
                  {!active && (
                    <img
                      src={markerHover}
                      alt=""
                      aria-hidden="true"
                      draggable={false}
                      className="absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 opacity-0 transition-opacity duration-200 group-hover:opacity-70 group-focus-visible:opacity-70"
                      style={{ width: MARKER.width, height: MARKER.height }}
                    />
                  )}
                  <img
                    src={icon(active ? "lit" : "icon", item.id)}
                    alt=""
                    aria-hidden="true"
                    draggable={false}
                    className={cn(
                      "relative h-[24px] w-auto transition-transform duration-300 ease-out-expo",
                      active ? "strip-lit" : "strip-icon opacity-85 group-hover:opacity-100",
                      item.id === "settings" ? "group-hover:rotate-45" : "group-hover:-translate-y-0.5",
                    )}
                  />
                </m.a>
              );
            })}
          </nav>
        </m.div>
      </m.aside>
      <RailTooltip tip={tip} />
    </>
  );
}

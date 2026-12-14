import { m } from "motion/react";
import { useEffect, useState, type CSSProperties, type FocusEvent, type PointerEvent, type ReactNode } from "react";
import { testerBuild } from "../../data/api";
import type { PageId } from "../../data/types";
import { cn } from "../../lib/cn";
import { easeOutExpo } from "../../lib/motion";
import { isMac, modKey } from "../../lib/platform";
import { preloadPage } from "../../lib/preload";
import { useApp } from "../../state/AppContext";
import { Sparkle } from "../brand/Sparkle";
import { NAV_ITEMS, navParent } from "../sidebar/nav";
import { RailTooltip, type RailTip } from "../sidebar/RailTooltip";
import { MODERN_ART, MODERN_LOGO } from "./art";
import type { Entrance } from "./Scene";
import { PixelIcon, type PixelIconName } from "./PixelIcon";
import "./modern.css";

const FABRIC_WIDE = 180;
const FABRIC_NARROW = 84;
/** Row height plus the gap: how far the paper tag moves per page. */
const STEP = 48;
const ROW = 44;
/** The thin rule between the pages and Settings. */
const RULE = 17;
/** The rod picture's size, and how far its bar overlaps the cloth's top edge (as a share of its height). */
const ROD = { width: 467, height: 209, overlap: 0.19 };
const TIP_RATIO = 174 / 343;

type Item = { id: PageId; label: string; icon: (props: { size: number; strokeWidth: number }) => ReactNode };

/** Each page's pixel icon on the banner. */
const PIXEL: Partial<Record<PageId, PixelIconName>> = {
  home: "home",
  instances: "crate",
  worlds: "globe",
  discover: "compass",
  journal: "book",
  friends: "friends",
  settings: "gear",
};

const ITEMS: Item[] = NAV_ITEMS.map((item) => {
  const pixel = PIXEL[item.id];
  return { id: item.id, label: item.label, icon: (props) => (pixel ? <PixelIcon name={pixel} size={props.size + 2} /> : <item.icon {...props} aria-hidden="true" />) };
});

/**
 * The Modern look's navigation: a cloth banner hanging from a rod, with a torn paper tag behind the
 * page you're on and a tassel that sways below. It unrolls when Wisp starts.
 */
export function Banner({ entrance }: { entrance: Entrance }) {
  const { page, navigate, settings } = useApp();
  const collapsed = settings?.sidebarCollapsed ?? false;
  const fabric = collapsed ? FABRIC_NARROW : FABRIC_WIDE;
  const rodWidth = fabric + (collapsed ? 26 : 34);
  const rodHeight = (rodWidth * ROD.height) / ROD.width;
  const pace = entrance === "full" ? 1 : entrance === "quick" ? 0.45 : 0;
  const [tip, setTip] = useState<RailTip | null>(null);
  useEffect(() => setTip(null), [collapsed]);

  const parent = page === "settings" ? "settings" : navParent(page);
  const activeIndex = parent === "settings" ? ITEMS.length : ITEMS.findIndex((item) => item.id === parent);
  const tagY = activeIndex === ITEMS.length ? ITEMS.length * STEP + RULE : activeIndex * STEP;

  const handlers = (id: string, label: string, hint: string) => ({
    onPointerEnter: (event: PointerEvent<HTMLElement>) => {
      preloadPage(id);
      if (collapsed) showTip(event.currentTarget, label, hint);
    },
    onPointerLeave: () => setTip(null),
    onFocus: (event: FocusEvent<HTMLElement>) => {
      preloadPage(id);
      if (collapsed) showTip(event.currentTarget, label, hint);
    },
    onBlur: () => setTip(null),
  });
  const showTip = (element: HTMLElement, label: string, hint: string) => {
    const box = element.getBoundingClientRect();
    setTip({ label, hint, left: box.right + 18, centerY: box.top + box.height / 2 });
  };

  return (
    <>
      <m.aside
        aria-label="Sidebar"
        className="relative z-20 flex shrink-0 flex-col transition-[width] duration-300 ease-out-expo"
        style={{ width: collapsed ? FABRIC_NARROW + 52 : FABRIC_WIDE + 56 }}
      >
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
          className={cn("group relative mx-auto flex h-12 w-fit items-center rounded-xl", isMac ? (collapsed ? "mt-11" : "mt-9") : "mt-3")}
        >
          {/* The wordmark, centred over the banner (below macOS's window buttons), a little smaller when the banner is narrow. */}
          <img
            src={MODERN_LOGO.wordmark}
            alt=""
            draggable={false}
            className={cn(
              "block w-auto max-w-none origin-left drop-shadow-[0_6px_14px_rgba(0,0,0,0.55)] transition-[height,transform] duration-300 ease-out-expo group-hover:-translate-y-0.5 group-hover:-rotate-2",
              collapsed ? "h-11" : "h-[54px]",
            )}
            style={{ aspectRatio: MODERN_LOGO.ratio }}
          />
          {/* Beside the wordmark, out of the flow, so the wordmark stays centred over the banner. */}
          {testerBuild && !collapsed && (
            <span className="absolute left-full top-1/2 ml-1 -translate-y-1/2 rounded-full bg-ember/15 px-2 py-0.5 text-[10px] font-bold text-ember-soft" title="Offline accounts are on, and it doesn't update itself. For people who own Minecraft.">
              Tester
            </span>
          )}
        </m.a>

        <div className="relative mx-auto transition-[width] duration-300 ease-out-expo" style={{ width: fabric, marginTop: rodHeight * (1 - ROD.overlap) + (collapsed && isMac ? 10 : 4) }}>
          {/* The rod and its cord, the cloth hanging from its bar. */}
          <m.img
            src={MODERN_ART.rod}
            alt=""
            draggable={false}
            className="pointer-events-none absolute left-1/2 z-10 max-w-none -translate-x-1/2 transition-[width,top] duration-300 ease-out-expo"
            style={{ width: rodWidth, top: -rodHeight * (1 - ROD.overlap) }}
            initial={entrance ? { opacity: 0, y: -10 } : false}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.7 * pace, delay: 0.1 * pace, ease: easeOutExpo }}
          />

          <m.div
            className="relative drop-shadow-[0_18px_28px_rgba(0,0,0,0.45)]"
            initial={entrance ? { clipPath: "inset(0% 0% 100% 0%)" } : false}
            animate={{ clipPath: "inset(0% 0% 0% 0%)" }}
            transition={{ duration: 1.05 * pace, delay: 0.3 * pace, ease: [0.65, 0, 0.35, 1] }}
          >
            <div className="banner-fabric px-[9px] pb-3 pt-[22px]" style={{ "--banner-fabric": `url(${MODERN_ART.fabric})` } as CSSProperties}>
              <nav aria-label="Main" className="relative flex flex-col">
                {activeIndex >= 0 && (
                  <m.span
                    aria-hidden="true"
                    className="parchment-tag absolute inset-x-0 top-0"
                    style={{ height: ROW, "--parchment-tag": `url(${MODERN_ART.tag})` } as CSSProperties}
                    initial={false}
                    animate={{ y: tagY }}
                    transition={{ type: "spring", stiffness: 420, damping: 34 }}
                  >
                    {!collapsed && <Sparkle className="absolute -right-1 -top-1.5 size-3.5 text-ember" />}
                  </m.span>
                )}
                <div className="flex flex-col gap-1">
                  {ITEMS.map((item, index) => (
                    <NavRow
                      key={item.id}
                      item={item}
                      active={index === activeIndex}
                      collapsed={collapsed}
                      shortcut={`${modKey}${index + 1}`}
                      reveal={entrance ? (0.75 + index * 0.06) * pace : null}
                      onSelect={() => navigate(item.id)}
                      {...handlers(item.id, item.label, `${modKey}${index + 1}`)}
                    />
                  ))}
                </div>
                <span aria-hidden="true" className="mx-auto block w-[78%] border-t border-cream/12" style={{ marginBlock: (RULE - 1) / 2 }} />
                <NavRow
                  item={{ id: "settings", label: "Settings", icon: (props) => <PixelIcon name="gear" size={props.size + 2} /> }}
                  active={activeIndex === ITEMS.length}
                  collapsed={collapsed}
                  shortcut={`${modKey},`}
                  reveal={entrance ? (0.75 + ITEMS.length * 0.06) * pace : null}
                  onSelect={() => navigate("settings")}
                  spin
                  {...handlers("settings", "Settings", `${modKey},`)}
                />
              </nav>
            </div>
            <img src={MODERN_ART.tip} alt="" draggable={false} className="-mt-px block w-full" style={{ height: fabric * TIP_RATIO }} />
          </m.div>

          {/* The tassel: it swings when you change page, and sways a little on its own. */}
          <m.div
            className="pointer-events-none absolute left-1/2 top-full -translate-x-1/2"
            style={{ marginTop: -fabric * TIP_RATIO * 0.17 }}
            initial={entrance ? { opacity: 0, y: -22 } : false}
            animate={{ opacity: 1, y: 0 }}
            transition={{ type: "spring", stiffness: 120, damping: 9, delay: 1.2 * pace }}
          >
            <m.div key={activeIndex} style={{ originX: 0.5, originY: 0 }} initial={{ rotate: 0 }} animate={{ rotate: [0, 7, -5, 2.5, 0] }} transition={{ duration: 1.6, ease: "easeOut" }}>
              <img
                src={MODERN_ART.tassel}
                alt=""
                draggable={false}
                className="banner-tassel block"
                style={{ width: collapsed ? 30 : "clamp(28px, calc((100vh - 560px) * 0.28), 40px)" }}
              />
            </m.div>
          </m.div>
        </div>
      </m.aside>
      <RailTooltip tip={collapsed ? tip : null} />
    </>
  );
}

function NavRow({
  item,
  active,
  collapsed,
  shortcut,
  reveal,
  onSelect,
  spin = false,
  ...events
}: {
  item: Item;
  active: boolean;
  collapsed: boolean;
  shortcut: string;
  /** The opening's delay before this row appears, or null to just be there. */
  reveal: number | null;
  onSelect: () => void;
  spin?: boolean;
  onPointerEnter: (event: PointerEvent<HTMLElement>) => void;
  onPointerLeave: () => void;
  onFocus: (event: FocusEvent<HTMLElement>) => void;
  onBlur: () => void;
}) {
  return (
    <m.a
      href={`#${item.id}`}
      aria-current={active ? "page" : undefined}
      aria-label={collapsed ? item.label : undefined}
      onClick={(event) => {
        event.preventDefault();
        onSelect();
      }}
      {...events}
      initial={reveal !== null ? { opacity: 0, x: -6 } : false}
      animate={{ opacity: 1, x: 0 }}
      transition={{ duration: 0.5, delay: reveal ?? 0, ease: easeOutExpo }}
      className={cn(
        "group relative z-10 flex items-center rounded-[10px] font-pixel text-[14.5px] font-medium outline-none transition-colors duration-200 focus-visible:ring-2 focus-visible:ring-cream/40",
        collapsed ? "justify-center" : "gap-2.5 pl-[15px] pr-2.5",
        active ? "text-ink-900" : "text-cream-300 hover:text-cream",
      )}
      style={{ height: ROW }}
    >
      <span className={cn("shrink-0 transition-transform duration-500 ease-out-expo", spin ? "group-hover:rotate-45" : "group-hover:-translate-y-px")}>
        {item.icon({ size: 20, strokeWidth: active ? 2 : 1.7 })}
      </span>
      {!collapsed && <span className="min-w-0 flex-1 truncate">{item.label}</span>}
      {!collapsed && (
        <kbd className={cn("absolute right-2.5 font-sans text-[11px] font-semibold opacity-0 transition-opacity duration-150 group-hover:opacity-100", active ? "text-ink-900/55" : "text-cream/45")}>
          {shortcut}
        </kbd>
      )}
      {!active && <span aria-hidden="true" className="absolute inset-0 -z-10 rounded-[10px] bg-cream/0 transition-colors duration-200 group-hover:bg-cream/6" />}
    </m.a>
  );
}

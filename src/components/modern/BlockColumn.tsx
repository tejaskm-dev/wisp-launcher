import { m } from "motion/react";
import { useState, type FocusEvent, type PointerEvent } from "react";
import type { PageId } from "../../data/types";
import { cn } from "../../lib/cn";
import { easeOutExpo } from "../../lib/motion";
import { isMac, modKey } from "../../lib/platform";
import { preloadPage } from "../../lib/preload";
import { useApp } from "../../state/AppContext";
import { NAV_ITEMS, navParent } from "../sidebar/nav";
import { RailTooltip, type RailTip } from "../sidebar/RailTooltip";
import { useLookArt } from "./art";
import { PixelIcon, type PixelIconName } from "./PixelIcon";
import type { Entrance } from "./Scene";

/** One block, and the step from one to the next. */
const BLOCK = 46;
const STEP = 54;
/** The extra gap before Settings. */
const GAP = 14;

const ICON_OF: Record<string, PixelIconName> = {
  home: "home",
  instances: "crate",
  worlds: "globe",
  discover: "compass",
  journal: "book",
  friends: "friends",
  settings: "gear",
};
const ITEMS: { id: PageId; label: string }[] = [...NAV_ITEMS.map((item) => ({ id: item.id, label: item.label })), { id: "settings", label: "Settings" }];

/**
 * Native's navigation: a slim column of square blocks in the picked button style (native.css), each
 * with its pixel icon. The page you're on is pressed in, with a ring of the style's own light that
 * slides from block to block. When Wisp starts, the blocks drop in one after another and land.
 */
export function BlockColumn({ entrance }: { entrance: Entrance }) {
  const { page, navigate } = useApp();
  const art = useLookArt();
  const pace = entrance === "full" ? 1 : entrance === "quick" ? 0.45 : 0;
  const [tip, setTip] = useState<RailTip | null>(null);

  const pages = ITEMS.length - 1;
  const parent = page === "settings" ? "settings" : navParent(page);
  const activeIndex = ITEMS.findIndex((item) => item.id === parent);
  const top = (index: number) => index * STEP + (index === pages ? GAP : 0);

  const showTip = (element: HTMLElement, label: string, hint: string) => {
    const box = element.getBoundingClientRect();
    setTip({ label, hint, left: box.right + 14, centerY: box.top + box.height / 2 });
  };

  return (
    <>
      <aside aria-label="Sidebar" className="relative z-20 flex w-[124px] shrink-0 flex-col items-center">
        {/* The window drags from the top strip; macOS draws its traffic lights there. */}
        <div data-tauri-drag-region className="absolute inset-x-0 top-0 h-12" />

        <m.a
          href="#home"
          aria-label="Wisp home"
          onClick={(event) => {
            event.preventDefault();
            navigate("home");
          }}
          initial={entrance ? { opacity: 0, y: -10, scale: 0.9 } : false}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          transition={{ duration: 0.6 * pace, delay: 0.05 * pace, ease: easeOutExpo }}
          className={cn("group relative block w-fit", isMac ? "mt-10" : "mt-3")}
        >
          <img
            src={art.wordmark}
            alt=""
            draggable={false}
            className="block h-[50px] w-auto max-w-none drop-shadow-[0_5px_10px_rgba(0,0,0,0.45)] transition-transform duration-300 ease-out-expo group-hover:-translate-y-0.5 group-hover:-rotate-2"
            style={{ aspectRatio: art.wordmarkRatio }}
          />
        </m.a>

        <nav aria-label="Main" className="relative mt-7" style={{ width: BLOCK, height: top(pages) + BLOCK }}>
          {activeIndex >= 0 && (
            <m.span
              aria-hidden="true"
              className="native-ring absolute -inset-x-[5px] block"
              style={{ height: BLOCK + 10, top: -5 }}
              initial={false}
              animate={{ y: top(activeIndex) }}
              transition={{ type: "spring", stiffness: 420, damping: 32 }}
            />
          )}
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
                initial={entrance ? { opacity: 0, y: -70, scaleY: 1 } : false}
                animate={{ opacity: 1, y: 0, scaleY: entrance ? [1, 1, 0.86, 1.04, 1] : 1 }}
                transition={{
                  opacity: { duration: 0.2, delay: entrance ? (0.55 + index * 0.08) * pace : 0 },
                  y: { type: "spring", stiffness: 520, damping: 26, delay: entrance ? (0.55 + index * 0.08) * pace : 0 },
                  scaleY: { duration: 0.5, times: [0, 0.45, 0.6, 0.8, 1], delay: entrance ? (0.55 + index * 0.08) * pace : 0 },
                }}
                className={cn("native-block group absolute left-0 grid place-items-center outline-none", active && "native-block-down")}
                style={{ top: top(index), width: BLOCK, height: BLOCK, originY: 1 }}
              >
                <PixelIcon
                  name={ICON_OF[item.id] ?? "home"}
                  size={24}
                  className={cn(
                    "relative transition-transform duration-300 ease-out-expo",
                    active ? "translate-y-px" : item.id === "settings" ? "group-hover:rotate-45" : "group-hover:-translate-y-0.5",
                  )}
                />
              </m.a>
            );
          })}
        </nav>
      </aside>
      <RailTooltip tip={tip} />
    </>
  );
}

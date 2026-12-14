import { X } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useEffect, useRef, useState } from "react";
import type { SyncStatus } from "../../data/types";
import { cn } from "../../lib/cn";
import { modKey } from "../../lib/platform";
import { useApp } from "../../state/AppContext";
import { BellIcon, NotificationCenter } from "../notifications/NotificationCenter";
import { useNotifications } from "../notifications/useNotifications";
import { AccountButton } from "../sidebar/AccountButton";
import { chipKey, SyncChip } from "../TopBar";
import { Popover } from "../ui/Popover";
import { PixelIcon } from "./PixelIcon";
import { useSceneCue } from "./sceneCues";

/** Glassy-dark pills that read over the scene without blurring it (blur would redraw as it moves). */
const PILL = "whitespace-nowrap border border-cream/12 bg-ink-950/50 text-cream/85 transition-colors hover:border-cream/30 hover:text-cream";

interface ModernTopBarProps {
  sync: SyncStatus | null;
  onOpenSync: () => void;
  query: string;
  onQueryChange: (query: string) => void;
  /** Over Home's scene the bar is clear; elsewhere (and once Home scrolls down) it fades the page out under it. */
  onHome: boolean;
}

/** The Modern look's top bar: search, sync, notifications and your account, at the right. */
export function ModernTopBar({ sync, onOpenSync, query, onQueryChange, onHome }: ModernTopBarProps) {
  const scrolledPast = useSceneCue((cues) => cues.dim >= 0.9);
  const headerRef = useRef<HTMLElement>(null);
  // Elsewhere the bar is clear at the top of a page, and fades the page out under it once you scroll.
  const [scrolled, setScrolled] = useState(false);
  useEffect(() => {
    const scroller = headerRef.current?.closest("main");
    if (!scroller) return;
    const onScroll = () => setScrolled(scroller.scrollTop > 8);
    onScroll();
    scroller.addEventListener("scroll", onScroll, { passive: true });
    return () => scroller.removeEventListener("scroll", onScroll);
  }, []);
  const clear = onHome ? !scrolledPast : !scrolled;
  const searchRef = useRef<HTMLInputElement>(null);
  const bellRef = useRef<HTMLButtonElement>(null);
  const [searching, setSearching] = useState(false);
  const [inboxOpen, setInboxOpen] = useState(false);
  const { now } = useApp();
  const inbox = useNotifications();
  const open = searching || query !== "";

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setSearching(true);
        requestAnimationFrame(() => {
          searchRef.current?.focus();
          searchRef.current?.select();
        });
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <header
      ref={headerRef}
      data-tauri-drag-region
      data-top-bar
      className={cn(
        "top-bar-shade sticky top-0 z-30 flex h-16 items-center justify-end gap-2.5 px-6",
      )}
      data-shaded={clear ? undefined : ""}
    >
      <m.div
        role="search"
        initial={false}
        animate={{ width: open ? 340 : 158 }}
        transition={{ type: "spring", stiffness: 380, damping: 34 }}
        className={cn("flex h-10 items-center gap-2.5 overflow-hidden rounded-full pl-3.5 pr-2", PILL, open && "border-cream/25 bg-ink-950/75")}
        onClick={() => {
          setSearching(true);
          searchRef.current?.focus();
        }}
      >
        <PixelIcon name="search" size={18} />
        <label className="sr-only" htmlFor="modern-search">
          Search Modrinth
        </label>
        <input
          id="modern-search"
          ref={searchRef}
          type="search"
          value={query}
          onFocus={() => setSearching(true)}
          onBlur={() => setSearching(false)}
          onChange={(event) => onQueryChange(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== "Escape") return;
            if (query) onQueryChange("");
            else event.currentTarget.blur();
          }}
          placeholder={open ? "Modpacks, mods and shaders…" : "Search"}
          spellCheck={false}
          className="min-w-0 flex-1 bg-transparent text-[14px] text-cream outline-none placeholder:text-cream/55 [&::-webkit-search-cancel-button]:hidden"
        />
        <AnimatePresence initial={false} mode="popLayout">
          {query ? (
            <m.button
              key="clear"
              type="button"
              aria-label="Clear search"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              onClick={(event) => {
                event.stopPropagation();
                onQueryChange("");
                searchRef.current?.focus();
              }}
              className="grid size-7 shrink-0 place-items-center rounded-full text-cream/60 hover:bg-cream/10 hover:text-cream"
            >
              <X size={14} aria-hidden="true" />
            </m.button>
          ) : (
            <m.kbd key="kbd" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} className="shrink-0 rounded-full bg-cream/10 px-2 py-0.5 font-sans text-[11px] font-semibold text-cream/70">
              {modKey}K
            </m.kbd>
          )}
        </AnimatePresence>
      </m.div>

      <AnimatePresence initial={false} mode="popLayout">
        {sync && (
          <SyncChip
            key={chipKey(sync)}
            sync={sync}
            onOpen={onOpenSync}
            className={cn("flex h-10 items-center gap-2 rounded-full px-3.5 text-[13px] font-semibold", PILL)}
          />
        )}
      </AnimatePresence>

      <button
        ref={bellRef}
        type="button"
        aria-label={inbox.list.unread > 0 ? `Notifications, ${inbox.list.unread} new` : "Notifications"}
        aria-expanded={inboxOpen}
        onClick={() => setInboxOpen((value) => !value)}
        className={cn("grid size-10 place-items-center rounded-full", PILL, "aria-expanded:border-cream/30 aria-expanded:text-cream")}
      >
        <BellIcon unread={inbox.list.unread} />
      </button>
      <Popover open={inboxOpen} anchorRef={bellRef} placement="bottom-end" onClose={() => setInboxOpen(false)} label="Notifications">
        <NotificationCenter
          list={inbox.list}
          now={now}
          onOpen={(item) => {
            inbox.open(item);
            if (item.target) setInboxOpen(false);
          }}
          onRead={inbox.read}
          onReadAll={inbox.readAll}
          onDismiss={inbox.dismiss}
          onClear={inbox.clear}
          onAction={async (item, action) => {
            await inbox.act(item, action);
            if (action.kind !== "accept-friend" && action.kind !== "decline-friend") setInboxOpen(false);
          }}
          onSettings={() => {
            setInboxOpen(false);
            inbox.openSettings();
          }}
        />
      </Popover>

      <AccountButton collapsed={false} pill />
    </header>
  );
}

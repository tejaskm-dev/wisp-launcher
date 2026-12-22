import { Cloud, CloudAlert, CloudCheck, CloudUpload, Hourglass, Search, TriangleAlert, X, type LucideIcon } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useEffect, useRef, useState } from "react";
import type { SyncStatus } from "../data/types";
import { cn } from "../lib/cn";
import { modKey } from "../lib/platform";
import { useApp } from "../state/AppContext";
import { useSyncLive } from "../state/sync";
import { BellIcon, NotificationCenter } from "./notifications/NotificationCenter";
import { useNotifications } from "./notifications/useNotifications";
import { describeChip, type ChipView } from "./sync/describe";
import { Popover } from "./ui/Popover";

interface TopBarProps {
  /** Null while the library is loading. */
  sync: SyncStatus | null;
  onOpenSync: () => void;
  /** False while the startup intro covers the screen. */
  revealed: boolean;
  /** The Discover search. Typing here from any page opens Discover with the results. */
  query: string;
  onQueryChange: (query: string) => void;
}

export function TopBar({ sync, onOpenSync, revealed, query, onQueryChange }: TopBarProps) {
  const searchRef = useRef<HTMLInputElement>(null);
  const bellRef = useRef<HTMLButtonElement>(null);
  const [inboxOpen, setInboxOpen] = useState(false);
  const { now } = useApp();
  const inbox = useNotifications();

  // ⌘K / Ctrl+K jumps to search from anywhere.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <m.header
      data-tauri-drag-region
      data-top-bar
      initial={false}
      animate={revealed ? { opacity: 1, y: 0 } : { opacity: 0, y: -8 }}
      transition={{ duration: 0.45, ease: "easeOut", delay: revealed ? 0.12 : 0 }}
      className="sticky top-0 z-30 flex items-center gap-4 bg-linear-to-b from-ink-900 from-60% to-ink-900/0 px-7 pb-6 pt-5"
    >
      <div role="search" className="w-full max-w-[560px]">
        <label className="flex h-[46px] items-center gap-3 rounded-full border border-cream/10 bg-ink-800 pl-[18px] pr-2 text-mute transition-colors focus-within:border-cream/30 focus-within:bg-ink-700">
          <Search size={18} aria-hidden="true" />
          <span className="sr-only">Search Modrinth</span>
          <input
            ref={searchRef}
            type="search"
            value={query}
            onChange={(event) => onQueryChange(event.target.value)}
            onKeyDown={(event) => {
              if (event.key !== "Escape") return;
              if (query) onQueryChange("");
              else event.currentTarget.blur();
            }}
            placeholder="Search modpacks, mods and shaders…"
            spellCheck={false}
            className="min-w-0 flex-1 bg-transparent text-[15px] text-cream outline-none placeholder:text-mute [&::-webkit-search-cancel-button]:hidden"
          />
          {query ? (
            <button
              type="button"
              aria-label="Clear search"
              onClick={() => {
                onQueryChange("");
                searchRef.current?.focus();
              }}
              className="grid size-8 place-items-center rounded-full text-mute transition-colors hover:bg-cream/10 hover:text-cream"
            >
              <X size={16} aria-hidden="true" />
            </button>
          ) : (
            <kbd className="rounded-full bg-cream/10 px-2.5 py-1 font-sans text-[13px] font-semibold text-cream-200">{modKey}K</kbd>
          )}
        </label>
      </div>

      <div className="ml-auto flex items-center gap-2">
        <AnimatePresence initial={false} mode="popLayout">
          {sync && <SyncChip key={chipKey(sync)} sync={sync} onOpen={onOpenSync} />}
        </AnimatePresence>

        <button
          ref={bellRef}
          type="button"
          aria-label={inbox.list.unread > 0 ? `Notifications, ${inbox.list.unread} new` : "Notifications"}
          aria-expanded={inboxOpen}
          onClick={() => setInboxOpen((open) => !open)}
          className="grid size-10 place-items-center rounded-xl text-cream-400 transition-colors hover:bg-cream/5 hover:text-cream aria-expanded:bg-cream/8 aria-expanded:text-cream"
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
      </div>
    </m.header>
  );
}

/** Only turning sync on or off swaps the chip; everything else changes in place. */
export function chipKey(sync: SyncStatus): string {
  return sync.state;
}

const CHIP: Record<ChipView["icon"], { icon: LucideIcon; tone: string }> = {
  cloud: { icon: Cloud, tone: "text-cream-300" },
  check: { icon: CloudCheck, tone: "text-moss" },
  moving: { icon: CloudUpload, tone: "text-amber" },
  wait: { icon: Hourglass, tone: "text-amber" },
  choose: { icon: TriangleAlert, tone: "text-coral" },
  trouble: { icon: CloudAlert, tone: "text-coral" },
};

/**
 * Where sync stands, in a word, and the way to its page. Wide enough for its everyday words, so
 * going from "Synced" to "Syncing" and back moves nothing beside it.
 */
export function SyncChip({ sync, onOpen, className }: { sync: SyncStatus; onOpen: () => void; className?: string }) {
  const overview = useSyncLive((live) => live.overview);
  const busy = useSyncLive((live) => live.activity !== null);
  const starting = useSyncLive((live) => live.starting !== null);
  const view = describeChip(sync, { overview, busy, starting });
  const { icon: Icon, tone } = CHIP[view.icon];
  return (
    <m.button
      type="button"
      onClick={onOpen}
      aria-label={sync.state === "off" && !starting ? view.label : `Cloud sync: ${view.label}`}
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: -6 }}
      title={sync.state === "on" ? (overview?.trouble?.advice ?? sync.message ?? `Syncing with ${sync.label}`) : "Keep your worlds on every computer"}
      className={cn(
        className ??
          "flex h-9 items-center gap-2 rounded-full border border-cream/10 px-3.5 text-[13px] font-semibold text-cream-400 transition-colors hover:border-cream/25 hover:text-cream",
        "min-w-[106px] max-w-[230px]",
      )}
    >
      <Icon size={14} className={cn("shrink-0", tone)} aria-hidden="true" />
      <span className="truncate">{view.label}</span>
    </m.button>
  );
}

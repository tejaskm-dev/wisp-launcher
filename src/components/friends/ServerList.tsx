import { Bell, BellOff, ChevronDown, LogIn, MessageCircle, Settings2, Trash2, VolumeX } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { createPortal } from "react-dom";
import type { ServerChatSummary } from "../../data/types";
import { cn } from "../../lib/cn";
import { firstServers, isServerUp, listServers, serverRowLine } from "../../lib/friends";
import { useLatest } from "../../lib/hooks";
import { Ghost } from "../brand/Ghost";
import { Button } from "../ui/Button";
import { ContextMenu, type MenuAt, type MenuItem } from "../ui/ContextMenu";
import { Dialog } from "../ui/Dialog";
import { RailRow } from "./RailRow";
import { openServer, sameSelection, stepThrough, type Selection } from "./selection";
import { ServerTile } from "./ServerTile";

/** What can be done with a server from its row, its header and its details. */
export interface ServerDoes {
  setMuted: (server: ServerChatSummary, muted: boolean) => void;
  /** Takes it off the list, with the chat kept here. */
  forget: (server: ServerChatSummary) => void;
  /** Opens its page in Servers (one you host). */
  openPage: (server: ServerChatSummary) => void;
  /** Joins it, when that's possible right now (a friend's, up). */
  joinOf: (server: ServerChatSummary) => (() => void) | null;
}

export const FORGET_WORDS = "Its chat is deleted from this computer, and it goes off this list. It's back here once you join it again.";

interface ServerListProps {
  /** The servers to show, in order, out of how many. */
  servers: ServerChatSummary[];
  count: number;
  expanded: boolean;
  onExpand: (expanded: boolean) => void;
  selected: Selection;
  onSelect: (selection: Selection) => void;
  does: ServerDoes;
}

/** The servers you're in, each a chat. Nothing at all when there are none to show. */
export function ServerList({ servers, count, expanded, onExpand, selected, onSelect, does }: ServerListProps) {
  const [menu, setMenu] = useState<{ at: MenuAt; server: ServerChatSummary } | null>(null);
  const [removing, setRemoving] = useState<ServerChatSummary | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  const more = count - servers.length;

  const menuItems = (server: ServerChatSummary): MenuItem[] => {
    const join = does.joinOf(server);
    return [
      { label: "Open chat", icon: MessageCircle, onSelect: () => onSelect({ kind: "server", conversation: server.conversation }) },
      ...(join ? [{ label: `Join ${server.name}`, icon: LogIn, onSelect: join }] : []),
      ...(server.kind === "own" ? [{ label: "Open its page", icon: Settings2, onSelect: () => does.openPage(server) }] : []),
      { label: server.muted ? "Unmute alerts" : "Mute alerts", icon: server.muted ? Bell : BellOff, onSelect: () => does.setMuted(server, !server.muted) },
      ...(server.kind === "own" ? [] : ([{ kind: "separator" }, { label: "Remove from the list", icon: Trash2, danger: true, onSelect: () => setRemoving(server) }] satisfies MenuItem[])),
    ];
  };

  return (
    <>
      <ContextMenu at={menu?.at ?? null} items={menu ? menuItems(menu.server) : []} label={menu?.server.name ?? "Server"} onClose={closeMenu} />
      {/* The list moves as its tab changes, which would keep a dialog inside it: it goes on the page itself. */}
      {createPortal(
        <Dialog
          open={removing !== null}
          onClose={() => setRemoving(null)}
          title={removing ? `Remove ${removing.name}?` : ""}
          description={FORGET_WORDS}
          footer={
            <>
              <Button variant="secondary" onClick={() => setRemoving(null)}>
                Cancel
              </Button>
              <Button
                onClick={() => {
                  if (removing) does.forget(removing);
                  setRemoving(null);
                }}
              >
                Remove
              </Button>
            </>
          }
        >
          {null}
        </Dialog>,
        document.body,
      )}
      {servers.length > 0 && (
        <section aria-label="Servers" className="mt-2">
          <h3 className="px-3 pb-1 pt-2 text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">
            Servers <span className="tabular-nums">· {count}</span>
          </h3>
          <ul>
            {servers.map((server) => (
              <li key={server.conversation}>
                <ServerRow server={server} selected={sameSelection(selected, { kind: "server", conversation: server.conversation })} onClick={() => onSelect({ kind: "server", conversation: server.conversation })} onMenu={(at) => setMenu({ at, server })} />
              </li>
            ))}
          </ul>
          {(more > 0 || (expanded && firstServers(servers, null).length < servers.length)) && (
            <button type="button" onClick={() => onExpand(!expanded)} aria-expanded={expanded} className="flex h-8 w-full items-center gap-1.5 rounded-xl px-3 text-xs font-bold text-mute transition-colors hover:bg-cream/[0.05] hover:text-cream">
              <ChevronDown size={13} className={cn("transition-transform", expanded && "rotate-180")} aria-hidden="true" />
              {expanded ? "Show fewer" : `Show ${more} more`}
            </button>
          )}
        </section>
      )}
    </>
  );
}

function ServerRow({ server, selected, onClick, onMenu }: { server: ServerChatSummary; selected: boolean; onClick: () => void; onMenu: (at: MenuAt) => void }) {
  const up = isServerUp(server);
  return (
    <RailRow selected={selected} onClick={onClick} onMenu={onMenu} unread={server.unread}>
      <span className={cn("shrink-0", !up && "opacity-60")}>
        <ServerTile server={server} ring={selected ? "border-ink-750" : "border-ink-900"} />
      </span>
      <span className="min-w-0 flex-1">
        <span className={cn("flex items-center gap-1.5 text-sm font-bold", !up && "text-cream-400")}>
          <span className="truncate">{server.name}</span>
          {server.muted && <VolumeX size={11} className="shrink-0 text-mute" aria-label="Muted" />}
        </span>
        <span className={cn("block truncate text-xs", server.unread > 0 ? "text-cream-300" : server.playing ? "font-semibold text-moss-soft" : "text-mute")}>
          {serverRowLine(server)}
          {/* What the missing dot says to the eye. */}
          {!up && server.kind === "friend" && <span className="sr-only">, not running</span>}
        </span>
      </span>
    </RailRow>
  );
}

/**
 * The list while Friends is off: your servers' chat works all the same, and turning Friends on
 * stays one click away on top.
 */
export function ServersRail({ servers, selected, onSelect, does, line }: { servers: ServerChatSummary[]; selected: Selection; onSelect: (selection: Selection) => void; does: ServerDoes; /** Why there are no friends here. */ line: string }) {
  const [expanded, setExpanded] = useState(false);
  const open = openServer(selected);
  const every = listServers(servers, "all", "", open);
  const listed = expanded ? every : firstServers(every, open);
  const now = useLatest({ order: listed.map((server): Selection => ({ kind: "server", conversation: server.conversation })), selected, onSelect });
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (document.querySelector("[role=dialog], [role=menu]")) return;
      const { order, selected, onSelect } = now.current;
      if (event.altKey && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
        const next = stepThrough(order, selected, event.key === "ArrowDown" ? 1 : -1);
        if (!next) return;
        event.preventDefault();
        onSelect(next);
      } else if (event.key === "Escape" && !(event.target instanceof HTMLTextAreaElement) && selected.kind !== "home") {
        onSelect({ kind: "home" });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [now]);

  return (
    <aside aria-label="Friends" className="flex h-full min-h-0 w-[min(300px,32%)] min-w-[264px] shrink-0 flex-col overflow-y-auto border-r border-cream/[0.05] bg-ink-950/25 px-2 py-4">
      <RailRow selected={selected.kind === "home"} onClick={() => onSelect({ kind: "home" })}>
        <span className="grid size-10 shrink-0 place-items-center">
          <Ghost size={34} sleeping />
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-sm font-bold">Play with friends</span>
          <span className="block truncate text-xs text-mute">{line}</span>
        </span>
      </RailRow>
      <ServerList servers={listed} count={every.length} expanded={expanded} onExpand={setExpanded} selected={selected} onSelect={onSelect} does={does} />
    </aside>
  );
}

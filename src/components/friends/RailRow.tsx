import type { ReactNode } from "react";
import { cn } from "../../lib/cn";
import type { MenuAt } from "../ui/ContextMenu";

/** A row of the list on the left: a friend, the party, a server. Opens it on a click, its menu on a right-click. */
export function RailRow({ selected, onClick, onMenu, unread = 0, className, children }: { selected: boolean; onClick: () => void; onMenu?: (at: MenuAt) => void; unread?: number; className?: string; children: ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      onContextMenu={
        onMenu &&
        ((event) => {
          event.preventDefault();
          // From the keyboard (the menu key, Shift+F10) there's no pointer: open by the row.
          const box = event.currentTarget.getBoundingClientRect();
          onMenu(event.clientX || event.clientY ? { x: event.clientX, y: event.clientY } : { x: box.left + 40, y: box.bottom - 4 });
        })
      }
      aria-current={selected ? "true" : undefined}
      aria-haspopup={onMenu ? "menu" : undefined}
      className={cn("lit group relative flex w-full items-center gap-3 rounded-2xl px-2.5 py-2 text-left transition-colors", selected ? "bg-cream/10" : "hover:bg-cream/[0.05]", className)}
    >
      <span aria-hidden="true" className={cn("absolute left-0 top-1/2 w-1 -translate-y-1/2 rounded-full bg-cream transition-[height,opacity] duration-300", selected ? "h-6 opacity-100" : "h-2 opacity-0")} />
      {children}
      {unread > 0 && <span className="ui-count grid h-5 min-w-5 shrink-0 place-items-center rounded-full bg-ember px-1.5 text-[11px] font-bold text-ink-900">{unread > 99 ? "99+" : unread}</span>}
    </button>
  );
}

import { AnimatePresence, m } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { cn } from "../../lib/cn";
import { useLatest } from "../../lib/hooks";
import { Sparkle } from "../brand/Sparkle";

export type Placement = "top-start" | "bottom-start" | "bottom-end" | "right-end";

interface PopoverProps {
  open: boolean;
  /** The button that opens it; the popover is placed against it and focus returns to it. */
  anchorRef: RefObject<HTMLElement | null>;
  placement: Placement;
  onClose: () => void;
  label: string;
  children: ReactNode;
  className?: string;
}

/** Where it ends up: as asked, or turned over to the side with more room. */
type Side = Placement | "top-end";

type Position = { left?: number; right?: number; top?: number; bottom?: number };

const GAP = 8;
/** How far it keeps from the window's edge. */
const EDGE = 12;
/** With less room than this on the side asked for, it opens on the other side if that has more. */
const ROOMY = 220;

/** Where the panel goes, and how tall it may be before it scrolls inside itself. */
function place(rect: DOMRect, placement: Placement): { side: Side; position: Position; room: number } {
  const below = window.innerHeight - rect.bottom - GAP - EDGE;
  const above = rect.top - GAP - EDGE;
  let side: Side = placement;
  if (placement !== "right-end" && placement !== "top-start" && below < ROOMY && above > below) {
    side = placement === "bottom-start" ? "top-start" : "top-end";
  } else if (placement === "top-start" && above < ROOMY && below > above) {
    side = "bottom-start";
  }
  switch (side) {
    case "top-start":
      return { side, room: above, position: { left: rect.left, bottom: window.innerHeight - rect.top + GAP } };
    case "top-end":
      return { side, room: above, position: { right: window.innerWidth - rect.right, bottom: window.innerHeight - rect.top + GAP } };
    case "bottom-start":
      return { side, room: below, position: { left: rect.left, top: rect.bottom + GAP } };
    case "bottom-end":
      return { side, room: below, position: { right: window.innerWidth - rect.right, top: rect.bottom + GAP } };
    case "right-end":
      return { side, room: rect.bottom - EDGE, position: { left: rect.right + GAP + 4, bottom: window.innerHeight - rect.bottom } };
  }
}

const ORIGIN: Record<Side, string> = {
  "top-start": "bottom left",
  "top-end": "bottom right",
  "bottom-start": "top left",
  "bottom-end": "top right",
  "right-end": "bottom left",
};

const FOCUSABLE = "button:not(:disabled), [href], input:not(:disabled)";

/**
 * A floating panel (menus, pickers), with the ghost's tail at its corner. Rendered into <body> so
 * no scroll container clips it. It keeps inside the window, opening on the side with more room,
 * and a long one scrolls inside itself (never the page behind it).
 * Closes on Escape, an outside click or scrolling elsewhere; arrow keys move between its buttons.
 */
export function Popover({ open, anchorRef, placement, onClose, label, children, className }: PopoverProps) {
  const [placed, setPlaced] = useState<ReturnType<typeof place> | null>(null);
  const position = placed?.position;
  const panelRef = useRef<HTMLDivElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  const close = useLatest(onClose);

  useLayoutEffect(() => {
    const anchor = anchorRef.current;
    if (!open || !anchor) return;
    const update = () => setPlaced(place(anchor.getBoundingClientRect(), placement));
    update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, [open, anchorRef, placement]);

  useEffect(() => {
    if (!open) return;
    const panel = () => panelRef.current;
    const inside = (target: EventTarget | null) =>
      target instanceof Node && (panel()?.contains(target) || anchorRef.current?.contains(target));

    const onPointerDown = (event: PointerEvent) => {
      if (!inside(event.target)) close.current();
    };
    const onScroll = (event: Event) => {
      if (!inside(event.target)) close.current();
    };
    // Capture phase, so Escape closes only this popover and not a dialog underneath it.
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        close.current();
        anchorRef.current?.focus();
        return;
      }
      const current = panel();
      if (!current || (event.key !== "ArrowDown" && event.key !== "ArrowUp")) return;
      const items = [...current.querySelectorAll<HTMLElement>(FOCUSABLE)];
      if (items.length === 0) return;
      event.preventDefault();
      const index = items.indexOf(document.activeElement as HTMLElement);
      const step = event.key === "ArrowDown" ? 1 : -1;
      items[(index + step + items.length) % items.length].focus();
    };

    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("scroll", onScroll, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open, anchorRef, close]);

  // Move focus into the panel: a [data-autofocus] element (a filter box), else the checked option,
  // else the first button.
  useEffect(() => {
    if (!open || !position) return;
    const current = panelRef.current;
    const target =
      current?.querySelector<HTMLElement>("[data-autofocus]") ??
      current?.querySelector<HTMLElement>("[aria-checked='true']") ??
      current?.querySelector<HTMLElement>(FOCUSABLE);
    target?.focus({ preventScroll: true });
    // In a list taller than the panel, bring the chosen row into view (within the panel only).
    const body = bodyRef.current;
    if (target && body && body.scrollHeight > body.clientHeight) {
      const room = body.getBoundingClientRect();
      const row = target.getBoundingClientRect();
      if (row.bottom > room.bottom) body.scrollTop += row.bottom - room.bottom + 8;
    }
  }, [open, position]);

  const side = placed?.side ?? placement;
  const fromSide = side === "right-end";
  const fromAbove = side === "top-start" || side === "top-end";

  return createPortal(
    <AnimatePresence>
      {open && placed && (
        <m.div
          ref={panelRef}
          role="dialog"
          aria-label={label}
          style={{ position: "fixed", ...placed.position, maxHeight: Math.max(placed.room, 96), transformOrigin: ORIGIN[side] }}
          initial={{ opacity: 0, scale: 0.95, x: fromSide ? -6 : 0, y: fromSide ? 0 : fromAbove ? 6 : -6 }}
          animate={{ opacity: 1, scale: 1, x: 0, y: 0 }}
          exit={{ opacity: 0, scale: 0.96, x: fromSide ? -4 : 0, y: fromSide ? 0 : fromAbove ? 4 : -4, transition: { duration: 0.14, ease: [0.4, 0, 1, 1] } }}
          transition={{ type: "spring", stiffness: 560, damping: 36 }}
          className={cn(
            "ui-popover tail z-[70] flex flex-col rounded-[18px] bg-ink-700 p-1.5 shadow-[inset_0_1px_0_rgba(244,238,228,0.07)] [--tail:26px] [filter:drop-shadow(0_24px_40px_rgba(0,0,0,0.72))]",
            className,
          )}
        >
          {/* The panel itself keeps overflow visible, so its tail isn't cut off; this scrolls. Its
              4px of padding (taken back by the margin) leaves room for focus rings at the edge. */}
          <div ref={bodyRef} className="-m-1 min-h-0 overflow-y-auto overscroll-contain p-1">
            {children}
          </div>
        </m.div>
      )}
    </AnimatePresence>,
    document.body,
  );
}

/** A row inside a popover menu. In single-choice menus the spark marks the chosen row. */
export function MenuItem({
  icon,
  label,
  hint,
  shortcut,
  disabled,
  checked,
  onSelect,
}: {
  icon?: ReactNode;
  label: string;
  hint?: string;
  shortcut?: string;
  disabled?: boolean;
  /** Set for single-choice menus. */
  checked?: boolean;
  onSelect: () => void;
}) {
  return (
    <button
      type="button"
      role={checked === undefined ? "menuitem" : "menuitemradio"}
      aria-checked={checked}
      disabled={disabled}
      onClick={onSelect}
      className="ui-menu-item group flex w-full items-center gap-3 rounded-xl px-3 py-2 text-left outline-none transition-colors enabled:hover:bg-cream/8 enabled:focus-visible:bg-cream/8 disabled:cursor-not-allowed"
    >
      {icon && <span className={cn("grid size-5 shrink-0 place-items-center text-cream-400", disabled && "opacity-50")}>{icon}</span>}
      <span className="flex min-w-0 flex-1 flex-col">
        <span className={cn("text-sm font-semibold", disabled && "text-mute")}>{label}</span>
        {hint && <span className="ui-menu-hint text-xs leading-snug text-mute-2">{hint}</span>}
      </span>
      {shortcut && <kbd className="shrink-0 font-sans text-xs font-semibold text-mute-2">{shortcut}</kbd>}
      {checked && <Sparkle className="size-3.5 shrink-0 text-ember" />}
    </button>
  );
}

import type { LucideIcon } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { cn } from "../../lib/cn";
import { easeIn, easeOutExpo } from "../../lib/motion";

export type MenuItem =
  | { kind?: "item"; label: string; icon?: LucideIcon; onSelect: () => void; danger?: boolean; disabled?: boolean; hint?: string }
  | { kind: "separator" };

export interface MenuAt {
  x: number;
  y: number;
}

/**
 * A right-click menu, the way desktop apps have them: opens at the pointer (kept inside the
 * window), arrow keys and Enter work, Escape or a click elsewhere closes it, and focus goes back.
 */
export function ContextMenu({ at, items, label, onClose }: { at: MenuAt | null; items: MenuItem[]; label: string; onClose: () => void }) {
  const menu = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<MenuAt | null>(null);
  const returnTo = useRef<Element | null>(null);

  useLayoutEffect(() => {
    if (!at) {
      setPlace(null);
      return;
    }
    returnTo.current = document.activeElement;
    const box = menu.current?.getBoundingClientRect();
    const width = box?.width ?? 220;
    const height = box?.height ?? 240;
    setPlace({ x: Math.max(8, Math.min(at.x, window.innerWidth - width - 8)), y: Math.max(8, Math.min(at.y, window.innerHeight - height - 8)) });
  }, [at]);

  useEffect(() => {
    if (!at) return;
    menu.current?.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    const close = () => onClose();
    const onPointer = (event: PointerEvent) => {
      if (!menu.current?.contains(event.target as Node)) onClose();
    };
    window.addEventListener("pointerdown", onPointer, true);
    window.addEventListener("blur", close);
    window.addEventListener("resize", close);
    window.addEventListener("scroll", close, true);
    return () => {
      window.removeEventListener("pointerdown", onPointer, true);
      window.removeEventListener("blur", close);
      window.removeEventListener("resize", close);
      window.removeEventListener("scroll", close, true);
      if (returnTo.current instanceof HTMLElement) returnTo.current.focus();
    };
  }, [at, onClose]);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const buttons = [...(menu.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
    const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (event.key === "Escape") {
      event.preventDefault();
      onClose();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      buttons[(index + step + buttons.length) % buttons.length]?.focus();
    } else if (event.key === "Home" || event.key === "End") {
      event.preventDefault();
      (event.key === "Home" ? buttons[0] : buttons[buttons.length - 1])?.focus();
    } else if (event.key === "Tab") {
      event.preventDefault();
      onClose();
    }
  };

  return createPortal(
    <AnimatePresence>
      {at && (
    <m.div
      key="menu"
      ref={menu}
      role="menu"
      initial={{ opacity: 0, scale: 0.96, y: -4 }}
      animate={{ opacity: 1, scale: 1, y: 0, transition: { duration: 0.18, ease: easeOutExpo } }}
      exit={{ opacity: 0, scale: 0.97, y: -3, transition: { duration: 0.12, ease: easeIn } }}
      aria-label={label}
      onKeyDown={onKeyDown}
      onContextMenu={(event) => event.preventDefault()}
      style={{ left: place?.x ?? at.x, top: place?.y ?? at.y, visibility: place ? "visible" : "hidden", transformOrigin: "top left" }}
      className="ui-popover fixed z-[80] min-w-[210px] rounded-2xl border border-cream/10 bg-ink-750/95 p-1.5 shadow-[0_18px_50px_-12px_rgb(0_0_0/0.7)] backdrop-blur-md"
    >
      {items.map((item, index) =>
        item.kind === "separator" ? (
          <div key={`separator-${index}`} role="separator" className="mx-2 my-1 h-px bg-cream/8" />
        ) : (
          <button
            key={item.label}
            type="button"
            role="menuitem"
            disabled={item.disabled}
            onClick={() => {
              onClose();
              item.onSelect();
            }}
            className={cn(
              "ui-menu-item flex h-8 w-full items-center gap-2.5 rounded-[10px] px-2.5 text-left text-[13px] font-semibold outline-none transition-colors disabled:opacity-40",
              item.danger ? "text-coral hover:bg-coral/12 focus-visible:bg-coral/12" : "text-cream-200 hover:bg-cream/8 hover:text-cream focus-visible:bg-cream/8 focus-visible:text-cream",
            )}
          >
            {item.icon && <item.icon size={14} aria-hidden="true" className="shrink-0 opacity-80" />}
            <span className="flex-1 truncate">{item.label}</span>
            {item.hint && <kbd className="font-sans text-[11px] font-medium text-mute-2">{item.hint}</kbd>}
          </button>
        ),
      )}
    </m.div>
      )}
    </AnimatePresence>,
    document.body,
  );
}

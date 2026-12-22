import { X } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useEffect, useId, useRef, type ReactNode } from "react";
import { useModern } from "../../lib/look";

interface DialogProps {
  open: boolean;
  onClose: () => void;
  title: string;
  description?: string;
  children: ReactNode;
  footer?: ReactNode;
  /** Wider, for reading (a project's description). */
  wide?: boolean;
}

/** How a Modern dialog unrolls: the cloth's edge and the bottom rod move together. */
const UNROLL = { duration: 0.62, ease: [0.65, 0, 0.35, 1] } as const;
/** Closing rolls it back up the same way, a little quicker, then the rolled-up scroll fades. */
const ROLL_UP = { duration: 0.4, ease: [0.65, 0, 0.35, 1] } as const;
const ROLLED = ROLL_UP.duration - 0.06;

const FOCUSABLE = "button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), a[href], [tabindex]:not([tabindex='-1'])";

/** Tab goes round inside the dialog, never to the page behind it. Every control takes part, buttons
 * too, which macOS's web view skips by itself. A menu opened from the dialog keeps its own keys. */
function keepInside(event: KeyboardEvent, panel: HTMLElement | null) {
  const active = document.activeElement;
  if (!panel || (active && active !== document.body && !panel.contains(active) && active.closest("[role='menu'], [role='dialog']"))) return;
  const items = [...panel.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((item) => item.getClientRects().length > 0);
  if (items.length === 0) return;
  event.preventDefault();
  const index = active instanceof HTMLElement ? items.indexOf(active) : -1;
  const next = index < 0 ? (event.shiftKey ? items.length - 1 : 0) : (index + (event.shiftKey ? -1 : 1) + items.length) % items.length;
  items[next].focus();
}

export function Dialog({ open, onClose, title, description, children, footer, wide = false }: DialogProps) {
  const titleId = useId();
  const modern = useModern();
  const panel = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
      if (event.key === "Tab" && !event.defaultPrevented) keepInside(event, panel.current);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  // The keyboard goes with the dialog: in when it opens, and back to where it was when it closes.
  // A field that already took it (autoFocus) keeps it.
  useEffect(() => {
    if (!open) return;
    const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const inside = () => panel.current?.contains(document.activeElement) ?? false;
    const took = inside();
    if (!took) panel.current?.focus({ preventScroll: true });
    return () => {
      if (!took && before?.isConnected && (inside() || document.activeElement === document.body)) before.focus({ preventScroll: true });
    };
  }, [open]);

  const width = wide ? "max-w-[780px]" : "max-w-[580px]";
  const body = (
    <>
      <header className="flex items-start gap-4 px-6 pt-6">
        <div className="min-w-0 flex-1">
          <h2 id={titleId} className="ui-dialog-title font-display text-2xl font-bold tracking-[-0.01em]">
            {title}
          </h2>
          {description && <p className="mt-1 text-sm text-mute">{description}</p>}
        </div>
        <button
          type="button"
          aria-label="Close"
          onClick={onClose}
          className="grid size-9 place-items-center rounded-xl text-mute transition-colors hover:bg-cream/8 hover:text-cream"
        >
          <X size={18} aria-hidden="true" />
        </button>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">{children}</div>
      {footer && <footer className="flex items-center justify-end gap-2.5 border-t border-cream/8 px-6 py-4">{footer}</footer>}
    </>
  );

  return (
    <AnimatePresence>
      {open && (
        <m.div
          className="fixed inset-0 z-[60] grid place-items-center p-6"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0, transition: modern ? { delay: ROLLED, duration: 0.2 } : { duration: 0.2 } }}
        >
          <div aria-hidden="true" onClick={onClose} className="ui-dialog-backdrop absolute inset-0 bg-ink-950/75" />
          <m.div
            ref={panel}
            role="dialog"
            tabIndex={-1}
            aria-modal="true"
            aria-labelledby={titleId}
            initial={modern ? { opacity: 0, y: -8 } : { opacity: 0, y: 18, scale: 0.97 }}
            animate={modern ? { opacity: 1, y: 0 } : { opacity: 1, y: 0, scale: 1 }}
            exit={modern ? { opacity: 0, y: -6, transition: { delay: ROLLED, duration: 0.18 } } : { opacity: 0, y: 10, scale: 0.98 }}
            transition={modern ? { opacity: { duration: 0.2 }, y: { type: "spring", stiffness: 300, damping: 28 } } : { type: "spring", stiffness: 380, damping: 30 }}
            className={
              modern
                ? // The frame: rods and cloth together, its shadow following the cloth as it unrolls.
                  `relative mt-10 w-full outline-none ${width} [filter:drop-shadow(0_40px_60px_rgba(0,0,0,0.7))]`
                : `ui-dialog tail relative flex max-h-[calc(100dvh-3rem)] w-full ${width} flex-col rounded-[26px] outline-none bg-ink-800 shadow-[inset_0_1px_0_rgba(244,238,228,0.06)] [--tail:46px] [filter:drop-shadow(0_40px_70px_rgba(0,0,0,0.75))]`
            }
          >
            {modern ? (
              // Modern: a hanging scroll. The cloth unrolls from the top rod while the bottom rod rolls down with it.
              <>
                <span aria-hidden="true" className="ui-rod-top" />
                {/* The cord hangs from a brass pin at its peak. */}
                <span aria-hidden="true" className="ui-rod-pin" />
                <m.div
                  className="ui-dialog relative flex max-h-[calc(100dvh-8rem)] flex-col"
                  initial={{ clipPath: "inset(0% -3% 100% -3%)" }}
                  animate={{ clipPath: "inset(0% -3% 0% -3%)" }}
                  exit={{ clipPath: "inset(0% -3% 100% -3%)", transition: ROLL_UP }}
                  transition={UNROLL}
                >
                  {body}
                </m.div>
                <m.span aria-hidden="true" className="pointer-events-none absolute inset-0 z-[2]" initial={{ y: "-100%" }} animate={{ y: "0%" }} exit={{ y: "-100%", transition: ROLL_UP }} transition={UNROLL}>
                  <span className="ui-rod-bottom" />
                </m.span>
              </>
            ) : (
              body
            )}
          </m.div>
        </m.div>
      )}
    </AnimatePresence>
  );
}

import { useLayoutEffect, useRef } from "react";
import { cn } from "../../lib/cn";

export interface SegmentOption<T extends string> {
  value: T;
  label: string;
  disabled?: boolean;
  /** Shown as a tooltip, e.g. why an option is disabled. */
  hint?: string;
}

interface SegmentedProps<T extends string> {
  label: string;
  value: T;
  options: SegmentOption<T>[];
  onChange: (value: T) => void;
  className?: string;
}

/**
 * A row of mutually exclusive choices; the chosen one is a little cream ghost, tail and all, that
 * slides over to whichever you pick.
 */
export function Segmented<T extends string>({ label, value, options, onChange, className }: SegmentedProps<T>) {
  const group = useRef<HTMLDivElement>(null);
  const pill = useRef<HTMLSpanElement>(null);

  // The pill sits under the chosen option. It jumps there the first time and whenever the row
  // reflows, and slides there when the choice changes.
  const place = (slide: boolean) => {
    const active = group.current?.querySelector<HTMLElement>("[aria-checked=true]");
    const element = pill.current;
    if (!element) return;
    if (!active) {
      element.style.opacity = "0";
      return;
    }
    if (!slide) element.style.transition = "none";
    element.style.opacity = "1";
    element.style.width = `${active.offsetWidth}px`;
    element.style.height = `${active.offsetHeight}px`;
    element.style.transform = `translate(${active.offsetLeft}px, ${active.offsetTop}px)`;
    if (!slide) {
      element.getBoundingClientRect();
      element.style.transition = "";
    }
  };
  const placed = useRef(false);
  useLayoutEffect(() => {
    place(placed.current);
    placed.current = true;
  }, [value, options.length]);
  useLayoutEffect(() => {
    const element = group.current;
    if (!element) return;
    const observer = new ResizeObserver(() => place(false));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  return (
    <div ref={group} role="radiogroup" aria-label={label} className={cn("ui-seg relative inline-flex flex-wrap gap-1 rounded-full border border-cream/10 bg-ink-900/60 p-1", className)}>
      <span
        ref={pill}
        aria-hidden="true"
        className="ui-seg-on tail pointer-events-none absolute left-0 top-0 rounded-full bg-cream opacity-0 shadow-[0_6px_18px_-8px_rgba(244,238,228,0.6)] transition-[transform,width,height] duration-[380ms] ease-out-expo [--tail:16px]"
      />
      {options.map((option) => {
        const active = option.value === value;
        return (
          <button
            key={option.value}
            type="button"
            role="radio"
            aria-checked={active}
            disabled={option.disabled}
            title={option.hint}
            onClick={() => onChange(option.value)}
            className={cn(
              "relative rounded-full px-3.5 py-1.5 text-[13px] font-bold transition-[color,background-color] duration-300 disabled:cursor-not-allowed disabled:opacity-40",
              active ? "text-ink-900" : "text-cream-300 enabled:hover:bg-cream/8 enabled:hover:text-cream",
            )}
          >
            {option.label}
          </button>
        );
      })}
    </div>
  );
}

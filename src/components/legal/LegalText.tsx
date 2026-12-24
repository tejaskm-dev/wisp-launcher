import { Fragment } from "react";
import { openExternal } from "../../data/api";
import { LEGAL, type Contacted } from "../../data/legal";
import { readLegal } from "../../state/legal";
import { cn } from "../../lib/cn";

const LINK = "font-semibold text-cream underline decoration-cream/30 underline-offset-[3px] transition-colors hover:decoration-cream";
/** What turns into a link inside a line of the policy, the terms or an agreement. */
const LINKED = new RegExp(`(${LEGAL.contact.replaceAll(".", "\\.")}|terms of service|privacy policy)`);

/** A line of text where Wisp's address opens an email, and the two documents open when they're named. */
export function LinkedText({ children, documents = false }: { children: string; documents?: boolean }) {
  return children.split(LINKED).map((part, index) => {
    const opens = part === LEGAL.contact ? () => void openExternal(`mailto:${LEGAL.contact}`) : documents && part === "terms of service" ? () => readLegal("terms") : documents && part === "privacy policy" ? () => readLegal("privacy") : null;
    return opens ? (
      <button key={index} type="button" onClick={opens} className={LINK}>
        {part}
      </button>
    ) : (
      <Fragment key={index}>{part}</Fragment>
    );
  });
}

/** What you agree to, said right where you do it. */
export function AgreeLine({ to, className }: { to: keyof typeof LEGAL.agree; className?: string }) {
  return (
    <p className={cn("text-xs leading-relaxed text-mute", className)}>
      <LinkedText documents>{LEGAL.agree[to]}</LinkedText>
    </p>
  );
}

/** Everyone Wisp talks to: who, what for, and when. */
export function ContactedList({ who }: { who: Contacted[] }) {
  return (
    <ul className="legal-who ui-well overflow-hidden rounded-2xl bg-ink-900/50">
      {who.map((one) => (
        <li key={one.name} className="grid gap-x-5 gap-y-0.5 border-cream/7 px-4 py-3 text-[13px] leading-relaxed not-first:border-t sm:grid-cols-[minmax(0,1fr)_132px]">
          <span className="min-w-0">
            <span className="block text-[14px] font-bold text-cream">{one.name}</span>
            <span className="text-mute">{one.why}</span>
          </span>
          <span className="text-cream-300 sm:pt-0.5 sm:text-right">{one.when}</span>
        </li>
      ))}
    </ul>
  );
}

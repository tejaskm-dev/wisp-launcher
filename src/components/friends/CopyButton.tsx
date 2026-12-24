import { Check, type LucideIcon } from "lucide-react";
import { useState } from "react";
import { cn } from "../../lib/cn";

/** Copies something, and says so. */
export function CopyButton({ value, label, icon: Icon, className }: { value: string; label: string; icon: LucideIcon; className?: string }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    await navigator.clipboard?.writeText(value);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1600);
  };
  return (
    <button
      type="button"
      onClick={() => void copy()}
      className={cn("ui-btn-secondary flex h-9 shrink-0 items-center justify-center gap-1.5 rounded-full bg-cream/10 px-3.5 text-xs font-bold transition-colors hover:bg-cream hover:text-ink-900", className)}
    >
      {copied ? <Check size={13} aria-hidden="true" /> : <Icon size={13} aria-hidden="true" />}
      <span aria-live="polite">{copied ? "Copied" : label}</span>
    </button>
  );
}

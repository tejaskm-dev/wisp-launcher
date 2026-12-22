import { ArrowUpCircle, Cloud, FolderOpen, FolderSync, HardDrive, LoaderCircle, RefreshCw, type LucideIcon } from "lucide-react";
import { useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import { versionLabel } from "../../data/api";
import type { FolderKind } from "../../data/types";
import { cn } from "../../lib/cn";
import { checkForUpdate, installUpdate, useUpdate } from "../../state/updates";
import { Button } from "../ui/Button";

export const KIND_ICON: Record<FolderKind, LucideIcon> = {
  icloud: Cloud,
  onedrive: Cloud,
  "google-drive": HardDrive,
  dropbox: FolderSync,
  box: FolderSync,
  nextcloud: Cloud,
  syncthing: RefreshCw,
  pcloud: Cloud,
  folder: FolderOpen,
};

/** A panel on the sync page (Native's block frame is thick, so it gets more room there). */
export const SURFACE = "wisp-surface sync-surface rounded-[24px] p-6";

/** A small, quiet button for rows and second choices. Always there, never only on hover. */
export function QuietButton({ icon: Icon, className, children, ...props }: ButtonHTMLAttributes<HTMLButtonElement> & { icon?: LucideIcon }) {
  return (
    <button
      type="button"
      {...props}
      className={cn(
        "ui-chip inline-flex h-8 shrink-0 items-center justify-center gap-1.5 whitespace-nowrap rounded-full border border-cream/10 px-3 text-xs font-bold text-cream-300 transition-colors enabled:hover:border-cream/25 enabled:hover:text-cream disabled:opacity-45",
        className,
      )}
    >
      {Icon && <Icon size={13} strokeWidth={2.2} className="shrink-0" aria-hidden="true" />}
      {children}
    </button>
  );
}

/** Something that needs saying where it happened, in coral when it's wrong. */
export function Notice({ tone = "trouble", children, role }: { tone?: "trouble" | "wait"; children: ReactNode; role?: "alert" | "status" }) {
  return (
    <div role={role} className={cn("ui-note rounded-[14px] border p-3.5 text-[13px] leading-relaxed text-cream-200", tone === "trouble" ? "border-coral/30 bg-coral/[0.07]" : "border-amber/25 bg-amber/[0.06]")}>
      {children}
    </div>
  );
}

/** Looks for a newer Wisp and, once there is one, installs it. The answer shows beside it. */
export function UpdateWisp({ primary = false }: { primary?: boolean }) {
  const update = useUpdate();
  const [asked, setAsked] = useState(false);
  const busy = update.phase === "checking" || update.phase === "downloading" || update.phase === "restarting";
  const answer =
    update.phase === "available"
      ? `Wisp ${versionLabel(update.version)} is ready.`
      : update.phase === "downloading"
        ? `Downloading Wisp ${versionLabel(update.version)}…`
        : update.phase === "restarting"
          ? "Restarting on the new version…"
          : !asked || update.phase === "checking"
            ? null
            : update.phase === "off"
              ? "This build doesn't update itself. Install the newest Wisp over it."
              : update.phase === "failed"
                ? `Couldn't check: ${update.message}`
                : "No newer Wisp yet for this computer. Wisp offers it as soon as there is one.";
  return (
    <span className="flex flex-wrap items-center gap-x-3 gap-y-2">
      {update.phase === "available" ? (
        <Button icon={ArrowUpCircle} onClick={() => void installUpdate()}>
          Update and restart
        </Button>
      ) : (
        <Button
          variant={primary ? "primary" : "secondary"}
          icon={busy ? LoaderCircle : ArrowUpCircle}
          className={cn(busy && "[&_svg]:animate-spin")}
          disabled={busy}
          onClick={() => {
            setAsked(true);
            void checkForUpdate();
          }}
        >
          {update.phase === "checking" ? "Looking…" : "Check for updates"}
        </Button>
      )}
      <span role="status" className="text-[13px] text-mute empty:hidden">
        {answer}
      </span>
    </span>
  );
}

import { Check, CloudAlert, CloudUpload, FolderOpen, Hourglass, LoaderCircle, RefreshCw, TriangleAlert, type LucideIcon } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import type { SyncActivity, SyncCheck, SyncOverview, SyncTrouble } from "../../data/types";
import { cn } from "../../lib/cn";
import { formatBytes, timeAgo } from "../../lib/format";
import { useSyncLive, type SyncTarget } from "../../state/sync";
import { Ghost } from "../brand/Ghost";
import { Button } from "../ui/Button";
import { ProgressBar } from "../ui/ProgressBar";
import { describeActivity, describeCheck, describePlan, describeSync, troubleOf, type StatusTone } from "./describe";
import { QuietButton, SURFACE, UpdateWisp } from "./parts";

export const TONE: Record<StatusTone, { icon: LucideIcon; tile: string }> = {
  good: { icon: Check, tile: "bg-moss/15 text-moss" },
  busy: { icon: CloudUpload, tile: "bg-cream/8 text-cream-300" },
  wait: { icon: Hourglass, tile: "bg-amber/15 text-amber" },
  choose: { icon: TriangleAlert, tile: "bg-coral/15 text-coral" },
  trouble: { icon: CloudAlert, tile: "bg-coral/15 text-coral" },
};

/** One fact about sync: where, when, or what's happening. */
function Fact({ label, children, note }: { label: string; children: ReactNode; note?: ReactNode }) {
  return (
    <div className="ui-well flex min-w-0 flex-col rounded-[14px] bg-cream/4 px-3.5 py-3">
      <dt className="text-xs text-mute">{label}</dt>
      <dd className="mt-0.5 flex min-w-0 flex-1 flex-col">
        <span className="truncate text-sm font-bold">{children}</span>
        {note && <span className="truncate text-xs tabular-nums text-cream-400">{note}</span>}
      </dd>
    </div>
  );
}

/** What's moving, with a bar in space it always keeps, so nothing jumps when it starts or stops. */
function RightNow({ activity, idle, note }: { activity: SyncActivity | null; idle: string; note: string }) {
  const view = activity && describeActivity(activity);
  return (
    <div className="ui-well flex min-w-0 flex-col rounded-[14px] bg-cream/4 px-3.5 py-3">
      <dt className="text-xs text-mute">Right now</dt>
      <dd className="mt-0.5 flex min-w-0 flex-1 flex-col">
        <span className="truncate text-sm font-bold" title={view?.title}>
          {view?.title ?? idle}
        </span>
        {view ? (
          <span className="flex items-center gap-2.5 text-xs tabular-nums text-cream-400">
            <ProgressBar className="min-w-10 flex-1" value={view.fraction} tone="cream" label={view.title} />
            <span className="shrink-0">{view.amount}</span>
          </span>
        ) : (
          <span className="truncate text-xs text-cream-400">{note}</span>
        )}
      </dd>
    </div>
  );
}

interface StatusCardProps {
  overview: SyncOverview;
  now: number;
  /** The action under way, if any: "sync", "check", an item's key... */
  working: string | null;
  checked: SyncCheck | null;
  onSyncNow: () => void;
  onOpenFolder: () => void;
  onPickFolder: () => void;
  onCheck: () => void;
}

/** Is everything safe, where is it, when was that, and what's happening: the page's first answer. */
export function StatusCard({ overview, now, working, checked, onSyncNow, onOpenFolder, onPickFolder, onCheck }: StatusCardProps) {
  const activity = useSyncLive((live) => live.activity);
  const folder = overview.folder!;
  const view = describeSync(overview, activity);
  const trouble = troubleOf(overview);
  const look = TONE[view.tone];
  const syncing = working === "sync";
  const result = checked && describeCheck(checked);
  return (
    <section aria-labelledby="sync-status" className={cn(SURFACE, "flex flex-col gap-5")}>
      <div className="flex items-start gap-4">
        <span className={cn("grid size-12 shrink-0 place-items-center rounded-[15px]", look.tile)}>
          <look.icon size={23} strokeWidth={2.2} aria-hidden="true" />
        </span>
        <div className="min-w-0 flex-1" role="status">
          <h2 id="sync-status" className="ui-panel-title font-display text-[24px] font-bold leading-tight tracking-[-0.01em]">
            {view.title}
          </h2>
          <p className="mt-1 max-w-[76ch] text-pretty text-sm leading-relaxed text-cream-400">{view.line}</p>
        </div>
        <Ghost size={52} floating className="hidden shrink-0 drop-shadow-[0_0_16px_rgba(244,238,228,0.25)] @xl:block" />
      </div>

      <dl className="grid gap-2.5 @lg:grid-cols-3">
        <Fact label="Where" note={overview.usage != null ? `${formatBytes(overview.usage)} used` : folder.path}>
          <span title={folder.path}>{folder.label}</span>
        </Fact>
        <Fact label="Last synced" note={overview.lastSynced ? new Date(overview.lastSynced).toLocaleString(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }) : undefined}>
          {overview.lastSynced ? timeAgo(overview.lastSynced, now) : "Not yet"}
        </Fact>
        <RightNow activity={activity} idle={syncing ? "Looking for changes…" : working === "check" ? "Reading every file…" : "Nothing moving"} note={trouble?.kind === "needs-update" ? "Carries on after the update" : trouble ? "Wisp tries again by itself" : "Wisp checks by itself"} />
      </dl>

      <div className="flex flex-wrap items-center gap-2.5">
        {trouble?.action && <TroubleAction trouble={trouble} busy={working !== null} syncing={syncing} onRetry={onSyncNow} onOpenFolder={onOpenFolder} onPickFolder={onPickFolder} />}
        {trouble?.action !== "retry" && trouble?.kind !== "needs-update" && (
          <Button variant="secondary" icon={RefreshCw} disabled={working !== null || activity !== null} className={cn(syncing && "[&_svg]:animate-spin")} onClick={onSyncNow}>
            Sync now
          </Button>
        )}
        {trouble?.action !== "open-folder" && trouble?.kind !== "unreachable" && (
          <Button variant="secondary" icon={FolderOpen} onClick={onOpenFolder}>
            Show folder
          </Button>
        )}
        {!trouble && (
          <QuietButton className="ml-auto" icon={working === "check" ? LoaderCircle : undefined} disabled={working !== null || activity !== null} onClick={onCheck} title="Reads every file in the sync folder and writes damaged ones again. Takes a while.">
            {working === "check" ? "Checking…" : "Check everything"}
          </QuietButton>
        )}
      </div>
      <p role="status" className={cn("-mt-1 text-[13px] leading-relaxed empty:hidden", result?.good ? "text-cream-300" : "text-coral")}>
        {result?.text}
      </p>
    </section>
  );
}

function TroubleAction({ trouble, busy, syncing, onRetry, onOpenFolder, onPickFolder }: { trouble: SyncTrouble; busy: boolean; syncing: boolean; onRetry: () => void; onOpenFolder: () => void; onPickFolder: () => void }) {
  switch (trouble.action) {
    case "retry":
      return (
        <span className="flex flex-wrap gap-2.5">
          <Button icon={syncing ? LoaderCircle : RefreshCw} disabled={busy} className={cn(syncing && "[&_svg]:animate-spin")} onClick={onRetry}>
            {syncing ? "Trying…" : "Try again"}
          </Button>
          {trouble.kind === "unreachable" && (
            <Button variant="secondary" icon={FolderOpen} disabled={busy} onClick={onPickFolder}>
              Pick the folder again
            </Button>
          )}
        </span>
      );
    case "open-folder":
      return (
        <Button icon={FolderOpen} onClick={onOpenFolder}>
          Show the folder
        </Button>
      );
    case "pick-folder":
      return (
        <Button icon={FolderOpen} disabled={busy} onClick={onPickFolder}>
          Pick the folder again
        </Button>
      );
    case "check-updates":
      return <UpdateWisp primary />;
    default:
      return null;
  }
}

/** The first sync, as it happens: what's moving, how far along, and what's been through. */
export function FirstSync({ label, plan, from = [] }: { label: string; plan: SyncTarget["plan"]; from?: string[] }) {
  const activity = useSyncLive((live) => live.activity);
  const view = activity && describeActivity(activity);
  const name = activity?.name ?? null;
  const [seen, setSeen] = useState<string[]>([]);
  useEffect(() => {
    if (name) setSeen((names) => (names.includes(name) ? names : [...names, name]));
  }, [name]);
  const before = seen.filter((other) => other !== name);
  return (
    <section aria-labelledby="sync-status" aria-busy="true" className={cn(SURFACE, "flex flex-col gap-5")}>
      <div className="flex items-start gap-4">
        <span className="grid size-12 shrink-0 place-items-center rounded-[15px] bg-cream/8 text-cream-300">
          <CloudUpload size={23} strokeWidth={2.2} aria-hidden="true" />
        </span>
        <div className="min-w-0 flex-1" role="status">
          <h2 id="sync-status" className="ui-panel-title font-display text-[24px] font-bold leading-tight tracking-[-0.01em]">
            Setting up with {label}
          </h2>
          <p className="mt-1 max-w-[76ch] text-pretty text-sm leading-relaxed text-cream-400">
            {plan ? `${describePlan(plan, from)} ` : ""}The first time takes the longest. You can leave this page; Wisp carries on.
          </p>
        </div>
        <Ghost size={52} floating className="hidden shrink-0 drop-shadow-[0_0_16px_rgba(244,238,228,0.25)] @xl:block" />
      </div>
      <div className="ui-well flex flex-col gap-2.5 rounded-[16px] bg-cream/4 p-4">
        <p className="flex items-baseline justify-between gap-4 text-sm">
          <span className="min-w-0 truncate font-bold">{view?.title ?? "Looking through your worlds and instances…"}</span>
          <span className="shrink-0 tabular-nums text-cream-400">{view?.amount}</span>
        </p>
        <ProgressBar value={view?.fraction ?? null} label={view?.title ?? "Looking through your worlds and instances"} />
        <p className="min-h-[18px] truncate text-xs text-mute">{before.length > 0 && `Before that: ${[...before].reverse().join(", ")}`}</p>
      </div>
    </section>
  );
}

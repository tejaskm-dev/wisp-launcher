import { ArrowRight, CloudUpload } from "lucide-react";
import { m } from "motion/react";
import type { HomeSnapshot, SyncOverview } from "../data/types";
import { cn } from "../lib/cn";
import { formatBytes, timeAgo } from "../lib/format";
import { rise } from "../lib/motion";
import { useSyncLive } from "../state/sync";
import { useApp } from "../state/AppContext";
import { describeActivity, describeSync, isFirstSync, placeOf } from "./sync/describe";
import { QuietButton } from "./sync/parts";
import { PlanLine, SignIns, TurnOn } from "./sync/Setup";
import { TONE } from "./sync/StatusCard";
import { useSyncSetup } from "./sync/useSyncSetup";
import { ProgressBar } from "./ui/ProgressBar";
import { Loading, Skeleton } from "./ui/Skeleton";

interface SyncPanelProps {
  /** Null while the library is loading. */
  home: HomeSnapshot | null;
  onOpen: () => void;
}

/** Cloud sync on Home: turning it on in one click, or whether everything's safe right now. */
export function SyncPanel({ home, onOpen }: SyncPanelProps) {
  const overview = useSyncLive((live) => live.overview);
  const starting = useSyncLive((live) => live.starting);
  const on = overview !== null && overview.folder !== null;
  // What Home's library says will do until the rest is read.
  const off = overview !== null ? !on : home?.sync.state === "off";
  const setup = useSyncSetup(off && starting === null);
  const setting = starting?.label ?? (on && isFirstSync(overview) ? placeOf(overview.folder) : null);

  return (
    <m.section variants={rise} aria-labelledby="sync-title" className="wisp-surface sync-surface @container flex flex-col gap-4 rounded-[26px] p-[22px]">
      {home === null || (overview === null && !off) ? (
        <>
          <h2 id="sync-title" className="ui-panel-title font-display text-[19px] font-bold">
            Cloud sync
          </h2>
          <Loading label="Loading sync" className="flex flex-col gap-2.5">
            <Skeleton className="h-3.5 w-full rounded-full" />
            <Skeleton className="h-3.5 w-3/4 rounded-full" />
            <Skeleton className="mt-2 h-14 w-full rounded-[14px]" />
          </Loading>
        </>
      ) : setting ? (
        <Starting label={setting} />
      ) : on ? (
        <Running overview={overview} onOpen={onOpen} />
      ) : (
        <Invite setup={setup} onOpen={onOpen} />
      )}
    </m.section>
  );
}

function Title({ children, note }: { children: string; note: string }) {
  return (
    <div>
      <h2 id="sync-title" className="ui-panel-title font-display text-[19px] font-bold leading-tight">
        {children}
      </h2>
      <p className="mt-1.5 text-[13px] leading-relaxed text-cream-400">{note}</p>
    </div>
  );
}

function Invite({ setup, onOpen }: { setup: ReturnType<typeof useSyncSetup>; onOpen: () => void }) {
  const { folders, folder } = setup;
  const other = folder?.existing?.devices[0];
  if (folders?.length === 0) {
    return (
      <>
        <Title note="Wisp can keep your worlds and instances on every computer you play on, in cloud storage you already have. It needs iCloud Drive, OneDrive, Google Drive or Dropbox on this computer first.">Take your worlds with you</Title>
        <div className="flex flex-wrap items-center gap-2.5">
          <QuietButton className="h-9 px-4 text-[13px]" onClick={onOpen}>
            Show me how
          </QuietButton>
          <SignIns setup={setup} />
        </div>
      </>
    );
  }
  return (
    <>
      <Title note={other ? "Turn it on here too, and both computers stay in step." : "Stop playing here, carry on at another computer. Everything stays in your own cloud storage."}>
        {other ? `${other} already syncs` : "Take your worlds with you"}
      </Title>
      {folders === null ? (
        <Loading label="Looking for cloud folders" className="flex flex-col gap-3">
          <Skeleton className="h-[62px] w-full rounded-[14px]" />
          <Skeleton className="h-11 w-52 rounded-full" />
        </Loading>
      ) : (
        <>
          <PlanLine setup={setup} bare />
          <div className="flex flex-wrap items-center gap-x-3 gap-y-2.5">
            <TurnOn setup={setup} />
            <QuietButton onClick={onOpen}>Other folders</QuietButton>
          </div>
        </>
      )}
    </>
  );
}

/** Being turned on: what's moving, as it moves. */
function Starting({ label }: { label: string }) {
  return (
    <>
      <Title note="The first time takes the longest. You can carry on with something else.">{`Setting up with ${label}`}</Title>
      <Moving idle="Looking through your worlds…" />
    </>
  );
}

function Moving({ idle }: { idle: string }) {
  const activity = useSyncLive((live) => live.activity);
  const view = activity && describeActivity(activity);
  return (
    <div className="ui-well flex flex-col gap-2 rounded-[14px] bg-cream/4 px-3.5 py-3">
      <p className="flex items-center gap-2 text-[13px] font-bold">
        <CloudUpload size={15} className="shrink-0 text-cream-400" aria-hidden="true" />
        <span className="min-w-0 truncate">{view?.title ?? idle}</span>
      </p>
      <ProgressBar value={view?.fraction ?? null} label={view?.title ?? idle} />
      <p className="min-h-4 text-xs tabular-nums text-cream-400">{view?.amount}</p>
    </div>
  );
}

function Running({ overview, onOpen }: { overview: SyncOverview; onOpen: () => void }) {
  const { now } = useApp();
  const activity = useSyncLive((live) => live.activity);
  const view = describeSync(overview, activity);
  const look = TONE[view.tone];
  const urgent = view.tone === "choose" || view.tone === "trouble";
  const facts = [overview.lastSynced && `Synced ${timeAgo(overview.lastSynced, now)}`, overview.usage != null && `${formatBytes(overview.usage)} used`].filter(Boolean).join(" · ");
  return (
    <>
      <div className="flex items-start gap-3.5">
        <span className={cn("grid size-10 shrink-0 place-items-center rounded-[13px]", look.tile)}>
          <look.icon size={19} strokeWidth={2.3} aria-hidden="true" />
        </span>
        <div className="min-w-0 flex-1" role="status">
          <h2 id="sync-title" className="ui-panel-title font-display text-[19px] font-bold leading-tight">
            {view.title}
          </h2>
          <p className="mt-1 text-[13px] leading-relaxed text-cream-400">{view.line}</p>
        </div>
      </div>
      {activity && <Moving idle="" />}
      <button
        type="button"
        onClick={onOpen}
        className={cn(
          "ui-row group flex w-full items-center gap-3 rounded-[14px] border px-3.5 py-2.5 text-left transition-colors duration-200 hover:border-cream/18 hover:bg-cream/4",
          urgent ? "border-coral/35" : "border-cream/7",
        )}
      >
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="text-sm font-bold">{view.tone === "choose" ? "Choose which to keep" : view.tone === "trouble" ? "See what to do" : "See what's synced"}</span>
          <span className="truncate text-xs text-cream-400">{facts || `With ${placeOf(overview.folder)}`}</span>
        </span>
        <ArrowRight size={16} className="text-cream-400 transition-transform group-hover:translate-x-0.5 group-hover:text-cream" aria-hidden="true" />
      </button>
    </>
  );
}

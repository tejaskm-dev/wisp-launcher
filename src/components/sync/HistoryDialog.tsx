import { CopyPlus, History, LoaderCircle } from "lucide-react";
import { useEffect, useState } from "react";
import { getSyncHistory, restoreSyncVersion } from "../../data/api";
import type { SyncItem, SyncOverview, SyncVersion } from "../../data/types";
import { cn } from "../../lib/cn";
import { formatBytes, timeAgo } from "../../lib/format";
import { useSyncLive } from "../../state/sync";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { ProgressBar } from "../ui/ProgressBar";
import { Loading, Skeleton } from "../ui/Skeleton";
import { describeActivity } from "./describe";
import { Notice } from "./parts";

interface HistoryDialogProps {
  /** Null while closed. */
  item: SyncItem | null;
  /** The sync folder's name ("iCloud Drive"). */
  place: string;
  now: number;
  onClose: () => void;
  /** It came back: where everything stands now, and what to say about it. */
  onRestored: (overview: SyncOverview, title: string, body: string) => void;
}

/** "Sun, Dec 20, 8:14 PM". */
const moment = (at: number) => new Date(at).toLocaleString(undefined, { weekday: "short", month: "short", day: "numeric", hour: "numeric", minute: "2-digit" });

/** The versions the cloud holds of one world or instance, and bringing one back. */
export function HistoryDialog({ item, ...rest }: HistoryDialogProps) {
  // The last one stays drawn while the dialog closes.
  const [shown, setShown] = useState(item);
  if (item && item !== shown) setShown(item);
  if (!shown) return null;
  return <Versions key={shown.key} open={item !== null} item={shown} {...rest} />;
}

function Versions({ open, item, place, now, onClose, onRestored }: Omit<HistoryDialogProps, "item"> & { open: boolean; item: SyncItem }) {
  const [versions, setVersions] = useState<SyncVersion[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [look, setLook] = useState(0);
  const [chosen, setChosen] = useState<string | null>(null);
  /** The question before something here is replaced. */
  const [asking, setAsking] = useState(false);
  const [working, setWorking] = useState<"copy" | "replace" | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const activity = useSyncLive((live) => live.activity);
  const world = item.kind === "world";

  useEffect(() => {
    if (!open) return;
    let active = true;
    setProblem(null);
    setAsking(false);
    setFailure(null);
    getSyncHistory(item.key).then(
      (list) => {
        if (!active) return;
        setVersions(list);
        setChosen((current) => current ?? list.find((version) => !version.current && version.missing === 0)?.commit ?? null);
      },
      (reason: unknown) => active && setProblem(reason instanceof Error ? reason.message : String(reason)),
    );
    return () => {
      active = false;
    };
  }, [open, item.key, look]);

  const version = versions?.find((candidate) => candidate.commit === chosen && !candidate.current && candidate.missing === 0) ?? null;

  const restore = async (asCopy: boolean) => {
    if (!version) return;
    setWorking(asCopy ? "copy" : "replace");
    setFailure(null);
    try {
      const overview = await restoreSyncVersion(item.key, version.commit, asCopy);
      onRestored(
        overview,
        asCopy ? `An older ${item.name} is back as a copy` : `${item.name} is back to ${moment(version.at)}`,
        asCopy ? "It's a world of its own beside the current one, which hasn't changed." : world ? "How it was before is in its restore points." : "The files it replaced are kept in the instance's \"replaced\" folder for 30 days.",
      );
      onClose();
    } catch (reason) {
      setFailure(reason instanceof Error ? reason.message : String(reason));
      setAsking(false);
    } finally {
      setWorking(null);
    }
  };

  const view = working && activity ? describeActivity(activity) : null;
  const footer = asking ? (
    <>
      <Button autoFocus variant="secondary" disabled={working !== null} onClick={() => setAsking(false)}>
        Keep it as it is
      </Button>
      <Button icon={working ? LoaderCircle : undefined} className={cn(working && "[&_svg]:animate-spin")} disabled={working !== null} onClick={() => void restore(false)}>
        {working ? "Going back…" : world ? "Replace it" : "Go back everywhere"}
      </Button>
    </>
  ) : version ? (
    world ? (
      <>
        <Button variant="secondary" disabled={working !== null} onClick={() => setAsking(true)}>
          Replace with this one
        </Button>
        <Button icon={working === "copy" ? LoaderCircle : CopyPlus} className={cn(working === "copy" && "[&_svg]:animate-spin")} disabled={working !== null} onClick={() => void restore(true)}>
          {working === "copy" ? "Bringing it back…" : "Bring back as a copy"}
        </Button>
      </>
    ) : (
      <Button icon={History} disabled={working !== null} onClick={() => setAsking(true)}>
        Go back to this
      </Button>
    )
  ) : undefined;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={asking && version ? (world ? `Replace ${item.name}?` : `Take ${item.name} back?`) : `Older versions of ${item.name}`}
      description={
        asking && version
          ? `With the version from ${moment(version.at)}, ${version.thisDevice ? "made on this computer" : `from ${version.device}`}.`
          : world
            ? "How the world was each time it synced. Bringing one back as a copy changes nothing else."
            : "Its mods, settings, options and servers, each time they synced. Worlds aren't part of this."
      }
      footer={footer}
    >
      {asking && version ? (
        <ul className="flex flex-col gap-2 text-sm leading-relaxed text-cream-300">
          {world ? (
            <>
              <li>The world as it is now becomes a restore point first, so you can always go back to it.</li>
              <li>This version then becomes the newest on every computer that syncs it.</li>
            </>
          ) : (
            <>
              <li>Mods, settings, options and servers go back to this version on every computer that syncs {item.name}, not only this one.</li>
              <li>Its worlds stay as they are. Files it replaces are kept in the instance's "replaced" folder for 30 days.</li>
            </>
          )}
        </ul>
      ) : problem ? (
        <div className="flex flex-col items-start gap-3">
          <Notice role="alert">
            <span className="font-bold text-cream">Couldn't read its versions.</span> {problem}
          </Notice>
          <Button variant="secondary" onClick={() => setLook((count) => count + 1)}>
            Try again
          </Button>
        </div>
      ) : versions === null ? (
        <Loading label="Reading older versions" className="flex flex-col gap-2.5">
          {[0, 1, 2].map((index) => (
            <Skeleton key={index} className="h-[62px] rounded-[14px]" />
          ))}
        </Loading>
      ) : versions.length === 0 ? (
        <p className="text-sm leading-relaxed text-cream-300">
          No versions yet. Each time {item.name} syncs, how it was stays in {place} for a while and shows up here.
        </p>
      ) : (
        <>
          <ul aria-label={`Versions of ${item.name}`} className="flex flex-col gap-2">
            {versions.map((candidate) => (
              <li key={candidate.commit}>
                <VersionRow version={candidate} place={place} now={now} chosen={candidate.commit === version?.commit} disabled={working !== null} onChoose={() => setChosen(candidate.commit)} />
              </li>
            ))}
          </ul>
          {versions.length === 1 && versions[0].current && <p className="mt-3 text-[13px] leading-relaxed text-mute">That's the only one so far. The next time {item.name} changes, this one stays here to go back to.</p>}
        </>
      )}
      {failure && (
        <div className="mt-4">
          <Notice role="alert">
            <span className="font-bold text-cream">That didn't work.</span> {failure}
          </Notice>
        </div>
      )}
      {working && (
        <div role="status" className="mt-4 flex flex-col gap-2">
          <p className="flex justify-between gap-4 text-[13px] text-cream-300">
            <span className="truncate">{view?.title ?? "Getting it ready…"}</span>
            <span className="shrink-0 tabular-nums text-mute">{view?.amount}</span>
          </p>
          <ProgressBar value={view?.fraction ?? null} label={view?.title ?? "Getting it ready"} />
        </div>
      )}
    </Dialog>
  );
}

function VersionRow({ version, place, now, chosen, disabled, onChoose }: { version: SyncVersion; place: string; now: number; chosen: boolean; disabled: boolean; onChoose: () => void }) {
  const usable = !version.current && version.missing === 0;
  const body = (
    <>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <span className="text-sm font-bold">{moment(version.at)}</span>
          {version.current && <Tag tone="moss">On this computer now</Tag>}
          {version.newest && <Tag tone="cream">Newest</Tag>}
        </span>
        <span className="text-xs leading-relaxed text-cream-400">
          {timeAgo(version.at, now)} {version.thisDevice ? "on this computer" : `on ${version.device}`}
        </span>
        {version.missing > 0 && (
          <span className="text-xs leading-relaxed text-cream-200">
            {version.missing === 1 ? "One of its files isn't" : `${version.missing} of its files aren't`} in {place} yet, so it can't come back right now.
          </span>
        )}
      </span>
      <span className="shrink-0 text-[13px] tabular-nums text-cream-400">{formatBytes(version.bytes)}</span>
    </>
  );
  const shape = "flex w-full items-center gap-3 rounded-[14px] px-4 py-3 text-left";
  if (!usable) return <div className={cn("ui-well border border-transparent bg-cream/3", shape)}>{body}</div>;
  return (
    <button
      type="button"
      aria-pressed={chosen}
      disabled={disabled}
      onClick={onChoose}
      className={cn("ui-card sync-version border transition-colors", shape, chosen ? "border-cream/50 bg-cream/8" : "border-cream/10 bg-cream/3 enabled:hover:border-cream/25")}
    >
      <span aria-hidden="true" className={cn("grid size-4 shrink-0 place-items-center rounded-full border-2", chosen ? "border-cream" : "border-cream/30")}>
        {chosen && <span className="size-1.5 rounded-full bg-cream" />}
      </span>
      {body}
    </button>
  );
}

function Tag({ tone, children }: { tone: "moss" | "cream"; children: string }) {
  return <span className={cn("rounded-full px-2 py-0.5 text-[11px] font-bold", tone === "moss" ? "bg-moss/15 text-moss-soft" : "bg-cream/10 text-cream-200")}>{children}</span>;
}

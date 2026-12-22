import { CloudDownload, CopyPlus, Laptop, LoaderCircle } from "lucide-react";
import { useState } from "react";
import type { LaunchCheck, SyncItem, SyncResolution } from "../../data/types";
import { cn } from "../../lib/cn";
import { timeAgo } from "../../lib/format";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";

export interface Gate {
  instanceId: string;
  instanceName: string;
  world: string | null;
  server: string | null;
  /** Where sync keeps things ("iCloud Drive"). */
  folder: string;
  check: LaunchCheck;
}

interface SyncGateProps {
  gate: Gate | null;
  now: number;
  onResolve: (item: SyncItem, resolution: SyncResolution) => Promise<void>;
  /** Starts the game without waiting on sync. */
  onPlay: () => void;
  /** Checks again (once a cloud app has had a moment). */
  onRetry: () => void;
  onCancel: () => void;
  /** Whether two copies of a world are settled without asking (a switch on the sync page). */
  settles?: boolean;
}

function possessive(name: string): string {
  return name.endsWith("s") ? `${name}'` : `${name}'s`;
}

/** "Cherry Hills", "Cherry Hills and Frostpeak", "3 things". */
function naming(items: SyncItem[]): string {
  return items.length > 2 ? `${items.length} things` : items.map((item) => item.name).join(" and ");
}

/** What went wrong with one, and what to do about it. */
function why(item: SyncItem): string {
  return item.state.kind === "failed" ? [item.state.message, item.state.advice].filter(Boolean).join(" ") : "";
}

/**
 * What stands between Play and the game when sync has something to say: an update that was cut off
 * and isn't finished, worlds that changed on two computers, a newest copy that couldn't be brought
 * here, the instance being open on another computer, or the newest copy still arriving.
 */
export function SyncGate({ gate, now, onResolve, onPlay, onRetry, onCancel, settles = true }: SyncGateProps) {
  const [working, setWorking] = useState<string | null>(null);
  const check = gate?.check;
  // Half an update isn't a world to play, so this comes before anything else.
  const unfinished = check?.unfinished ?? [];
  const conflicts = unfinished.length > 0 ? [] : (check?.conflicts ?? []);
  const failed = unfinished.length > 0 ? [] : (check?.failed ?? []);
  const older = "Playing now carries on from this computer's older copy. If the two end up different, Wisp keeps both.";

  let title = "";
  let description = "";
  if (unfinished.length > 0) {
    const it = unfinished.length === 1 ? "it" : "them";
    title = `Finishing ${naming(unfinished)}`;
    description = `The last update to ${it} was cut off partway, and Wisp is putting ${it} right before you play.`;
  } else if (conflicts.length > 0) {
    title = conflicts.length === 1 ? `Choose which ${conflicts[0].name} to play` : "Choose which copies to play";
    description = `${conflicts.length === 1 ? "It" : "These worlds"} changed here and on another computer since ${conflicts.length === 1 ? "it" : "they"} last synced. Wisp never mixes two copies of a world.`;
  } else if (failed.length > 0) {
    title = `Couldn't bring the newest ${failed.length > 2 ? "copies" : naming(failed)}`;
    description = failed.length === 1 ? why(failed[0]) : "Something stood in the way of each.";
  } else if (check?.inUse) {
    title = `${gate?.instanceName} is open on ${check.inUse}`;
    description = `${check.inUse} is playing it right now. If you both play the same world, you'll have two versions of it.`;
  } else if (check && check.waiting > 0) {
    title = "The newest copy is still arriving";
    description = `Wisp has been waiting, and ${gate?.folder} still has ${check.waiting === 1 ? "a file" : `${check.waiting} files`} to bring from your other computer.`;
  }

  const resolve = async (item: SyncItem, resolution: SyncResolution) => {
    setWorking(item.key);
    try {
      await onResolve(item, resolution);
    } finally {
      setWorking(null);
    }
  };

  return (
    <Dialog
      open={gate !== null}
      onClose={onCancel}
      title={title}
      description={description}
      footer={
        unfinished.length > 0 ? (
          <>
            <Button variant="secondary" onClick={onCancel}>
              Not now
            </Button>
            <Button onClick={onRetry}>Try again</Button>
          </>
        ) : conflicts.length > 0 ? (
          <Button variant="secondary" disabled={working !== null} onClick={onPlay}>
            Play without choosing
          </Button>
        ) : failed.length > 0 ? (
          <>
            <Button variant="secondary" onClick={onPlay}>
              Play anyway
            </Button>
            <Button onClick={onRetry}>Try again</Button>
          </>
        ) : check?.inUse ? (
          <>
            <Button variant="secondary" onClick={onCancel}>
              Not now
            </Button>
            <Button onClick={onPlay}>Play anyway</Button>
          </>
        ) : (
          <>
            <Button variant="secondary" onClick={onPlay}>
              Play the older copy
            </Button>
            <Button onClick={onRetry}>Keep waiting</Button>
          </>
        )
      }
    >
      {conflicts.length === 0 && failed.length > 1 && (
        <ul className="mb-4 flex flex-col gap-2.5">
          {failed.map((item) => (
            <li key={item.key} className="ui-note rounded-[18px] border border-cream/8 bg-cream/4 p-4">
              <p className="text-[15px] font-bold">{item.name}</p>
              <p className="mt-0.5 text-[13px] leading-relaxed text-cream-300">{why(item)}</p>
            </li>
          ))}
        </ul>
      )}
      {conflicts.length > 0 ? (
        <ul className="flex flex-col gap-2.5">
          {conflicts.map((item) => {
            if (item.state.kind !== "conflict") return null;
            const state = item.state;
            const busy = working === item.key;
            return (
              <li key={item.key} className="ui-note rounded-[18px] border border-cream/8 bg-cream/4 p-4">
                <p className="text-[15px] font-bold">{item.name}</p>
                <p className="mt-0.5 text-[13px] text-mute">
                  Played here{state.hereAt ? ` ${timeAgo(state.hereAt, now)}` : ""} and on {state.choices.map((choice) => `${choice.device} ${timeAgo(choice.at, now)}`).join(" and on ")}.
                </p>
                <div className="mt-3 flex flex-wrap gap-2">
                  <Button variant="secondary" icon={Laptop} disabled={working !== null} onClick={() => void resolve(item, { keep: "here" })}>
                    This computer's
                  </Button>
                  {state.choices.map((choice) => (
                    <Button key={choice.commit} variant="secondary" icon={CloudDownload} disabled={working !== null} onClick={() => void resolve(item, { keep: "cloud", commit: choice.commit })}>
                      {possessive(choice.device)}
                    </Button>
                  ))}
                  <Button
                    variant="secondary"
                    icon={busy ? LoaderCircle : CopyPlus}
                    className={cn(busy && "[&_svg]:animate-spin")}
                    disabled={working !== null}
                    onClick={() => void resolve(item, { keep: "both", commit: state.choices[0].commit })}
                  >
                    Keep both
                  </Button>
                </div>
              </li>
            );
          })}
        </ul>
      ) : (
        <p className="text-sm leading-relaxed text-cream-300">
          {unfinished.length > 0
            ? "Most likely a file it needs is in use by something else. Close anything that has this world or instance open, like a map viewer, an editor or a backup app, then try again. Nothing is lost: Wisp has everything it needs to finish."
            : failed.length > 0
              ? `${older}${check?.inUse ? ` ${check.inUse} is also playing ${gate?.instanceName} right now.` : ""}`
              : check?.inUse
                ? `${settles ? "If that happens, the copy played last becomes the newest everywhere, and the other stays as a restore point on the computer it was played on." : "If that happens, Wisp asks which copy to keep, or keeps both."} Worlds only one of you plays are fine.`
                : `Check that ${gate?.folder} is running and online on both computers. If you play the older copy now, there will be two copies of the worlds you change: ${settles ? "the one played last wins, and the other stays as a restore point." : "Wisp asks which to keep, or keeps both."}`}
        </p>
      )}
      {conflicts.length > 0 && failed.length > 0 && (
        <p className="mt-3 text-[13px] leading-relaxed text-cream-300">
          Wisp also couldn't bring the newest {naming(failed)}. {older}
        </p>
      )}
    </Dialog>
  );
}

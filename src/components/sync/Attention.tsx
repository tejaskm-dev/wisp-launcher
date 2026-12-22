import { CloudDownload, CopyPlus, Hourglass, Laptop, LoaderCircle, RefreshCw, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";
import type { SyncItem, SyncOverview, SyncResolution } from "../../data/types";
import { cn } from "../../lib/cn";
import { timeAgo } from "../../lib/format";
import { Button } from "../ui/Button";
import { Panel } from "../ui/Page";
import { listOf, othersOf, possessive, spanOf } from "./describe";
import { UpdateWisp } from "./parts";

interface AttentionProps {
  overview: SyncOverview;
  now: number;
  working: string | null;
  onResolve: (item: SyncItem, resolution: SyncResolution) => void;
  onRetry: () => void;
}

function Case({ title, where, children, actions, tone = "trouble" }: { title: string; where?: string | null; children: ReactNode; actions: ReactNode; tone?: "trouble" | "wait" }) {
  const Icon = tone === "wait" ? Hourglass : TriangleAlert;
  return (
    <li className={cn("ui-note rounded-[18px] border p-4", tone === "wait" ? "border-amber/25 bg-amber/[0.05]" : "border-coral/25 bg-coral/[0.06]")}>
      <p className="flex items-start gap-2.5 text-[15px] font-bold">
        <Icon size={16} strokeWidth={2.3} className={cn("mt-[3px] shrink-0", tone === "wait" ? "text-amber" : "text-coral")} aria-hidden="true" />
        <span className="min-w-0">
          {title}
          {where && <span className="font-normal text-mute"> in {where}</span>}
        </span>
      </p>
      <div className="mt-1 pl-[26px] text-[13px] leading-relaxed text-cream-300">{children}</div>
      {actions && <div className="mt-3 flex flex-wrap gap-2 pl-[26px]">{actions}</div>}
    </li>
  );
}

/** What only the player can put right, each with what to do. Nothing shows when there's nothing. */
export function Attention({ overview, now, working, onResolve, onRetry }: AttentionProps) {
  const conflicts = overview.items.filter((item) => item.state.kind === "conflict");
  const failed = overview.items.filter((item) => item.state.kind === "failed");
  const newer = overview.items.filter((item) => item.state.kind === "needs-update");
  const stuck = overview.items.filter((item) => item.state.kind === "waiting" && item.state.stuck);
  if (conflicts.length + failed.length + newer.length + stuck.length === 0) return null;
  const whereOf = (item: SyncItem) => (item.kind === "world" ? (item.instanceName ?? overview.items.find((other) => other.kind === "instance" && other.instanceId !== null && other.instanceId === item.instanceId)?.name) : null);
  const others = othersOf(overview);
  const trying = working === "sync";

  return (
    <Panel
      title={conflicts.length > 0 ? "Choose which copy to keep" : "Needs a hand"}
      description={conflicts.length > 0 ? "Wisp never mixes two copies of a world. Pick one, or keep both as separate worlds." : undefined}
      className="sync-surface"
    >
      <ul className="mt-3 flex flex-col gap-2.5">
        {conflicts.map((item) => {
          if (item.state.kind !== "conflict") return null;
          const state = item.state;
          const busy = working === item.key;
          return (
            <Case
              key={item.key}
              title={item.name}
              where={whereOf(item)}
              actions={
                <>
                  <Button variant="secondary" icon={Laptop} disabled={working !== null} onClick={() => onResolve(item, { keep: "here" })}>
                    Keep this computer's
                  </Button>
                  {state.choices.map((choice) => (
                    <Button key={choice.commit} variant="secondary" icon={CloudDownload} disabled={working !== null} onClick={() => onResolve(item, { keep: "cloud", commit: choice.commit })}>
                      Use {possessive(choice.device)}
                    </Button>
                  ))}
                  <Button
                    variant="secondary"
                    icon={busy ? LoaderCircle : CopyPlus}
                    className={cn(busy && "[&_svg]:animate-spin")}
                    disabled={working !== null}
                    onClick={() => onResolve(item, { keep: "both", commit: state.choices[0].commit })}
                  >
                    Keep both
                  </Button>
                </>
              }
            >
              Changed here{state.hereAt ? ` ${timeAgo(state.hereAt, now)}` : ""} and on {state.choices.map((choice) => `${choice.device} ${timeAgo(choice.at, now)}`).join(" and on ")}.
            </Case>
          );
        })}

        {failed.map((item) =>
          item.state.kind === "failed" ? (
            <Case
              key={item.key}
              title={`${item.name} didn't sync`}
              where={whereOf(item)}
              actions={
                <Button variant="secondary" icon={trying ? LoaderCircle : RefreshCw} className={cn(trying && "[&_svg]:animate-spin")} disabled={working !== null} onClick={onRetry}>
                  Try again
                </Button>
              }
            >
              {item.state.message}
              {item.state.advice && ` ${item.state.advice}`}
            </Case>
          ) : null,
        )}

        {newer.length > 0 && (
          <Case title={`${listOf(newer.map((item) => item.name))} ${newer.length === 1 ? "needs" : "need"} a newer Wisp`} actions={<UpdateWisp />}>
            A newer Wisp on another computer synced {newer.length === 1 ? "it" : "them"} in a way this one can't read. The copies here stay as they are until you update.
          </Case>
        )}

        {stuck.map((item) =>
          item.state.kind === "waiting" ? (
            <Case
              key={item.key}
              tone="wait"
              title={`${item.name} is waiting for ${others}`}
              where={whereOf(item)}
              actions={
                <Button variant="secondary" icon={trying ? LoaderCircle : RefreshCw} className={cn(trying && "[&_svg]:animate-spin")} disabled={working !== null} onClick={onRetry}>
                  Look again
                </Button>
              }
            >
              {item.state.files === 1 ? "A file hasn't" : `${item.state.files} files haven't`} arrived{item.state.since ? ` in ${spanOf(now - item.state.since)}` : ""}. Open Wisp on {others} and leave it online for a bit: it has been asked to send {item.state.files === 1 ? "it" : "them"} again. The copy here is untouched.
            </Case>
          ) : null,
        )}
      </ul>
    </Panel>
  );
}

import { ArrowDown, ArrowUp, ArrowUpCircle, Check, Cloud, CloudOff, Ellipsis, ExternalLink, History, Hourglass, LoaderCircle, MonitorPlay, RefreshCw, TriangleAlert, Unplug, type LucideIcon } from "lucide-react";
import { memo, useMemo, useState } from "react";
import type { Instance, SyncItem, SyncOverview } from "../../data/types";
import { cn } from "../../lib/cn";
import { formatBytes } from "../../lib/format";
import { useApp } from "../../state/AppContext";
import { InstanceAvatar } from "../instances/InstanceAvatar";
import { ContextMenu, type MenuAt } from "../ui/ContextMenu";
import { Panel } from "../ui/Page";
import { amountOf, describeItem, groupItems, troubleOf, type SyncGroup } from "./describe";
import { QuietButton } from "./parts";

const STATE: Record<SyncItem["state"]["kind"], { icon: LucideIcon; tone: string; word: string }> = {
  synced: { icon: Check, tone: "text-moss", word: "Synced" },
  pending: { icon: ArrowUp, tone: "text-amber", word: "Not sent yet" },
  "cloud-newer": { icon: ArrowDown, tone: "text-sky", word: "Newer in the cloud" },
  conflict: { icon: TriangleAlert, tone: "text-coral", word: "Two copies" },
  "in-use": { icon: MonitorPlay, tone: "text-sky", word: "Being played" },
  waiting: { icon: Hourglass, tone: "text-amber", word: "Arriving" },
  "cloud-only": { icon: Cloud, tone: "text-mute", word: "Only in the cloud" },
  removed: { icon: Unplug, tone: "text-mute", word: "Not synced" },
  failed: { icon: TriangleAlert, tone: "text-coral", word: "Didn't sync" },
  "needs-update": { icon: ArrowUpCircle, tone: "text-coral", word: "Needs a newer Wisp" },
};

/** Worlds shown under an instance, and instances in the list, before asking for the rest. */
const WORLDS_SHOWN = 5;
const GROUPS_SHOWN = 8;

interface FollowingProps {
  overview: SyncOverview;
  now: number;
  working: string | null;
  onHistory: (item: SyncItem) => void;
  onBring: (item: SyncItem) => void;
  onRemove: (item: SyncItem) => void;
}

/** Everything that follows you, worlds under their instances, each with where it stands. */
export const Following = memo(function Following({ overview, now, working, onHistory, onBring, onRemove }: FollowingProps) {
  const { home, openInstance, openWorld } = useApp();
  const groups = useMemo(() => groupItems(overview.items), [overview.items]);
  const [all, setAll] = useState(false);
  const [menu, setMenu] = useState<{ item: SyncItem; at: MenuAt } | null>(null);
  const here = overview.devices.find((device) => device.this)?.name ?? null;
  if (groups.length === 0) return null;
  const local = overview.items.filter((item) => item.state.kind !== "cloud-only");
  const away = overview.items.length - local.length;
  const worlds = local.filter((item) => item.kind === "world").length;
  const shown = all ? groups : groups.slice(0, GROUPS_SHOWN);
  const trouble = troubleOf(overview)?.kind;
  const row = { now, here, working, shut: trouble === "unreachable" || trouble === "needs-update", onHistory, onBring, onMenu: (item: SyncItem, at: MenuAt) => setMenu({ item, at }) };

  return (
    <Panel title="What follows you" description={`${amountOf(worlds, local.length - worlds) || "Nothing"} on this computer${away > 0 ? `, ${away} more only in the cloud` : ""}.`} className="sync-surface">
      <ul className="mt-2 divide-y divide-cream/8">
        {shown.map((group) => (
          <Group key={group.id} group={group} instance={home?.instances.find((instance) => instance.id === group.instance?.instanceId)} row={row} />
        ))}
      </ul>
      {groups.length > shown.length && (
        <QuietButton className="mt-3" onClick={() => setAll(true)}>
          Show {groups.length - shown.length} more {groups.length - shown.length === 1 ? "instance" : "instances"}
        </QuietButton>
      )}
      <ContextMenu
        at={menu?.at ?? null}
        label={menu ? `More for ${menu.item.name}` : "More"}
        onClose={() => setMenu(null)}
        items={
          menu
            ? [
                {
                  label: menu.item.kind === "world" ? "Open the world's page" : "Open the instance",
                  icon: ExternalLink,
                  onSelect: () => (menu.item.kind === "world" ? openWorld(`${menu.item.instanceId}/${menu.item.world}`) : openInstance(menu.item.instanceId!)),
                },
                ...(menu.item.kind === "world" && menu.item.state.kind !== "removed" ? [{ label: "Take out of the cloud…", icon: CloudOff, disabled: working !== null, onSelect: () => onRemove(menu.item) }] : []),
              ]
            : []
        }
      />
    </Panel>
  );
});

interface RowProps {
  now: number;
  here: string | null;
  working: string | null;
  /** The folder can't be read right now, so nothing can come out of it. */
  shut: boolean;
  onHistory: (item: SyncItem) => void;
  onBring: (item: SyncItem) => void;
  onMenu: (item: SyncItem, at: MenuAt) => void;
}

function Group({ group, instance, row }: { group: SyncGroup; instance: Instance | undefined; row: RowProps }) {
  const [all, setAll] = useState(false);
  const worlds = all ? group.worlds : group.worlds.slice(0, WORLDS_SHOWN);
  const more = group.worlds.length - worlds.length;
  return (
    <li className="py-3.5">
      <div className="flex items-center gap-3">
        {/* Its own box: the avatar's padding is a share of whatever holds it. */}
        <span className="block size-9 shrink-0">
          <InstanceAvatar instance={instance ?? { name: group.name, loader: "vanilla" }} className={cn("size-9 text-[15px]", !group.here && "opacity-60 grayscale")} />
        </span>
        {group.instance ? (
          <Entry item={group.instance} row={row} heading />
        ) : (
          <h3 className="min-w-0 truncate text-[15px] font-bold">{group.name}</h3>
        )}
      </div>
      {worlds.length > 0 && (
        <ul aria-label={`Worlds in ${group.name}`} className="ml-[17px] mt-1.5 flex flex-col border-l border-cream/10 pl-[30px]">
          {worlds.map((world) => (
            <li key={world.key} className="flex py-1.5">
              <Entry item={world} row={row} />
            </li>
          ))}
          {more > 0 && (
            <li className="pt-1.5">
              <QuietButton onClick={() => setAll(true)}>
                Show {more} more {more === 1 ? "world" : "worlds"}
              </QuietButton>
            </li>
          )}
        </ul>
      )}
    </li>
  );
}

/** One world or instance: its state, its size, who last changed it, and its older versions. */
function Entry({ item, row, heading = false }: { item: SyncItem; row: RowProps; heading?: boolean }) {
  const { now, here, working, shut, onHistory, onBring, onMenu } = row;
  const state = item.state;
  const look = STATE[state.kind];
  const Name = heading ? "h3" : "p";
  const busy = working === item.key;
  const text = describeItem(item, now, here);
  const bytes = item.bytes ?? (state.kind === "cloud-only" ? state.bytes : null);
  const offered = state.kind === "cloud-only";
  const versions = !offered && state.kind !== "removed" && item.versions !== 0;
  return (
    <div className="flex min-w-0 flex-1 items-center gap-3">
      <span className="flex min-w-0 flex-1 flex-col">
        <Name className={cn("truncate font-bold", heading ? "text-[15px]" : "text-sm", offered && "text-cream-300")}>{item.name}</Name>
        <span className="flex min-w-0 items-start gap-1.5 text-xs leading-relaxed text-cream-400">
          <look.icon size={13} strokeWidth={2.6} className={cn("mt-[3px] shrink-0", look.tone)} aria-hidden="true" />
          <span className="sr-only">{look.word}. </span>
          <span className="min-w-0 @xl:truncate" title={text}>
            {text}
            {bytes !== null && <span className="tabular-nums @xl:hidden"> · {formatBytes(bytes)}</span>}
          </span>
        </span>
      </span>
      {bytes !== null && <span className="hidden w-16 shrink-0 text-right text-[13px] tabular-nums text-cream-400 @xl:block">{formatBytes(bytes)}</span>}
      {offered && !state.needsInstance && (
        <QuietButton icon={busy ? LoaderCircle : ArrowDown} className={cn("@xl:w-[180px]", busy && "[&_svg]:animate-spin")} disabled={working !== null || shut} onClick={() => onBring(item)} aria-label={busy ? `Bringing it: ${item.name}` : `Bring it here: ${item.name}`}>
          {busy ? "Bringing it…" : "Bring it here"}
        </QuietButton>
      )}
      {state.kind === "removed" && item.instanceId !== null && item.world !== null && (
        <QuietButton icon={busy ? LoaderCircle : RefreshCw} className={cn("@xl:w-[140px]", busy && "[&_svg]:animate-spin")} disabled={working !== null || shut} onClick={() => onBring(item)} aria-label={busy ? `Syncing ${item.name}` : `Sync again: ${item.name}`}>
          {busy ? "Syncing…" : "Sync again"}
        </QuietButton>
      )}
      {versions && (
        <QuietButton icon={History} className="@xl:w-[140px]" onClick={() => onHistory(item)} aria-label={`Older versions of ${item.name}`}>
          <span className="@max-md:sr-only">Older versions</span>
        </QuietButton>
      )}
      {!offered && item.instanceId !== null && (
        <button
          type="button"
          aria-label={`More for ${item.name}`}
          aria-haspopup="menu"
          onClick={(event) => {
            const box = event.currentTarget.getBoundingClientRect();
            onMenu(item, { x: box.right - 214, y: box.bottom + 6 });
          }}
          className="grid size-7 shrink-0 place-items-center rounded-lg text-mute transition-colors hover:bg-cream/8 hover:text-cream"
        >
          <Ellipsis size={16} aria-hidden="true" />
        </button>
      )}
    </div>
  );
}

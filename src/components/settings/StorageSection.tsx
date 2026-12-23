import { Download, Eraser, FolderOpen, HardDrive, Layers, LoaderCircle, Moon } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useCallback, useEffect, useState } from "react";
import { freeSpace, getDataFolder, getHostedServers, getStorage, openDataFolder, planCleanup } from "../../data/api";
import type { CleanupPlan, HostedView, StorageItem, StorageReport, StorageUsage } from "../../data/types";
import { cn } from "../../lib/cn";
import { formatBytes, timeAgo } from "../../lib/format";
import { easeOutExpo } from "../../lib/motion";
import { useResource } from "../../lib/useResource";
import { useApp } from "../../state/AppContext";
import { InstanceAvatar } from "../instances/InstanceAvatar";
import { RestDialog } from "../instances/RestDialog";
import { RowButton } from "../servers/ServerRow";
import { Button } from "../ui/Button";
import { Panel } from "../ui/Page";
import { Loading, Skeleton } from "../ui/Skeleton";
import { Slider } from "../ui/Slider";
import { WorldArt } from "../worlds/WorldArt";
import type { SectionProps } from "./parts";

const failure = (error: unknown) => (error instanceof Error ? error.message : String(error));

const KINDS: { key: keyof StorageUsage; label: string; note: string; color: string }[] = [
  { key: "instances", label: "Instances", note: "Worlds, mods, screenshots and settings", color: "bg-cream" },
  { key: "servers", label: "Servers", note: "The ones you host, with their worlds", color: "bg-ember" },
  { key: "restorePoints", label: "Restore points", note: "Older copies of your worlds", color: "bg-coral" },
  { key: "gameFiles", label: "Game versions", note: "Minecraft itself and its libraries", color: "bg-sky" },
  { key: "assets", label: "Sounds and textures", note: "Shared by every version", color: "bg-moss" },
  { key: "java", label: "Java", note: "The runtimes games run on", color: "bg-amber" },
  { key: "cache", label: "Cache", note: "Installers and downloads", color: "bg-mute-2" },
  { key: "other", label: "Everything else", note: "Skins, journal, logs and settings", color: "bg-cream/30" },
];

/** Below this it isn't worth a button. */
const WORTH_IT = 1_000_000;
/** Rows before "Show all". */
const FIRST = 6;

const listed = (names: (string | number)[], most = 3) =>
  names.length > most ? `${names.slice(0, most).join(", ")} and ${names.length - most} more` : names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : String(names[0] ?? "");

/** What freeing up takes away, a line per kind. */
function parts(plan: CleanupPlan): { label: string; size: number }[] {
  return [
    { label: "Installers and downloads that already did their job", size: plan.downloads },
    { label: plan.versionNames.length > 0 ? `Minecraft ${listed(plan.versionNames)}, which nothing here plays` : "Game files nothing here plays with", size: plan.versions },
    { label: "Sounds and textures only those had", size: plan.sounds },
    { label: plan.javaNames.length > 0 ? `Java ${listed(plan.javaNames)}, which nothing here runs on` : "Java nothing here runs on", size: plan.java },
    { label: `Mods and libraries stored more than once (${plan.repeatedFiles.toLocaleString()} ${plan.repeatedFiles === 1 ? "file" : "files"})`, size: plan.repeated },
  ].filter((part) => part.size >= WORTH_IT / 10);
}

export function StorageSection({ settings, update }: SectionProps) {
  const { notify, home } = useApp();
  const [folder] = useResource(getDataFolder);
  // Kept on screen while it's measured again, so the bar moves instead of blinking.
  const [report, setReport] = useState<StorageReport | "failed" | null>(null);
  const [plan, setPlan] = useState<CleanupPlan | null>(null);
  const [freeing, setFreeing] = useState(false);

  const measure = useCallback(() => {
    void getStorage().then(setReport, () => setReport((current) => current ?? "failed"));
    void planCleanup().then(setPlan, () => setPlan(null));
  }, []);
  // An instance deleted, rested or brought back changes it.
  const instances = home?.instances;
  useEffect(measure, [measure, instances]);

  const openFolder = () => openDataFolder().catch((error: unknown) => notify({ tone: "info", title: "Couldn't open the folder", body: failure(error) }));

  const free = async () => {
    setFreeing(true);
    try {
      const freed = await freeSpace();
      notify({ tone: "success", title: `${formatBytes(freed)} freed`, body: "Your worlds, mods and settings are as they were." });
    } catch (error) {
      notify({ tone: "info", title: "Couldn't free up space", body: failure(error) });
    } finally {
      setFreeing(false);
      measure();
    }
  };

  const usage = report && report !== "failed" ? report.usage : null;
  const total = usage ? KINDS.reduce((sum, kind) => sum + usage[kind.key], 0) : 0;
  const goes = plan ? parts(plan) : [];

  return (
    <>
      <Panel title="Storage" icon={<HardDrive size={19} aria-hidden="true" />} description="Everything Wisp keeps lives in one folder." className="storage-surface">
        <div className="mt-3 flex flex-wrap items-center gap-3">
          <code className="min-w-0 flex-1 truncate rounded-xl bg-ink-900/70 px-3.5 py-2.5 font-mono text-[13px] text-cream-300 select-text">
            {folder.status === "ready" ? folder.data : folder.status === "error" ? "Unavailable" : "…"}
          </code>
          <Button variant="secondary" icon={FolderOpen} onClick={() => void openFolder()}>
            Open folder
          </Button>
        </div>

        {report === "failed" ? (
          <p className="mt-5 text-[13px] text-mute">Couldn't measure the folder.</p>
        ) : !usage ? (
          <Loading label="Measuring disk use" className="mt-5 flex flex-col gap-3">
            <Skeleton className="h-3 w-full rounded-full" />
            {[0, 1, 2].map((index) => (
              <Skeleton key={index} className="h-4 w-2/3 rounded-full" />
            ))}
          </Loading>
        ) : (
          <div className="mt-5">
            <p className="text-sm text-mute">
              <span className="font-display text-xl font-bold tabular-nums text-cream">{formatBytes(total)}</span> in total
            </p>
            <div role="img" aria-label="Disk use by kind" className="mt-3 flex h-3 w-full gap-0.5 overflow-hidden rounded-full bg-ink-900/70">
              {total > 0 &&
                KINDS.map((kind) =>
                  usage[kind.key] > 0 ? (
                    <span key={kind.key} className={cn(kind.color, "transition-[width] duration-700 ease-out-expo")} style={{ width: `${Math.max(0.8, (usage[kind.key] / total) * 100)}%` }} />
                  ) : null,
                )}
            </div>
            <ul className="mt-4 grid gap-x-6 gap-y-3 sm:grid-cols-2">
              {KINDS.map((kind) => (
                <li key={kind.key} className="flex items-start gap-2.5">
                  <span aria-hidden="true" className={`mt-1.5 size-2.5 shrink-0 rounded-full ${kind.color}`} />
                  <div className="min-w-0">
                    <p className="text-sm font-semibold">
                      {kind.label} <span className="font-normal tabular-nums text-mute">{formatBytes(usage[kind.key])}</span>
                    </p>
                    <p className="text-xs text-mute-2">{kind.note}</p>
                  </div>
                </li>
              ))}
            </ul>

            {plan && (
              <div className="ui-well mt-5 rounded-2xl border border-cream/7 bg-ink-900/45 p-4">
                {plan.total < WORTH_IT ? (
                  <p className="text-[13px] leading-relaxed text-mute">Nothing to free up: what's here is what your instances and servers use.</p>
                ) : (
                  <div className="flex flex-wrap items-start gap-x-6 gap-y-4">
                    <div className="min-w-[260px] flex-1">
                      <h3 className="text-sm font-bold">Nothing needs {formatBytes(plan.total)} of this</h3>
                      <ul className="mt-2 flex flex-col gap-1">
                        {goes.map((part) => (
                          <li key={part.label} className="flex items-baseline gap-3 text-[13px] leading-relaxed text-cream-300">
                            <span className="min-w-0 flex-1">{part.label}</span>
                            <span className="shrink-0 tabular-nums text-mute">{formatBytes(part.size)}</span>
                          </li>
                        ))}
                      </ul>
                      <p className="mt-2.5 text-xs leading-relaxed text-mute-2">Never a world, screenshot or setting. Wisp downloads the rest again if it's needed.</p>
                    </div>
                    <Button icon={freeing ? LoaderCircle : Eraser} disabled={freeing} onClick={() => void free()}>
                      {freeing ? "Freeing up…" : `Free up ${formatBytes(plan.total)}`}
                    </Button>
                  </div>
                )}
              </div>
            )}
          </div>
        )}
      </Panel>

      {report && report !== "failed" && report.items.length > 0 && <Biggest items={report.items} />}

      <Panel title="Downloads" icon={<Download size={19} aria-hidden="true" />}>
        <Slider
          label="Parallel downloads"
          description="How many files download at once when installing a version or modpack. Lower it on a slow connection."
          value={settings.concurrentDownloads}
          min={1}
          max={16}
          step={1}
          format={String}
          onChange={(concurrentDownloads) => update({ concurrentDownloads })}
        />
      </Panel>
    </>
  );
}

/** Every instance, world and server by size, each a click from its page. */
function Biggest({ items }: { items: StorageItem[] }) {
  const { home, launches, now, openInstance, openWorld, openHosted } = useApp();
  const [all, setAll] = useState(false);
  const [resting, setResting] = useState<StorageItem | null>(null);
  const [servers, setServers] = useState<HostedView[]>([]);
  useEffect(() => {
    let live = true;
    getHostedServers().then(
      (found) => live && setServers(found),
      () => {},
    );
    return () => {
      live = false;
    };
  }, []);

  const instance = (id: string | undefined) => home?.instances.find((candidate) => candidate.id === id);
  const largest = items[0]?.size || 1;
  const shown = all ? items : items.slice(0, FIRST);

  const row = (item: StorageItem) => {
    const owner = item.kind === "instance" ? instance(item.id) : instance(item.instanceId);
    const world = item.kind === "world" ? home?.worlds.find((candidate) => candidate.id === `${item.instanceId}/${item.id}`) : undefined;
    const server = item.kind === "server" ? servers.find((candidate) => candidate.id === item.id) : undefined;
    const open = item.kind === "instance" ? () => openInstance(item.id) : item.kind === "world" ? () => openWorld(`${item.instanceId}/${item.id}`) : () => openHosted(item.id);
    const played = item.lastUsed ? `${item.kind === "server" ? "ran" : "played"} ${timeAgo(item.lastUsed, now)}` : item.kind === "server" ? "never started" : "never played";
    const detail = [
      item.kind === "world" ? `World in ${owner?.name ?? "an instance"}` : item.kind === "server" ? "Server" : owner?.resting ? "Resting" : "Instance",
      item.kind !== "world" && item.worlds >= WORTH_IT ? `${formatBytes(item.worlds)} of worlds` : "",
      item.kind !== "world" && item.mods >= WORTH_IT ? `${formatBytes(item.mods)} of mods` : "",
      played,
    ].filter(Boolean);
    const canRest = item.kind === "instance" && owner && !owner.resting && !launches[item.id] && item.mods - item.shared >= 5 * WORTH_IT;
    return (
      <li key={`${item.kind} ${item.instanceId ?? ""} ${item.id}`} className="group relative -mx-2.5 flex items-center gap-3.5 rounded-2xl px-2.5 py-2.5 transition-colors hover:bg-cream/5">
        <button type="button" onClick={open} aria-label={`Open ${item.name}`} className="absolute inset-0 rounded-[inherit]" />
        {item.kind === "world" ? (
          <WorldArt world={world ?? { name: item.name, icon: null, cover: null, lastPlayed: item.lastUsed ?? 0 }} width={120} className="size-10 shrink-0 rounded-[13px]" iconClassName="size-10 rounded-[13px]" />
        ) : (
          <InstanceAvatar instance={server ?? owner ?? { name: item.name, loader: "vanilla" }} className="size-10 text-base" />
        )}
        <div className="pointer-events-none min-w-0 flex-1">
          <div className="flex items-center gap-3">
            <div className="min-w-0 flex-1">
              <p className="truncate text-sm font-bold">{item.name}</p>
              <p className="truncate text-xs text-mute-2">{detail.join(" · ")}</p>
            </div>
            {canRest && (
              <span className="pointer-events-auto">
                <RowButton onClick={() => setResting(item)} label={`Rest ${item.name}`}>
                  <Moon size={12} aria-hidden="true" />
                  Rest
                </RowButton>
              </span>
            )}
            <p className="w-[4.25rem] shrink-0 text-right text-sm font-semibold tabular-nums">{formatBytes(item.size)}</p>
          </div>
          <span aria-hidden="true" className="mt-1.5 block h-1 w-full overflow-hidden rounded-full bg-cream/7">
            <span className={cn("block h-full rounded-full transition-[width] duration-700 ease-out-expo", item.kind === "server" ? "bg-ember" : item.kind === "world" ? "bg-moss" : "bg-cream")} style={{ width: `${Math.max(1, (item.size / largest) * 100)}%` }} />
          </span>
        </div>
      </li>
    );
  };

  return (
    <Panel title="What takes the most" icon={<Layers size={19} aria-hidden="true" />} description="Every instance, world and server. Rest one you're not playing: its mods make room and come back when you press Play." className="storage-surface">
      <ul className="mt-2 flex flex-col">
        {shown.slice(0, FIRST).map(row)}
        <AnimatePresence initial={false}>
          {all && items.length > FIRST && (
            <m.li key="rest" initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ duration: 0.4, ease: easeOutExpo }} className="-mx-2.5 overflow-hidden px-2.5">
              <ul className="flex flex-col">{items.slice(FIRST).map(row)}</ul>
            </m.li>
          )}
        </AnimatePresence>
      </ul>
      {items.length > FIRST && (
        <button type="button" onClick={() => setAll((open) => !open)} aria-expanded={all} className="mt-1 rounded-full px-1 text-[13px] font-bold text-mute transition-colors hover:text-cream">
          {all ? "Show fewer" : `Show all ${items.length}`}
        </button>
      )}
      <RestDialog instance={resting ? (instance(resting.id) ?? null) : null} size={resting ? resting.mods - resting.shared : undefined} onClose={() => setResting(null)} />
    </Panel>
  );
}

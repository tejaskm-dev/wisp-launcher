import { Check, LoaderCircle, Package, Plus, X } from "lucide-react";
import { m } from "motion/react";
import { useMemo, useState } from "react";
import { getCollection } from "../../data/api";
import type { Collection, CollectionProject, Instance } from "../../data/types";
import { cn } from "../../lib/cn";
import { formatCount, instanceLabel, loaderName } from "../../lib/format";
import { fadeUp } from "../../lib/motion";
import { useResource } from "../../lib/useResource";
import { useApp } from "../../state/AppContext";
import { fits } from "../install/compat";
import { InstanceAvatar } from "../instances/InstanceAvatar";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { Loading, Skeleton } from "../ui/Skeleton";
import { bestHome, runsOn } from "./collectionFit";

const NEW = "new";

/** A pasted Modrinth collection: what's in it, and one button that puts it into an instance. */
export function CollectionView({ id, onClose }: { id: string; onClose: () => void }) {
  const [collection, retry] = useResource(() => getCollection(id));
  if (collection.status === "loading") {
    return (
      <Loading label="Opening the collection" className="flex flex-col gap-3">
        <Skeleton className="h-28 w-full rounded-[24px]" />
        {[0, 1, 2, 3].map((index) => (
          <Skeleton key={index} className="h-16 w-full rounded-2xl" />
        ))}
      </Loading>
    );
  }
  if (collection.status === "error") {
    return (
      <m.div variants={fadeUp}>
        <EmptyState
          pose="map"
          title="Couldn't open that collection"
          body={collection.message}
          actions={
            <>
              <Button onClick={retry}>Try again</Button>
              <Button variant="secondary" onClick={onClose}>
                Back to searching
              </Button>
            </>
          }
        />
      </m.div>
    );
  }
  return <Opened collection={collection.data} onClose={onClose} />;
}

/** Why a project can't go into the picked instance, or null when it can. */
type Verdict = (project: CollectionProject) => string | null;

function Opened({ collection, onClose }: { collection: Collection; onClose: () => void }) {
  const { home, addCollection, installs, openProject, discoverFor } = useApp();
  const best = useMemo(() => bestHome(collection.projects), [collection]);
  const verdictFor = (instance: Instance): Verdict => (project) => {
    const verdict = fits(project, instance);
    if (project.projectType === "modpack" || project.projectType === "datapack") return project.projectType === "modpack" ? "A whole modpack" : "Goes into a world";
    return verdict.ok ? null : verdict.reason;
  };
  const verdictForNew: Verdict = (project) => (best && runsOn(project, best.loader, best.gameVersion) ? null : best ? `Nothing for ${loaderName(best.loader)} ${best.gameVersion}` : "Nothing to run it on");

  const choices = useMemo(() => {
    const counted = (home?.instances ?? []).map((instance) => ({ instance, count: collection.projects.filter((project) => verdictFor(instance)(project) === null).length }));
    // The one whose page sent you here first, then those that can have the most of it.
    return counted.sort((a, b) => Number(b.instance.id === discoverFor) - Number(a.instance.id === discoverFor) || b.count - a.count);
  }, [home?.instances, collection, discoverFor]);
  const [picked, setPicked] = useState<string>(() => (discoverFor && choices.some((choice) => choice.instance.id === discoverFor && choice.count > 0) ? discoverFor : best ? NEW : (choices[0]?.instance.id ?? NEW)));
  const instance = choices.find((choice) => choice.instance.id === picked)?.instance ?? null;
  const verdict = instance ? verdictFor(instance) : verdictForNew;
  const going = collection.projects.filter((project) => verdict(project) === null);
  const left = collection.projects.filter((project) => verdict(project) !== null);
  const busy = installs[`collection:${collection.id}`] !== undefined;

  const add = () => {
    const ids = going.map((project) => project.id);
    if (instance) addCollection(collection, ids, { instanceId: instance.id });
    else if (best) addCollection(collection, ids, { create: { name: collection.name, gameVersion: best.gameVersion, loader: best.loader, loaderVersion: null, icon: null } });
  };

  const row = (project: CollectionProject) => {
    const reason = verdict(project);
    return (
      <li key={project.id} className={cn("group relative flex items-center gap-3.5 rounded-2xl px-3 py-2.5 transition-colors hover:bg-cream/5", reason !== null && "opacity-60")}>
        <button type="button" onClick={() => openProject(project.id)} aria-label={`Open ${project.title}`} className="absolute inset-0 rounded-[inherit]" />
        {project.iconUrl ? (
          <img src={project.iconUrl} alt="" loading="lazy" decoding="async" className="size-10 shrink-0 rounded-[13px] bg-ink-700 object-cover" />
        ) : (
          <span className="grid size-10 shrink-0 place-items-center rounded-[13px] bg-ink-700 text-cream-300">
            <Package size={17} aria-hidden="true" />
          </span>
        )}
        <div className="pointer-events-none min-w-0 flex-1">
          <p className="truncate text-sm font-bold">{project.title}</p>
          <p className="truncate text-xs text-mute">{project.description}</p>
        </div>
        <span className={cn("shrink-0 text-xs", reason === null ? "tabular-nums text-mute-2" : "font-semibold text-amber-soft")}>{reason ?? `${formatCount(project.downloads)} downloads`}</span>
      </li>
    );
  };

  const choice = (value: string, avatar: React.ReactNode, title: string, detail: string, count: number) => {
    const selected = picked === value;
    return (
      <button
        key={value}
        type="button"
        role="radio"
        aria-checked={selected}
        disabled={count === 0}
        onClick={() => setPicked(value)}
        className={cn("flex w-full items-center gap-3 rounded-2xl border p-2.5 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-45", selected ? "border-cream/45 bg-cream/8" : "border-cream/8 enabled:hover:border-cream/25")}
      >
        {avatar}
        <span className="min-w-0 flex-1">
          <span className="block truncate text-sm font-bold">{title}</span>
          <span className="block truncate text-xs text-mute">{detail}</span>
        </span>
        <span className={cn("shrink-0 text-xs font-bold tabular-nums", count === collection.projects.length ? "text-moss-soft" : "text-mute")}>
          {count} of {collection.projects.length}
        </span>
      </button>
    );
  };

  return (
    <m.div variants={fadeUp} className="grid items-start gap-6 lg:grid-cols-[minmax(0,1fr)_320px]">
      <section className="wisp-surface storage-surface flex min-w-0 flex-col rounded-[24px] p-6">
        <header className="mb-3 flex items-start gap-4">
          {collection.iconUrl ? (
            <img src={collection.iconUrl} alt="" className="size-14 shrink-0 rounded-2xl bg-ink-700 object-cover" />
          ) : (
            <span className="grid size-14 shrink-0 place-items-center rounded-2xl bg-ink-700 text-cream-300">
              <Package size={22} aria-hidden="true" />
            </span>
          )}
          <div className="min-w-0 flex-1">
            <p className="text-xs font-bold text-mute">Modrinth collection</p>
            <h2 className="truncate font-display text-[24px] font-bold leading-tight tracking-[-0.01em]">{collection.name}</h2>
            {collection.description && <p className="mt-0.5 line-clamp-2 text-[13px] leading-relaxed text-mute">{collection.description}</p>}
          </div>
          <button type="button" onClick={onClose} aria-label="Close the collection" className="grid size-9 shrink-0 place-items-center rounded-full text-mute transition-colors hover:bg-cream/8 hover:text-cream">
            <X size={17} aria-hidden="true" />
          </button>
        </header>
        {collection.projects.length === 0 ? (
          <p className="py-6 text-center text-sm text-mute">There's nothing in it yet.</p>
        ) : (
          <>
            <ul className="-mx-3 flex flex-col">{going.map(row)}</ul>
            {left.length > 0 && (
              <>
                <h3 className="mt-4 mb-1 text-[13px] font-bold text-mute">
                  {left.length === 1 ? "1 can't go" : `${left.length} can't go`} into {instance ? instance.name : "it"}
                </h3>
                <ul className="-mx-3 flex flex-col">{left.map(row)}</ul>
              </>
            )}
          </>
        )}
      </section>

      <aside className="wisp-surface storage-surface sticky top-24 flex flex-col gap-3 rounded-[24px] p-5">
        <h3 className="font-display text-[17px] font-bold">Put it in</h3>
        <div role="radiogroup" aria-label="Where to put it" className="-mx-1 flex max-h-[min(420px,50vh)] flex-col gap-1.5 overflow-y-auto px-1">
          {best &&
            choice(
              NEW,
              <span className="grid size-10 shrink-0 place-items-center rounded-[13px] bg-cream/8 text-cream-300">
                <Plus size={18} aria-hidden="true" />
              </span>,
              "A new instance",
              `${loaderName(best.loader)} ${best.gameVersion} fits best`,
              best.fits,
            )}
          {choices.map(({ instance: candidate, count }) => choice(candidate.id, <InstanceAvatar instance={candidate} className="size-10 text-base" />, candidate.name, instanceLabel(candidate), count))}
        </div>
        <Button icon={busy ? LoaderCircle : Check} disabled={busy || going.length === 0} onClick={add} className="w-full">
          {busy ? "Adding…" : going.length === 0 ? "Nothing fits" : instance ? `Add ${going.length}` : `Make it, with ${going.length}`}
        </Button>
        <p className="text-xs leading-relaxed text-mute-2">Wisp picks the newest build of each that fits and adds what they need.</p>
      </aside>
    </m.div>
  );
}

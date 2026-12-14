import { ArrowRight, Play } from "lucide-react";
import { m } from "motion/react";
import { useEffect, useRef, useState } from "react";
import type { Instance, WorldSummary } from "../../data/types";
import { instanceLabel, timeAgo } from "../../lib/format";
import { cn } from "../../lib/cn";
import { easeOutExpo } from "../../lib/motion";
import { Sparkle } from "../brand/Sparkle";
import { InstanceAvatar } from "../instances/InstanceAvatar";
import type { WorldLaunch } from "../WorldsSection";
import { WorldThumb } from "../worlds/WorldArt";

const CARD_MIN = 228;
const GAP = 14;
const MOST = 6;

/** How many cards fit on one row of this width. */
function useFit() {
  const ref = useRef<HTMLUListElement>(null);
  const [count, setCount] = useState(4);
  useEffect(() => {
    const list = ref.current;
    if (!list) return;
    const observer = new ResizeObserver(([entry]) => {
      const width = entry?.contentRect.width ?? 0;
      setCount(Math.max(1, Math.min(MOST, Math.floor((width + GAP) / (CARD_MIN + GAP)))));
    });
    observer.observe(list);
    return () => observer.disconnect();
  }, []);
  return { ref, count };
}

interface ShelfProps {
  worlds: WorldSummary[];
  /** Shown instead when there are no worlds yet. */
  instances: Instance[];
  selectedId: string | null;
  now: number;
  viewOf: (world: WorldSummary) => WorldLaunch;
  onSelectWorld: (world: WorldSummary) => void;
  onPlayWorld: (world: WorldSummary) => void;
  onSelectInstance: (instance: Instance) => void;
  onPlayInstance: (instance: Instance) => void;
  onSeeAll: () => void;
  /** The opening's delay before the row rises in, or null to just fade. */
  reveal: number | null;
}

/** "Jump back in": your latest worlds along the bottom of Home. Click to choose, double-click to play. */
export function Shelf(props: ShelfProps) {
  const { worlds, instances, selectedId, now, viewOf, onSeeAll, reveal } = props;
  const { ref, count } = useFit();
  const showingWorlds = worlds.length > 0;
  if (!showingWorlds && instances.length === 0) return null;

  return (
    <m.section
      aria-labelledby="shelf-title"
      initial={{ opacity: 0, y: 14 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.8, delay: reveal ?? 0.1, ease: easeOutExpo }}
      className="relative"
    >
      <div className="mb-3.5 flex items-center gap-4">
        <h2 id="shelf-title" className="shrink-0 font-pixel text-[14px] font-medium uppercase tracking-[0.22em] text-cream/80">
          {showingWorlds ? "Jump back in" : "Your instances"}
        </h2>
        <span aria-hidden="true" className="h-px flex-1 bg-linear-to-r from-cream/25 to-cream/5" />
        <button type="button" onClick={onSeeAll} className="group flex shrink-0 items-center gap-1.5 text-[14px] font-medium text-cream/75 transition-colors hover:text-cream">
          {showingWorlds ? "See all worlds" : "See all instances"}
          <ArrowRight size={15} className="transition-transform duration-300 ease-out-expo group-hover:translate-x-0.5" aria-hidden="true" />
        </button>
      </div>
      <ul ref={ref} className="grid" style={{ gridTemplateColumns: `repeat(${count}, minmax(0, 1fr))`, gap: GAP }}>
        {showingWorlds
          ? worlds.slice(0, count).map((world, index) => {
              const launch = viewOf(world);
              return (
                <Card
                  key={world.id}
                  index={index}
                  reveal={reveal}
                  selected={world.id === selectedId}
                  thumb={<WorldThumb world={world} className="size-full" />}
                  title={world.name}
                  detail={launch.view.kind === "running" ? "Playing now" : launch.view.kind === "busy" ? launch.view.label : timeAgo(world.lastPlayed, now)}
                  live={launch.view.kind === "running"}
                  onSelect={() => props.onSelectWorld(world)}
                  onPlay={launch.blocked || launch.view.kind !== "idle" ? null : () => props.onPlayWorld(world)}
                />
              );
            })
          : instances.slice(0, count).map((instance, index) => (
              <Card
                key={instance.id}
                index={index}
                reveal={reveal}
                selected={instance.id === selectedId}
                thumb={<InstanceAvatar instance={instance} className="size-full rounded-none text-xl" />}
                title={instance.name}
                detail={instance.lastPlayed !== null ? timeAgo(instance.lastPlayed, now) : instanceLabel(instance)}
                live={false}
                onSelect={() => props.onSelectInstance(instance)}
                onPlay={() => props.onPlayInstance(instance)}
              />
            ))}
      </ul>
    </m.section>
  );
}

function Card({
  index,
  reveal,
  selected,
  thumb,
  title,
  detail,
  live,
  onSelect,
  onPlay,
}: {
  index: number;
  reveal: number | null;
  selected: boolean;
  thumb: React.ReactNode;
  title: string;
  detail: string;
  live: boolean;
  onSelect: () => void;
  /** Null while it can't start (already running, or its instance is busy). */
  onPlay: (() => void) | null;
}) {
  return (
    <m.li
      initial={{ opacity: 0, y: 12 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.7, delay: (reveal ?? 0.1) + 0.08 + index * 0.06, ease: easeOutExpo }}
      className="group relative"
    >
      <button
        type="button"
        aria-pressed={selected}
        onClick={onSelect}
        onDoubleClick={onPlay ?? undefined}
        className={cn(
          "ui-card flex h-[78px] w-full items-center gap-3.5 rounded-[18px] border p-2.5 pr-4 text-left transition-[border-color,background-color,transform] duration-300 ease-out-expo",
          selected ? "border-cream/75 bg-ink-900/80" : "border-cream/12 bg-ink-950/62 hover:-translate-y-0.5 hover:border-cream/32 hover:bg-ink-900/70",
        )}
      >
        <span className="size-[56px] shrink-0 overflow-hidden rounded-xl ring-1 ring-cream/10 transition-transform duration-500 ease-out-expo group-hover:scale-[1.04]">{thumb}</span>
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="line-clamp-2 font-pixel text-[16.5px] font-semibold leading-[1.05] text-cream">{title}</span>
          <span className={cn("flex items-center gap-1.5 truncate text-[13px]", live ? "font-semibold text-moss-soft" : "text-cream/55")}>
            {live && <span aria-hidden="true" className="size-1.5 rounded-full bg-moss" />}
            {detail}
          </span>
        </span>
      </button>
      {/* Straight into the world, without choosing it first. */}
      {onPlay && (
        <button
          type="button"
          aria-label={`Play ${title}`}
          onClick={onPlay}
          className="absolute left-[10px] top-[10px] grid size-[56px] place-items-center rounded-xl bg-ink-950/55 text-cream opacity-0 transition-opacity duration-200 focus-visible:opacity-100 group-hover:opacity-100"
        >
          <Play size={18} fill="currentColor" strokeWidth={0} aria-hidden="true" />
        </button>
      )}
      {selected && <Sparkle className="pointer-events-none absolute -right-1 -top-1.5 size-4 text-ember" />}
    </m.li>
  );
}

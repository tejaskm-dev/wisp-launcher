import { Box, ChevronDown, Download, Globe, Plus, SquareArrowOutUpRight } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { lazy, Suspense, useEffect, useRef, useState, type ReactNode } from "react";
import { FriendAvatar } from "../components/friends/FriendAvatar";
import { useSocial } from "../components/friends/useSocial";
import { describeLaunch, type LaunchView } from "../components/launch/describe";
import { ParchmentButton, ParchmentPlay } from "../components/modern/ParchmentButton";
import type { Entrance } from "../components/modern/Scene";
import { setSceneCues } from "../components/modern/sceneCues";
import { Shelf } from "../components/modern/Shelf";
import { ModpacksSection } from "../components/ModpacksSection";
import { NewsPanel } from "../components/NewsPanel";
import { QuickActions, type QuickActionId } from "../components/QuickActions";
import { ServersSection } from "../components/servers/ServersSection";
import { SyncPanel } from "../components/SyncPanel";
import { Loading, Skeleton } from "../components/ui/Skeleton";
import { MenuItem, Popover } from "../components/ui/Popover";
import type { WorldLaunch } from "../components/WorldsSection";
import { worldLaunch } from "../components/worlds/launch";
import { playTime, worldMode } from "../components/worlds/WorldArt";
import type { Friend, HomeSnapshot, Instance, ServerCard, WorldSummary } from "../data/types";
import { cn } from "../lib/cn";
import { instanceLabel, timeAgo } from "../lib/format";
import { useLook } from "../lib/look";
import { easeOutExpo, stagger } from "../lib/motion";
import { useApp } from "../state/AppContext";
import { requestFriendsView } from "../state/friendsNav";

/** Native's player, and the renderer behind it, load only when Native's Home shows. */
const NativePlayer = lazy(() => import("../components/modern/NativePlayer").then((module) => ({ default: module.NativePlayer })));

/** A wipe in blocks, the way a Minecraft world loads in chunks. */
const blocky = (progress: number) => Math.ceil(progress * 9) / 9;

const IDLE_VIEW: LaunchView = { kind: "idle", label: "Play", detail: "", progress: null };

/** Rounded glass chips under Play: dark enough to read over the scene, with no blur behind them. */
const CHIP = "flex h-10 items-center gap-2 rounded-full border border-cream/14 bg-ink-950/55 px-4 text-[14px] font-medium text-cream/90 transition-colors hover:border-cream/32 hover:text-cream";

/**
 * Home, in the Modern look: the world you're about to play, large, over the living scene, with
 * Play beneath it and your latest worlds along the bottom. The rest of Home (sync, servers, news)
 * waits below, on a panel that rises over the scene as you scroll.
 */
export function ModernHomePage({ entrance }: { entrance: Entrance }) {
  const app = useApp();
  const look = useLook();
  const { home, now, navigate, openNewInstance, launches, launchWorlds, play, stop, settings, openWorld, bringOver, requestInstall } = app;
  const sections = settings?.home ?? { worlds: true, quickActions: true, modpacks: true, news: true };
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [instanceId, setInstanceId] = useState<string | null>(null);
  const rootRef = useRef<HTMLDivElement>(null);

  const worlds = home?.worlds ?? null;
  const instances = home?.instances ?? [];
  const selected = worlds?.find((world) => world.id === selectedId) ?? worlds?.[0] ?? null;
  const instance = instances.find((candidate) => candidate.id === instanceId) ?? instances[0] ?? null;
  const viewOf = (world: WorldSummary): WorldLaunch => worldLaunch(world, launches, launchWorlds, now);

  // While the world's instance is busy with something else, Play shows (and stops) that.
  const view: LaunchView = selected
    ? (() => {
        const own = viewOf(selected);
        return own.blocked ? describeLaunch(launches[selected.instanceId], now) : own.view;
      })()
    : instance
      ? describeLaunch(launches[instance.id], now)
      : IDLE_VIEW;

  const start = entrance === "full" ? 1.05 : entrance === "quick" ? 0.4 : 0;

  // The ghost goes through the gate while a game starts or runs, and comes back after.
  const away = view.kind === "busy" || view.kind === "running";
  useEffect(() => setSceneCues({ away }), [away]);
  useEffect(() => () => setSceneCues({ away: false, lookAtPlay: false, dim: 0 }), []);

  // Scrolling down dims the scene under the panel.
  useEffect(() => {
    const scroller = rootRef.current?.closest("main");
    if (!scroller) return;
    let frame = 0;
    const onScroll = () => {
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        setSceneCues({ dim: Math.min(1, Math.round((scroller.scrollTop / (scroller.clientHeight * 0.6)) * 40) / 40) });
      });
    };
    onScroll();
    scroller.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      scroller.removeEventListener("scroll", onScroll);
      cancelAnimationFrame(frame);
    };
  }, []);

  const onQuickAction = (action: QuickActionId) => {
    if (action === "import") bringOver();
    else if (action === "instance") openNewInstance();
    else if (action === "modpacks") navigate("discover");
    else navigate("sync");
  };

  return (
    <m.div ref={rootRef} exit={{ opacity: 0, transition: { duration: 0.15 } }} className="relative">
      {/* The first screen: the hero, centred over the scene's open sky, and the shelf at its foot. */}
      <div className="flex min-h-[calc(100vh-64px-26px)] flex-col px-8 pb-7">
        <div className="home-stage flex flex-1 items-center justify-end py-6">
          {/* Native: your player, at the play box. */}
          {look === "native" && home !== null && (
            <Suspense fallback={<div className="native-player" />}>
              <NativePlayer />
            </Suspense>
          )}
          <div className="home-hero mr-[3%] flex w-[min(620px,56%)] flex-col items-center text-center">
            {home === null ? (
              <HeroLoading />
            ) : selected ? (
              <WorldHero
                key="world"
                world={selected}
                worlds={worlds ?? []}
                view={view}
                now={now}
                start={start}
                onSelect={(world) => setSelectedId(world.id)}
                onOpen={() => openWorld(selected.id)}
                onPlay={() => play(selected.instanceId, selected.folder)}
                onStop={() => stop(selected.instanceId)}
              />
            ) : instance ? (
              <InstanceHero
                key="instance"
                instance={instance}
                instances={instances}
                view={view}
                now={now}
                start={start}
                onSelect={(chosen) => setInstanceId(chosen.id)}
                onPlay={() => play(instance.id)}
                onStop={() => stop(instance.id)}
              />
            ) : (
              <WelcomeHero home={home} start={start} onImport={bringOver} onNew={openNewInstance} />
            )}
          </div>
        </div>
        {home !== null && (
          <Shelf
            worlds={worlds ?? []}
            instances={instances}
            selectedId={selected ? selected.id : (instance?.id ?? null)}
            now={now}
            viewOf={viewOf}
            onSelectWorld={(world) => (world.id === selected?.id ? openWorld(world.id) : setSelectedId(world.id))}
            onPlayWorld={(world) => {
              setSelectedId(world.id);
              setSceneCues((cues) => ({ hops: cues.hops + 1 }));
              play(world.instanceId, world.folder);
            }}
            onSelectInstance={(chosen) => setInstanceId(chosen.id)}
            onPlayInstance={(chosen) => {
              setInstanceId(chosen.id);
              play(chosen.id);
            }}
            onSeeAll={() => navigate(worlds?.length ? "worlds" : "instances")}
            reveal={start + 0.35}
          />
        )}
      </div>

      {/* The rest of Home, on a panel that rises over the scene: its top edge shows, to say there's more. */}
      <m.section
        aria-label="More on Home"
        variants={stagger}
        initial="hidden"
        animate="show"
        className="home-sheet relative rounded-t-[30px] bg-[linear-gradient(180deg,rgb(26_21_17/0.92),rgb(16_13_11/0.97)_220px)] px-7 pb-12 pt-9 shadow-[inset_0_1px_0_rgb(255_228_190/0.08),inset_0_0_0_1px_rgb(244_238_228/0.06),0_-30px_60px_rgba(0,0,0,0.35)]"
      >
        <span aria-hidden="true" className="absolute left-1/2 top-2.5 h-1 w-10 -translate-x-1/2 rounded-full bg-cream/15" />
        {sections.quickActions && (
          <div className="mb-9">
            <QuickActions onAction={onQuickAction} />
          </div>
        )}
        <div className="grid grid-cols-1 items-start gap-x-7 gap-y-9 lg:grid-cols-[minmax(0,1fr)_minmax(290px,340px)]">
          <m.div variants={stagger} className="flex min-w-0 flex-col gap-9">
            <SyncPanel home={home} onOpen={() => navigate("sync")} />
            {sections.modpacks && (
              <ModpacksSection
                onInstall={(pack) => requestInstall({ projectId: pack.id, title: pack.title, projectType: "modpack", iconUrl: pack.iconUrl })}
                onBrowse={() => navigate("discover")}
              />
            )}
          </m.div>
          <m.div variants={stagger} className="flex min-w-0 flex-col gap-9">
            {sections.worlds && <ServersSection servers={home?.servers ?? null} />}
            {sections.news && <NewsPanel />}
          </m.div>
        </div>
      </m.section>
    </m.div>
  );
}

/** The parts of the hero rise in one after another; `start` is when the first begins. */
function Rise({ start, step, children, className }: { start: number; step: number; children: ReactNode; className?: string }) {
  return (
    <m.div
      className={className}
      initial={{ opacity: 0, y: 14 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.9, delay: start + step * 0.09, ease: easeOutExpo }}
    >
      {children}
    </m.div>
  );
}

function Eyebrow({ children }: { children: ReactNode }) {
  return (
    <p className="flex items-center justify-center gap-3.5 font-pixel text-[14.5px] font-medium uppercase tracking-[0.24em] text-cream/80 [text-shadow:0_1px_12px_rgba(0,0,0,0.6)]">
      <span aria-hidden="true" className="h-px w-8 bg-linear-to-r from-cream/0 to-cream/50" />
      {children}
      <span aria-hidden="true" className="h-px w-8 bg-linear-to-l from-cream/0 to-cream/50" />
    </p>
  );
}

/** The big serif title; a new one wipes in, in blocks. */
function Headline({ id, children }: { id: string; children: string }) {
  return (
    <div className="relative mt-3 w-full">
      <AnimatePresence mode="wait" initial={false}>
        <m.h1
          key={id}
          id="hero-title"
          initial={{ clipPath: "inset(0% 100% 0% 0%)" }}
          animate={{ clipPath: "inset(0% 0% 0% 0%)" }}
          exit={{ clipPath: "inset(0% 0% 0% 100%)" }}
          transition={{ duration: 0.38, ease: blocky }}
          className="line-clamp-2 text-balance px-2 py-1.5 font-pixel text-[clamp(40px,4.7vw,76px)] font-semibold leading-[1.02] tracking-[0.01em] text-cream [text-shadow:0_4px_0_rgba(0,0,0,0.38),0_4px_40px_rgba(0,0,0,0.5)]"
        >
          {children}
        </m.h1>
      </AnimatePresence>
    </div>
  );
}

function Subline({ parts, id }: { parts: (string | null | false)[]; id: string }) {
  return (
    <AnimatePresence mode="wait" initial={false}>
      <m.p
        key={id}
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        exit={{ opacity: 0 }}
        transition={{ duration: 0.2 }}
        className="mt-2 flex flex-wrap items-center justify-center gap-x-2.5 text-[15px] text-cream/75 [text-shadow:0_1px_14px_rgba(0,0,0,0.7)]"
      >
        {parts.filter(Boolean).map((part, index) => (
          <span key={index} className="flex items-center gap-2.5">
            {index > 0 && <span aria-hidden="true" className="size-1 rounded-full bg-cream/40" />}
            {part}
          </span>
        ))}
      </m.p>
    </AnimatePresence>
  );
}

function WorldHero({
  world,
  worlds,
  view,
  now,
  start,
  onSelect,
  onOpen,
  onPlay,
  onStop,
}: {
  world: WorldSummary;
  worlds: WorldSummary[];
  view: LaunchView;
  now: number;
  start: number;
  onSelect: (world: WorldSummary) => void;
  onOpen: () => void;
  onPlay: () => void;
  onStop: () => void;
}) {
  const running = view.kind === "running";
  const mode = worldMode(world);
  return (
    <>
      <Rise start={start} step={0}>
        <Eyebrow>{running ? "Now playing" : "Continue your world"}</Eyebrow>
      </Rise>
      <Rise start={start} step={1} className="w-full">
        <Headline id={world.id}>{world.name}</Headline>
        <Subline
          id={world.id}
          parts={[mode, world.loader, running ? null : `Played ${timeAgo(world.lastPlayed, now)}`, !running && !!world.playSeconds && `${playTime(world.playSeconds!)} in all`]}
        />
        {world.note && (
          <p className="mx-auto mt-3 line-clamp-2 max-w-[440px] font-serif text-[19px] italic leading-snug text-cream-200/90 [text-shadow:0_1px_14px_rgba(0,0,0,0.7)]">
            “{world.note}”
          </p>
        )}
      </Rise>
      <Rise start={start} step={2} className="mt-8">
        <ParchmentPlay view={view} name={world.name} onPlay={onPlay} onStop={onStop} />
      </Rise>
      <Rise start={start} step={3} className="mt-6 flex flex-wrap items-center justify-center gap-2.5">
        <ChoiceChip
          icon={<Box size={16} aria-hidden="true" />}
          label={world.instanceName}
          menuLabel="Worlds"
          disabled={view.kind === "busy" || running}
        >
          {(close) => (
            <>
              <MenuItem
                icon={<SquareArrowOutUpRight size={16} />}
                label="About this world"
                onSelect={() => {
                  close();
                  onOpen();
                }}
              />
              <span aria-hidden="true" className="mx-2 my-1 block border-t border-cream/8" />
              {worlds.slice(0, 8).map((candidate) => (
                <MenuItem
                  key={candidate.id}
                  icon={<Globe size={16} />}
                  label={candidate.name}
                  hint={candidate.instanceName}
                  checked={candidate.id === world.id}
                  onSelect={() => {
                    close();
                    onSelect(candidate);
                  }}
                />
              ))}
            </>
          )}
        </ChoiceChip>
        <HostingChip />
      </Rise>
    </>
  );
}

function InstanceHero({
  instance,
  instances,
  view,
  now,
  start,
  onSelect,
  onPlay,
  onStop,
}: {
  instance: Instance;
  instances: Instance[];
  view: LaunchView;
  now: number;
  start: number;
  onSelect: (instance: Instance) => void;
  onPlay: () => void;
  onStop: () => void;
}) {
  const running = view.kind === "running";
  return (
    <>
      <Rise start={start} step={0}>
        <Eyebrow>{running ? "Now playing" : "Start playing"}</Eyebrow>
      </Rise>
      <Rise start={start} step={1} className="w-full">
        <Headline id={instance.id}>{instance.name}</Headline>
        <Subline id={instance.id} parts={[instanceLabel(instance), instance.lastPlayed !== null && !running && `Played ${timeAgo(instance.lastPlayed, now)}`]} />
      </Rise>
      <Rise start={start} step={2} className="mt-8">
        <ParchmentPlay view={view} name={instance.name} onPlay={onPlay} onStop={onStop} />
      </Rise>
      <Rise start={start} step={3} className="mt-6 flex flex-wrap items-center justify-center gap-2.5">
        {instances.length > 1 && (
          <ChoiceChip icon={<Box size={16} aria-hidden="true" />} label="Instances" menuLabel="Instances" disabled={view.kind === "busy" || running}>
            {(close) =>
              instances.slice(0, 8).map((candidate) => (
                <MenuItem
                  key={candidate.id}
                  icon={<Box size={16} />}
                  label={candidate.name}
                  hint={instanceLabel(candidate)}
                  checked={candidate.id === instance.id}
                  onSelect={() => {
                    close();
                    onSelect(candidate);
                  }}
                />
              ))
            }
          </ChoiceChip>
        )}
        <HostingChip />
      </Rise>
    </>
  );
}

function WelcomeHero({ home, start, onImport, onNew }: { home: HomeSnapshot; start: number; onImport: () => void; onNew: () => void }) {
  return (
    <>
      <Rise start={start} step={0}>
        <Eyebrow>{home.account ? `Welcome, ${home.account.name}` : "Welcome to Wisp"}</Eyebrow>
      </Rise>
      <Rise start={start} step={1} className="w-full">
        <Headline id="welcome">Bring your stuff</Headline>
        <p className="mx-auto mt-2 max-w-[440px] text-[15px] leading-relaxed text-cream/75 [text-shadow:0_1px_14px_rgba(0,0,0,0.7)]">
          Your worlds, mods and settings from the launcher you used before, or start a new world. With cloud sync on, they're on every computer you play on.
        </p>
      </Rise>
      <Rise start={start} step={2} className="mt-8 flex flex-wrap items-center justify-center gap-4">
        <ParchmentButton cueGhost icon={<Download size={24} aria-hidden="true" />} onClick={onImport}>
          Bring it over
        </ParchmentButton>
      </Rise>
      <Rise start={start} step={3} className="mt-5">
        <button type="button" onClick={onNew} className={CHIP}>
          <Plus size={16} aria-hidden="true" />
          New world
        </button>
      </Rise>
    </>
  );
}

function HeroLoading() {
  return (
    <Loading label="Loading your worlds" className="flex w-full flex-col items-center">
      <Skeleton className="h-3 w-48 rounded-full" />
      <Skeleton className="mt-6 h-[clamp(52px,6.1vw,98px)] w-[78%] rounded-2xl" />
      <Skeleton className="mt-4 h-3.5 w-60 rounded-full" />
      <Skeleton className="mt-9 h-[clamp(74px,11vh,92px)] w-[clamp(280px,26vw,380px)] rounded-2xl" />
    </Loading>
  );
}

/** A chip that opens a short menu below it. */
function ChoiceChip({
  icon,
  label,
  menuLabel,
  disabled,
  children,
}: {
  icon: ReactNode;
  label: string;
  menuLabel: string;
  disabled?: boolean;
  children: (close: () => void) => ReactNode;
}) {
  const ref = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  return (
    <>
      <button
        ref={ref}
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={disabled}
        onClick={() => setOpen((value) => !value)}
        className={cn(CHIP, "pr-3 disabled:opacity-60 disabled:hover:border-cream/14", open && "border-cream/32 text-cream")}
      >
        {icon}
        <span className="max-w-[220px] truncate">{label}</span>
        <ChevronDown size={15} className={cn("text-cream/60 transition-transform duration-200", open && "rotate-180")} aria-hidden="true" />
      </button>
      <Popover open={open} anchorRef={ref} placement="bottom-start" onClose={() => setOpen(false)} label={menuLabel} className="w-[300px]">
        {children(() => setOpen(false))}
      </Popover>
    </>
  );
}

/** "Mira is hosting · Join": a friend's server you can hop into, when there is one. */
function HostingChip() {
  const { navigate } = useApp();
  const { social } = useSocial();
  const hosting = social?.enabled ? firstHosting(social.friends) : null;
  return (
    <AnimatePresence>
      {hosting && (
        <m.button
          type="button"
          initial={{ opacity: 0, scale: 0.94 }}
          animate={{ opacity: 1, scale: 1 }}
          exit={{ opacity: 0, scale: 0.94 }}
          transition={{ duration: 0.4, ease: easeOutExpo }}
          onClick={() => {
            requestFriendsView({ join: { code: hosting.friend.code, serverId: hosting.server.id } });
            navigate("friends");
          }}
          className={cn(CHIP, "group gap-2.5 pl-1.5 pr-1.5")}
          aria-label={`Join ${hosting.friend.name}'s server, ${hosting.server.name}`}
        >
          <FriendAvatar face={hosting.friend.profile.face} name={hosting.friend.name} size="sm" ring="border-ink-950" className="!size-7" />
          <span className="max-w-[220px] truncate">
            <span className="font-semibold text-cream">{hosting.friend.name}</span> is hosting
          </span>
          <span className="rounded-full bg-moss/20 px-3 py-1 text-[13px] font-bold text-moss-soft transition-colors group-hover:bg-moss group-hover:text-ink-900">Join</span>
        </m.button>
      )}
    </AnimatePresence>
  );
}

function firstHosting(friends: Friend[]): { friend: Friend; server: ServerCard } | null {
  for (const friend of friends) {
    const server = friend.hosting.find((card) => card.online) ?? friend.hosting[0];
    if (server) return { friend, server };
  }
  return null;
}

import { ArrowRight, Check, ChevronDown, CircleAlert, FolderOpen, Search } from "lucide-react";
import { AnimatePresence, m, useReducedMotion } from "motion/react";
import { useEffect, useState } from "react";
import type { FoundLauncher, FoundSetup } from "../../data/types";
import { cn } from "../../lib/cn";
import { formatBytes, loaderName, timeAgo } from "../../lib/format";
import { useApp } from "../../state/AppContext";
import {
  PARTS,
  addFolder,
  again,
  bringOver,
  holds,
  isWatched,
  leaveOut,
  look,
  pick,
  rename,
  setPart,
  setupsOf,
  stopBringing,
  totalSize,
  useLauncherImport,
  watch,
  type LauncherImport,
  type Part,
} from "../../state/launcherImport";
import { Ghost } from "../brand/Ghost";
import { InstanceAvatar } from "../instances/InstanceAvatar";
import { Button } from "../ui/Button";
import { ProgressBar } from "../ui/ProgressBar";
import "./launchers.css";

const PART_NAMES: Record<Part, string> = { worlds: "Worlds", mods: "Mods and configs", packs: "Resource packs and shaders", screenshots: "Screenshots", settings: "Game settings", servers: "Server list" };

const plural = (count: number, one: string) => `${count.toLocaleString()} ${one}${count === 1 ? "" : "s"}`;
const version = (setup: FoundSetup) => `${setup.gameVersion ?? "Latest"}${setup.loader === "vanilla" ? "" : ` ${loaderName(setup.loader)}`}`;

/**
 * Brings instances over from other launchers: every one on this computer hangs here as a plaque
 * with its own logo. It's in Settings, and opens from Home. The choices and the copying live in
 * state/launcherImport, so leaving this screen stops nothing.
 */
export function BringOver({ onDone, canOpen = true }: { onDone?: () => void; /** Finished instances get an Open button. */ canOpen?: boolean }) {
  const state = useLauncherImport();
  useEffect(() => void look(), []);
  useEffect(watch, []);
  return (
    <AnimatePresence mode="wait" initial={false}>
      <m.div key={state.progress ? "copying" : state.outcomes ? "done" : "choose"} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -6 }} transition={{ duration: 0.22, ease: [0.16, 1, 0.3, 1] }}>
        {state.progress ? <Copying state={state} /> : state.outcomes ? <Outcomes state={state} onDone={onDone} canOpen={canOpen} /> : <Choose state={state} />}
      </m.div>
    </AnimatePresence>
  );
}

function Choose({ state }: { state: LauncherImport }) {
  const { launchers, picked, parts, already } = state;
  const { notify, refreshHome } = useApp();
  if (launchers === null) return <Looking />;
  const setups = launchers.flatMap((launcher) => launcher.setups);
  const chosen = setups.filter((setup) => picked.has(setup.id) && holds(setup, parts));
  const size = totalSize(state);
  const shown = launchers.filter((launcher) => launcher.setups.some((setup) => picked.has(setup.id)));

  const start = async () => {
    const outcomes = await bringOver();
    const came = outcomes?.filter((outcome) => outcome.instance).length ?? 0;
    if (came === 0) return;
    void refreshHome();
    if (isWatched()) return;
    notify({ tone: "success", title: came === 1 ? "It's in Wisp now" : `${came} instances are in Wisp now`, body: "Your other launchers still have everything they had." });
  };

  return (
    <div className="flex flex-col gap-6">
      <div>
        {launchers.length === 0 && <p className="mb-4 text-sm leading-relaxed text-mute">Wisp didn't find another launcher on this computer. If you have one in a folder of its own, choose it.</p>}
        <div className="launcher-rail">
          <ul className="grid grid-cols-[repeat(auto-fill,minmax(148px,1fr))] gap-x-4 gap-y-7">
            {launchers.map((launcher, index) => (
              <Plaque key={launcher.id} launcher={launcher} index={index} state={state} />
            ))}
            <li className="launcher-hang">
              <button type="button" onClick={() => void addFolder()} className="launcher-plaque">
                <FolderOpen size={40} strokeWidth={1.6} aria-hidden="true" />
                <span className="text-[15px] font-bold">Choose a folder</span>
                <span className="launcher-note">Any launcher or game</span>
              </button>
            </li>
          </ul>
        </div>
      </div>

      {state.error && <Problem>{state.error}</Problem>}

      {setups.length > 0 && (
        <div className="flex flex-wrap items-center gap-x-5 gap-y-3 pb-1">
          <Button size="lg" icon={ArrowRight} disabled={chosen.length === 0} onClick={() => void start()}>
            {chosen.length === 0 ? "Choose what to bring" : `Bring over ${plural(chosen.length, "instance")}`}
          </Button>
          <p className="min-w-0 flex-1 text-[13px] leading-relaxed text-mute">
            {chosen.length > 0 && size !== null && size > 0 && <span className="font-semibold text-cream-300">{formatBytes(size)}. </span>}
            Everything is copied, so your other launchers stay as they are. Sign-ins don't come along.
          </p>
        </div>
      )}

      {setups.length > 0 && (
        <>
          <fieldset>
            <legend className="mb-2.5 text-[15px] font-semibold">What comes along</legend>
            <div className="flex flex-wrap gap-2">
              {PARTS.map((part) => (
                <button
                  key={part}
                  type="button"
                  aria-pressed={parts[part]}
                  onClick={() => setPart(part, !parts[part])}
                  className={cn("ui-chip inline-flex h-9 items-center gap-2 rounded-full border px-3.5 text-[13px] font-semibold transition-colors", parts[part] ? "border-cream/30 bg-cream/10 text-cream" : "border-cream/10 text-mute-2 hover:text-cream")}
                >
                  <span aria-hidden="true" className={cn("grid size-3.5 place-items-center transition-opacity", !parts[part] && "opacity-25")}>
                    {parts[part] ? <Check size={14} strokeWidth={3} /> : <span className="h-0.5 w-2.5 bg-current" />}
                  </span>
                  {PART_NAMES[part]}
                </button>
              ))}
            </div>
          </fieldset>

          <AnimatePresence initial={false}>
            {shown.map((launcher) => (
              <m.section key={launcher.id} aria-label={launcher.name} initial={{ opacity: 0, height: 0 }} animate={{ opacity: 1, height: "auto" }} exit={{ opacity: 0, height: 0 }} transition={{ duration: 0.28, ease: [0.16, 1, 0.3, 1] }} className="overflow-hidden">
                <h3 className="mb-2 text-[13px] font-semibold text-mute">{launcher.name}</h3>
                <ul className="flex flex-col gap-1.5">
                  {launcher.setups.map((setup) => (
                    <SetupRow key={setup.id} setup={setup} state={state} here={setup.id in already} />
                  ))}
                </ul>
              </m.section>
            ))}
          </AnimatePresence>
        </>
      )}
    </div>
  );
}

function Looking() {
  return (
    <div role="status" className="flex flex-col items-center gap-3 py-12 text-center">
      <Ghost size={54} floating />
      <p className="inline-flex items-center gap-2 text-sm text-mute">
        <Search size={15} aria-hidden="true" />
        Looking for other launchers on this computer
      </p>
    </div>
  );
}

function Plaque({ launcher, index, state }: { launcher: FoundLauncher; index: number; state: LauncherImport }) {
  const calm = useReducedMotion();
  const launchers = state.launchers ?? [];
  const setups = setupsOf(launchers, launcher);
  const ids = setups.map((setup) => setup.id);
  const on = ids.some((id) => state.picked.has(id));
  const worlds = setups.reduce((sum, setup) => sum + setup.worlds.length, 0);
  const twin = launcher.sameAs ? launchers.find((other) => other.id === launcher.sameAs) : null;
  const note = setups.length === 0 ? "Nothing in it yet" : twin ? `Same games as ${twin.name}` : ids.every((id) => id in state.already) ? "In Wisp already" : `${plural(setups.length, "instance")}, ${plural(worlds, "world")}`;
  return (
    <m.li
      className="launcher-hang"
      initial={calm ? false : { opacity: 0, rotate: index % 2 ? 5 : -5, y: -10 }}
      animate={{ opacity: 1, rotate: 0, y: 0 }}
      transition={{ type: "spring", stiffness: 170, damping: 11, delay: Math.min(index, 8) * 0.05 }}
    >
      <button type="button" aria-pressed={on} disabled={setups.length === 0} onClick={() => pick(ids, !on)} className="launcher-plaque">
        {launcher.icon ? (
          <img src={launcher.icon} alt="" draggable={false} className="size-14 object-contain" />
        ) : (
          <span aria-hidden="true" className="launcher-letter grid size-14 place-items-center font-display text-3xl font-extrabold">
            {launcher.name.charAt(0)}
          </span>
        )}
        <span className="launcher-name max-w-full truncate text-[15px] font-bold">{launcher.name}</span>
        <span className="launcher-note">{note}</span>
        <AnimatePresence>
          {on && (
            <m.span aria-hidden="true" className="launcher-seal" initial={calm ? false : { scale: 2, opacity: 0, rotate: -24 }} animate={{ scale: 1, opacity: 1, rotate: -8 }} exit={{ scale: 0.6, opacity: 0 }} transition={{ type: "spring", stiffness: 420, damping: 22 }}>
              <Check size={17} strokeWidth={3.4} />
            </m.span>
          )}
        </AnimatePresence>
      </button>
    </m.li>
  );
}

function SetupRow({ setup, state, here }: { setup: FoundSetup; state: LauncherImport; here: boolean }) {
  const [open, setOpen] = useState(false);
  const on = state.picked.has(setup.id);
  const name = state.names[setup.id] ?? setup.name;
  const left = state.leftOut[setup.id] ?? [];
  const what = [setup.worlds.length > 0 && plural(setup.worlds.length, "world"), setup.mods > 0 && plural(setup.mods, "mod"), setup.lastPlayed && `played ${timeAgo(setup.lastPlayed)}`].filter(Boolean).join(", ");
  return (
    <li className="ui-well rounded-2xl bg-cream/4 px-3 py-2">
      <div className="flex items-center gap-3">
        <input type="checkbox" aria-label={`Bring ${setup.name}`} checked={on} onChange={(event) => pick([setup.id], event.target.checked)} className="size-[18px] shrink-0 accent-ember" />
        <InstanceAvatar instance={{ name, loader: setup.loader, icon: setup.icon }} className={cn("size-9 text-base transition-opacity", !on && "opacity-50")} />
        <div className={cn("min-w-0 flex-1 transition-opacity", !on && "opacity-60")}>
          <p className="truncate text-sm font-semibold">{name}</p>
          <p className="truncate text-xs text-mute">
            {version(setup)}
            {what && `, ${what}`}
            {here && ". In Wisp already; ticking it makes a second copy"}
          </p>
        </div>
        <button
          type="button"
          aria-expanded={open}
          aria-label={`Change what comes from ${setup.name}`}
          onClick={() => setOpen(!open)}
          className="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-lg px-2.5 text-xs font-semibold text-mute transition-colors hover:bg-cream/8 hover:text-cream"
        >
          Change
          <ChevronDown size={14} aria-hidden="true" className={cn("transition-transform duration-200", open && "rotate-180")} />
        </button>
      </div>
      <AnimatePresence initial={false}>
        {open && (
          <m.div initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ duration: 0.24, ease: [0.16, 1, 0.3, 1] }} className="overflow-hidden">
            <div className="flex flex-col gap-3 pb-2 pl-[30px] pt-3">
              <label className="flex flex-wrap items-center gap-3 text-[13px] text-mute">
                Name in Wisp
                <input value={name} maxLength={80} spellCheck={false} onChange={(event) => rename(setup.id, event.target.value)} className="ui-field h-9 min-w-0 flex-1 rounded-xl border border-cream/12 bg-ink-900/50 px-3 text-sm text-cream outline-none focus:border-cream/35" />
              </label>
              {state.parts.worlds && setup.worlds.length > 0 && (
                <ul className="grid gap-x-4 gap-y-1.5 sm:grid-cols-2">
                  {setup.worlds.map((world) => (
                    <li key={world.folder}>
                      <label className="flex items-center gap-2.5 text-[13px]">
                        <input type="checkbox" checked={!left.includes(world.folder)} onChange={(event) => leaveOut(setup.id, world.folder, !event.target.checked)} className="size-4 shrink-0 accent-ember" />
                        <span className="min-w-0 flex-1 truncate">{world.name}</span>
                        {state.sizes[setup.id] && <span className="shrink-0 text-xs text-mute-2">{formatBytes(state.sizes[setup.id].worlds[world.folder] ?? 0)}</span>}
                      </label>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </m.div>
        )}
      </AnimatePresence>
    </li>
  );
}

function Copying({ state }: { state: LauncherImport }) {
  const progress = state.progress;
  if (!progress) return null;
  const launcher = state.launchers?.find((one) => one.setups.some((setup) => setup.id === progress.setup));
  const setup = launcher?.setups.find((one) => one.id === progress.setup);
  const part = progress.totalBytes > 0 ? progress.doneBytes / progress.totalBytes : 0;
  return (
    <div className="flex flex-col items-center gap-5 py-6 text-center">
      <AnimatePresence mode="popLayout" initial={false}>
        <m.div key={progress.setup} initial={{ opacity: 0, x: 26 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: -26 }} transition={{ type: "spring", stiffness: 260, damping: 26 }} className="flex flex-col items-center gap-3">
          <InstanceAvatar instance={{ name: setup?.name ?? "", loader: setup?.loader ?? "vanilla", icon: setup?.icon }} className="size-16 text-2xl" />
          <div>
            <p className="font-display text-lg font-bold">{(setup && state.names[setup.id]) || setup?.name}</p>
            <p className="mt-0.5 text-[13px] text-mute">
              {launcher && `From ${launcher.name}`}
              {progress.count > 1 && `, ${progress.index + 1} of ${progress.count}`}
            </p>
          </div>
        </m.div>
      </AnimatePresence>
      <div className="w-full max-w-md">
        <ProgressBar pixel label="Bringing your games over" value={(progress.index + part) / progress.count} />
        <p aria-hidden="true" className="mt-2 text-xs text-mute-2">
          {progress.totalBytes > 0 ? `${formatBytes(progress.doneBytes)} of ${formatBytes(progress.totalBytes)}` : "Getting ready"}
        </p>
      </div>
      <p className="max-w-sm text-[13px] leading-relaxed text-mute">You can leave this page: it carries on.</p>
      <Button variant="secondary" onClick={stopBringing}>
        Stop
      </Button>
    </div>
  );
}

function Outcomes({ state, onDone, canOpen }: { state: LauncherImport; onDone?: () => void; canOpen: boolean }) {
  const { openInstance } = useApp();
  const outcomes = state.outcomes ?? [];
  const came = outcomes.filter((outcome) => outcome.instance);
  const setups = (state.launchers ?? []).flatMap((launcher) => launcher.setups);
  return (
    <div className="flex flex-col gap-4">
      <p className="font-display text-xl font-bold">{came.length === 0 ? "Nothing came over" : came.length === 1 ? "It's in Wisp now" : `${came.length} instances are in Wisp now`}</p>
      <ul className="flex flex-col gap-1.5">
        {outcomes.map((outcome, index) => {
          const { instance } = outcome;
          const name = instance?.name ?? setups.find((setup) => setup.id === outcome.setup)?.name ?? "One instance";
          return (
            <m.li key={outcome.setup} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} transition={{ delay: Math.min(index, 10) * 0.04, duration: 0.3, ease: [0.16, 1, 0.3, 1] }} className="ui-well flex items-center gap-3 rounded-2xl bg-cream/4 px-3 py-2">
              <InstanceAvatar instance={instance ?? { name, loader: "vanilla", icon: null }} className={cn("size-10 text-lg", !instance && "opacity-50")} />
              <div className="min-w-0 flex-1">
                <p className="truncate text-sm font-semibold">{name}</p>
                <p className="text-xs leading-relaxed text-mute">
                  {instance && (outcome.worlds > 0 ? `${plural(outcome.worlds, "world")} came along. ` : "Ready to play. ")}
                  {outcome.problems.length > 0 && <span className="text-amber-soft">{outcome.problems.join(" ")}</span>}
                </p>
              </div>
              {instance && canOpen && (
                <Button
                  variant="secondary"
                  className="h-9 px-4 text-xs"
                  onClick={() => {
                    openInstance(instance.id);
                    onDone?.();
                  }}
                >
                  Open
                </Button>
              )}
            </m.li>
          );
        })}
      </ul>
      <div className="flex flex-wrap gap-3">
        {onDone && <Button onClick={onDone}>Done</Button>}
        <Button variant="secondary" onClick={again}>
          Bring more over
        </Button>
      </div>
    </div>
  );
}

function Problem({ children }: { children: string }) {
  return (
    <p role="alert" className="flex items-start gap-2.5 text-[13px] leading-relaxed text-amber-soft">
      <CircleAlert size={16} aria-hidden="true" className="mt-0.5 shrink-0" />
      {children}
    </p>
  );
}

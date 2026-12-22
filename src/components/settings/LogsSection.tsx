import { Check, ChevronRight, Copy, Download, FolderOpen, Pause, Play, ScrollText, Search, SlidersHorizontal, Trash2 } from "lucide-react";
import { Fragment, memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { clearAppLogs, exportAppLog, getAppLogDays, getAppLogUsage, onAppLog, openLogsFolder, queryAppLogs } from "../../data/api";
import type { AppLogDay, AppLogEntry, AppLogInstanceRef, AppLogLevel, AppLogLevelCounts, AppLogQuery, AppLogUsage, LogCategory, LogVerbosity } from "../../data/types";
import { cn } from "../../lib/cn";
import { formatBytes } from "../../lib/format";
import { useApp } from "../../state/AppContext";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { Panel } from "../ui/Page";
import { Select, type SelectOption } from "../ui/Select";
import { Skeleton } from "../ui/Skeleton";
import { Toggle } from "../ui/Toggle";
import { Choice, Divider, NumberField, Row, type SectionProps } from "./parts";

const PAGE_SIZE = 400;
/** The most lines kept on the page while it follows along. Older ones are a press away. */
const MOST_LIVE = 1200;

const TIER_ORDER: Record<LogVerbosity, number> = { quiet: 0, default: 1, detailed: 2, extreme: 3 };

const DETAIL: { value: LogVerbosity; label: string; note: string }[] = [
  { value: "quiet", label: "Problems", note: "Only what went wrong: errors, crashes and launches that failed." },
  { value: "default", label: "Main events", note: "What happened and what went wrong: launches, mods, worlds, servers and warnings." },
  { value: "detailed", label: "More", note: "Adds what Wisp does in the background: sync, connections, launch commands and the pages you open." },
  { value: "extreme", label: "Everything", note: "Adds every line Minecraft prints." },
];

const AREAS: Record<LogCategory, string> = {
  startup: "Startup",
  settings: "Settings",
  instances: "Instances",
  mods: "Mods",
  worlds: "Worlds",
  minecraft: "Minecraft",
  launch: "Launch",
  sync: "Sync",
  hosting: "Hosting",
  connections: "Connections",
  friends: "Friends",
  accounts: "Accounts",
  skins: "Skins",
  updates: "Updates",
  fixes: "Fixes",
  ui: "Window",
  system: "System",
};
const ALL_AREAS = Object.keys(AREAS) as LogCategory[];

const KINDS: { id: string; label: string; levels: AppLogLevel[]; dot: string }[] = [
  { id: "errors", label: "Errors", levels: ["fatal", "error"], dot: "bg-coral" },
  { id: "warnings", label: "Warnings", levels: ["warn"], dot: "bg-amber" },
  { id: "info", label: "Info", levels: ["info"], dot: "bg-cream-300" },
  { id: "debug", label: "Debug", levels: ["debug"], dot: "bg-sky" },
  { id: "trace", label: "Game output", levels: ["trace"], dot: "bg-mute-2" },
];

const LEVEL_DOT: Record<AppLogLevel, string> = { fatal: "bg-coral", error: "bg-coral", warn: "bg-amber", info: "bg-mute-2", debug: "bg-sky", trace: "bg-cream/15" };
const LEVEL_TEXT: Record<AppLogLevel, string> = { fatal: "text-coral", error: "text-coral", warn: "text-amber-soft", info: "text-cream-300", debug: "text-mute", trace: "text-mute" };
const LEVEL_WORD: Record<AppLogLevel, string> = { fatal: "Crash", error: "Error", warn: "Warning", info: "Info", debug: "Debug", trace: "Output" };

const NO_COUNTS: AppLogLevelCounts = { fatal: 0, error: 0, warn: 0, info: 0, debug: 0, trace: 0 };

/** Every day at once, and today, which goes on past midnight; any other day is its date. */
const ALL_DAYS = "all";
const TODAY = "today";

const dateKey = (at: number) => {
  const day = new Date(at);
  return `${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, "0")}-${String(day.getDate()).padStart(2, "0")}`;
};

const dayStart = (key: string, later = 0) => {
  const [year, month, day] = key.split("-").map(Number);
  return new Date(year, month - 1, day + later).getTime();
};

function dayName(key: string): string {
  const today = dateKey(Date.now());
  if (key === today) return "Today";
  if (dayStart(key, 1) === dayStart(today)) return "Yesterday";
  return new Date(dayStart(key)).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short", year: key.slice(0, 4) === today.slice(0, 4) ? undefined : "numeric" });
}

function rangeOf(day: string): { startMs: number | null; endMs: number | null } {
  if (day === ALL_DAYS) return { startMs: null, endMs: null };
  if (day === TODAY) return { startMs: dayStart(dateKey(Date.now())), endMs: null };
  return { startMs: dayStart(day), endMs: dayStart(day, 1) };
}

const clock = (at: number) => new Date(at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
const failure = (error: unknown) => (error instanceof Error ? error.message : String(error));
const plural = (count: number, one: string, many = `${one}s`) => `${count.toLocaleString()} ${count === 1 ? one : many}`;

/** Whether a new entry belongs in what's shown, kinds and routine checks aside. */
function inScope(entry: AppLogEntry, query: AppLogQuery): boolean {
  if (query.startMs != null && entry.at < query.startMs) return false;
  if (query.endMs != null && entry.at >= query.endMs) return false;
  if (TIER_ORDER[entry.tier] > TIER_ORDER[query.verbosity]) return false;
  if (query.categories?.length && !query.categories.includes(entry.category)) return false;
  if (query.instanceId && entry.instanceId !== query.instanceId) return false;
  const needle = query.search?.trim().toLowerCase();
  return !needle || `${entry.summary}\n${entry.detail ?? ""}\n${entry.source}\n${entry.category}\n${entry.instanceName ?? ""}\n${entry.world ?? ""}`.toLowerCase().includes(needle);
}

function asText(entry: AppLogEntry): string {
  const tags = [entry.category, entry.instanceName, entry.world && `world:${entry.world}`].filter(Boolean).map((tag) => `[${tag}]`);
  const head = `${new Date(entry.at).toISOString()} ${entry.level.toUpperCase().padEnd(5)} ${tags.join(" ")} ${entry.summary}`;
  return entry.detail ? `${head}\n    ${entry.detail.replace(/\n/g, "\n    ")}` : head;
}

/** The game's own time and thread in front of its lines: the row says when, and the details have it all. */
const GAME_PREFIX = /^\[[^\]]*\d\d:\d\d:\d\d[^\]]*\](?: \[[^\]]*\])*(?: \([^)]*\))?:? */;

const LogRow = memo(function LogRow({ entry, open, onToggle, showInstance }: { entry: AppLogEntry; open: boolean; onToggle: (id: string) => void; showInstance: boolean }) {
  const fromGame = entry.source === "minecraft::output";
  const said = (fromGame && entry.summary.replace(GAME_PREFIX, "")) || entry.summary;
  const more = Boolean(entry.detail) || said !== entry.summary || (entry.data != null && !fromGame);
  const where = [showInstance ? entry.instanceName : null, entry.world && !entry.summary.includes(entry.world) ? entry.world : null].filter(Boolean).join(" · ");
  const line = (
    <>
      <span aria-hidden="true" className={cn("mt-[7px] size-1.5 rounded-full", LEVEL_DOT[entry.level])} />
      <time dateTime={new Date(entry.at).toISOString()} className="whitespace-nowrap tabular-nums text-mute-2">
        {clock(entry.at)}
      </time>
      <span className="hidden truncate font-semibold text-mute @lg:block">{AREAS[entry.category]}</span>
      <span className={cn("min-w-0 break-words", LEVEL_TEXT[entry.level], fromGame && "font-mono text-[12px]")}>
        <span className="sr-only">{LEVEL_WORD[entry.level]}: </span>
        {said}
        <span className="ml-2 font-sans text-[12px] font-semibold text-mute @lg:hidden">{AREAS[entry.category]}</span>
        {where && <span className="ml-2 inline-block max-w-full truncate align-bottom font-sans text-[12px] text-mute-2">{where}</span>}
      </span>
      {more ? <ChevronRight size={13} aria-hidden="true" className={cn("mt-[3px] text-mute-2 transition-transform duration-200", open && "rotate-90")} /> : <span />}
    </>
  );
  // In a small window the area goes after the message, which gets its room.
  const grid = "grid w-full grid-cols-[6px_auto_minmax(0,1fr)_14px] @lg:grid-cols-[6px_auto_84px_minmax(0,1fr)_14px] items-start gap-x-3 rounded-lg px-2 py-1 text-left";
  return (
    // Lines out of sight cost nothing to lay out.
    <li className="[contain-intrinsic-size:auto_28px] [content-visibility:auto]">
      {more ? (
        <button type="button" aria-expanded={open} onClick={() => onToggle(entry.id)} className={cn(grid, "transition-colors hover:bg-cream/5")}>
          {line}
        </button>
      ) : (
        <div className={grid}>{line}</div>
      )}
      {open && more && (
        <div className="mb-2 ml-6 mr-2 flex flex-col gap-2 rounded-lg bg-cream/[0.04] p-3 text-[12px] text-cream-300">
          {(entry.detail || said !== entry.summary) && <pre className="whitespace-pre-wrap font-mono leading-relaxed [overflow-wrap:anywhere]">{entry.detail || entry.summary}</pre>}
          {entry.data != null && !fromGame && <pre className="whitespace-pre-wrap font-mono text-mute [overflow-wrap:anywhere]">{JSON.stringify(entry.data, null, 2)}</pre>}
          <p className="text-mute-2">
            {LEVEL_WORD[entry.level]} from {entry.source}
          </p>
        </div>
      )}
    </li>
  );
});

function FilterChip({ on, onClick, children }: { on: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <button
      type="button"
      aria-pressed={on}
      onClick={onClick}
      className={cn(
        "flex h-8 items-center gap-1.5 rounded-full border px-3 text-[12.5px] font-bold transition-colors duration-200",
        on ? "ui-chip-on border-cream bg-cream text-ink-900" : "ui-chip lit border-cream/12 text-cream-300 hover:border-cream/30 hover:text-cream",
      )}
    >
      {children}
    </button>
  );
}

const without = <T,>(list: T[], item: T) => (list.includes(item) ? list.filter((other) => other !== item) : [...list, item]);

export function LogsSection({ settings, update }: SectionProps) {
  const { notify } = useApp();
  const prefs = settings.logs;
  const { verbosity, hideNoise } = prefs;
  const setPrefs = (patch: Partial<typeof prefs>) => update((current) => ({ logs: { ...current.logs, ...patch } }));

  const [day, setDay] = useState(TODAY);
  const [kinds, setKinds] = useState<string[]>([]);
  const [areas, setAreas] = useState<LogCategory[]>([]);
  const [instance, setInstance] = useState("");
  const [typed, setTyped] = useState("");
  const [search, setSearch] = useState("");
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [live, setLive] = useState(true);

  const [days, setDays] = useState<AppLogDay[]>([]);
  const [usage, setUsage] = useState<AppLogUsage | null>(null);
  const [entries, setEntries] = useState<AppLogEntry[] | null>(null);
  const [hasMore, setHasMore] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [hiddenNoise, setHiddenNoise] = useState(0);
  const [counts, setCounts] = useState(NO_COUNTS);
  const [instances, setInstances] = useState<AppLogInstanceRef[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const [copied, setCopied] = useState(false);
  const [clearing, setClearing] = useState<"day" | "all" | null>(null);
  const [again, setAgain] = useState(0);

  const scroller = useRef<HTMLDivElement>(null);
  /** Whether the list is at its end, and moves along as lines arrive. */
  const following = useRef(true);
  /** How far from the end the list was before earlier lines went in above. */
  const keepFromEnd = useRef<number | null>(null);

  useEffect(() => {
    const id = window.setTimeout(() => setSearch(typed.trim()), 200);
    return () => window.clearTimeout(id);
  }, [typed]);

  const query = useMemo<AppLogQuery>(
    () => ({
      ...rangeOf(day),
      verbosity,
      levels: KINDS.filter((kind) => kinds.includes(kind.id)).flatMap((kind) => kind.levels),
      categories: areas,
      instanceId: instance || null,
      hideNoise,
      search: search || null,
      limit: PAGE_SIZE,
    }),
    [day, verbosity, kinds, areas, instance, hideNoise, search],
  );
  const asked = useRef(query);
  asked.current = query;

  useEffect(() => {
    let current = true;
    getAppLogDays(-new Date().getTimezoneOffset()).then(
      (list) => current && setDays(list),
      () => {},
    );
    getAppLogUsage().then(
      (used) => current && setUsage(used),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [again]);

  // New lines as they happen. Listening starts before the page is asked for, so none fall between.
  useEffect(() => {
    if (!live) return;
    return onAppLog((batch) => {
      const query = asked.current;
      const scoped = batch.filter((entry) => inScope(entry, query));
      const heard = query.hideNoise ? scoped.filter((entry) => !entry.noise) : scoped;
      if (scoped.length > heard.length) setHiddenNoise((count) => count + scoped.length - heard.length);
      if (heard.length === 0) return;
      setCounts((before) => {
        const next = { ...before };
        for (const entry of heard) next[entry.level] += 1;
        return next;
      });
      const shown = query.levels?.length ? heard.filter((entry) => query.levels?.includes(entry.level)) : heard;
      if (shown.length === 0) return;
      setEntries((before) => {
        if (!before) return before;
        const last = before.at(-1)?.id ?? "";
        const next = [...before, ...shown.filter((entry) => entry.id > last)];
        // Someone reading further up keeps every line they have.
        if (next.length <= MOST_LIVE || !following.current) return next;
        setHasMore(true);
        return next.slice(-MOST_LIVE);
      });
    });
  }, [live]);

  useEffect(() => {
    let current = true;
    queryAppLogs(query).then(
      (page) => {
        if (!current) return;
        following.current = true;
        setError(null);
        setEntries(page.entries);
        setHasMore(page.hasMore);
        setHiddenNoise(page.hiddenNoise);
        setCounts(page.counts);
        // Kept while one is picked, so the choice stays in its own list.
        setInstances((before) => [...page.instances, ...before.filter((item) => item.id === query.instanceId && !page.instances.some((found) => found.id === item.id))]);
      },
      (reason: unknown) => {
        if (current) setError(failure(reason));
      },
    );
    return () => {
      current = false;
    };
  }, [query, again]);

  useLayoutEffect(() => {
    const list = scroller.current;
    if (!list) return;
    if (keepFromEnd.current !== null) {
      list.scrollTop = list.scrollHeight - keepFromEnd.current;
      keepFromEnd.current = null;
    } else if (following.current) {
      list.scrollTop = list.scrollHeight;
      // Lines get their real height as they come into view, which moves the end.
      const frame = requestAnimationFrame(() => {
        if (following.current) list.scrollTop = list.scrollHeight;
      });
      return () => cancelAnimationFrame(frame);
    }
  }, [entries]);

  const loadEarlier = async () => {
    const first = entries?.[0];
    if (!first || loadingMore) return;
    setLoadingMore(true);
    try {
      const page = await queryAppLogs({ ...query, beforeId: first.id });
      // The filters may have changed meanwhile: these lines belong to the old ones.
      if (asked.current !== query) return;
      following.current = false;
      const list = scroller.current;
      if (list) keepFromEnd.current = list.scrollHeight - list.scrollTop;
      setEntries((before) => [...page.entries.filter((entry) => !before?.[0] || entry.id < before[0].id), ...(before ?? [])]);
      setHasMore(page.hasMore);
    } catch (reason) {
      notify({ tone: "info", title: "Couldn't load earlier lines", body: failure(reason) });
    } finally {
      setLoadingMore(false);
    }
  };

  const toggleOpen = useCallback((id: string) => {
    following.current = false;
    setOpen((before) => {
      const next = new Set(before);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  }, []);

  const filtered = kinds.length > 0 || areas.length > 0 || instance !== "" || search !== "";
  const reset = () => {
    setKinds([]);
    setAreas([]);
    setInstance("");
    setTyped("");
    setSearch("");
  };

  const copy = async () => {
    try {
      await navigator.clipboard.writeText((entries ?? []).map(asText).join("\n"));
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      notify({ tone: "info", title: "Couldn't copy the log" });
    }
  };

  const save = async (format: "txt" | "jsonl") => {
    try {
      const path = await exportAppLog(query, format, `wisp-log-${day === TODAY ? dateKey(Date.now()) : day}`);
      if (path) notify({ tone: "success", title: "Log saved", body: path });
    } catch (reason) {
      notify({ tone: "info", title: "Couldn't save the log", body: failure(reason) });
    }
  };

  const clear = async () => {
    const what = clearing;
    setClearing(null);
    try {
      const range = what === "day" ? rangeOf(day) : { startMs: null, endMs: null };
      const freed = await clearAppLogs(range.startMs, range.endMs);
      if (what === "all") setDay(TODAY);
      setAgain((count) => count + 1);
      notify({ tone: "success", title: "Logs deleted", body: `${formatBytes(freed)} freed.` });
    } catch (reason) {
      notify({ tone: "info", title: "Couldn't delete the logs", body: failure(reason) });
    }
  };

  const today = dateKey(Date.now());
  const dayOptions: SelectOption<string>[] = [
    { value: TODAY, label: "Today" },
    ...days
      .filter((item) => item.date !== today)
      .map((item) => ({ value: item.date, label: dayName(item.date), note: item.errorCount > 0 ? plural(item.errorCount, "error") : undefined })),
    { value: ALL_DAYS, label: "All days" },
  ];
  const thisDay = day === TODAY ? "today" : dayName(day);
  const count = (levels: AppLogLevel[]) => levels.reduce((sum, level) => sum + counts[level], 0);
  const kindChip = (kind: (typeof KINDS)[number]) => (
    <FilterChip key={kind.id} on={kinds.includes(kind.id)} onClick={() => setKinds((list) => without(list, kind.id))}>
      <span aria-hidden="true" className={cn("size-1.5 rounded-full", kind.dot)} />
      {kind.label}
      <span className="tabular-nums opacity-60">{count(kind.levels).toLocaleString()}</span>
    </FilterChip>
  );
  const smallButton = "flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[12.5px] font-semibold text-cream-300 transition-colors hover:bg-cream/8 hover:text-cream disabled:pointer-events-none disabled:opacity-40";

  return (
    <>
      <Panel
        title="Logs"
        icon={<ScrollText size={19} aria-hidden="true" />}
        description="What Wisp and Minecraft did, and when. Sign-in tokens, keys and what players say in chat are left out before anything is saved."
      >
        <Row label="How much to show" description={DETAIL.find((option) => option.value === verbosity)?.note} stacked>
          <Choice label="How much to show" value={verbosity} options={DETAIL} onChange={(next) => setPrefs({ verbosity: next })} />
        </Row>
        <Divider />

        <div className="flex flex-wrap items-center gap-2 pt-4">
          <Select label="Day" value={day} options={dayOptions} onChange={setDay} searchable={dayOptions.length > 10} />
          {instances.length > 0 && (
            <Select
              label="Instance"
              value={instance}
              options={[{ value: "", label: "Every instance" }, ...instances.map((item) => ({ value: item.id, label: item.name }))]}
              onChange={setInstance}
              searchable={instances.length > 8}
            />
          )}
          <label className="ui-field flex h-10 min-w-[180px] flex-1 items-center gap-2 rounded-full border border-cream/12 bg-ink-900/50 px-3.5 focus-within:border-cream/35">
            <Search size={14} className="shrink-0 text-mute" aria-hidden="true" />
            <span className="sr-only">Search the log</span>
            <input value={typed} onChange={(event) => setTyped(event.target.value)} placeholder="Search the log" spellCheck={false} className="min-w-0 flex-1 bg-transparent text-[13.5px] text-cream outline-none placeholder:text-mute-2" />
          </label>
        </div>

        <div className="flex flex-wrap items-center gap-2 pt-3">
          {KINDS.slice(0, 2).map(kindChip)}
          <button
            type="button"
            aria-expanded={filtersOpen}
            onClick={() => setFiltersOpen((shown) => !shown)}
            className={smallButton}
          >
            <SlidersHorizontal size={13} aria-hidden="true" />
            {filtersOpen ? "Fewer filters" : "More filters"}
            {!filtersOpen && (areas.length > 0 || kinds.some((kind) => kind !== "errors" && kind !== "warnings")) && <span className="size-1.5 rounded-full bg-ember" aria-hidden="true" />}
          </button>
          {filtered && (
            <button type="button" onClick={reset} className={smallButton}>
              Show all
            </button>
          )}
          <button
            type="button"
            aria-pressed={live}
            onClick={() => {
              // What happened while it was paused is fetched on the way back.
              if (!live) setAgain((count) => count + 1);
              setLive(!live);
            }}
            className={cn(smallButton, "ml-auto", live && "text-moss-soft hover:text-moss-soft")}
          >
            {live ? <Pause size={13} aria-hidden="true" /> : <Play size={13} aria-hidden="true" />}
            {live ? "Following" : "Paused"}
          </button>
        </div>

        {filtersOpen && (
          <div className="ui-well mt-3 flex flex-col gap-3 rounded-xl border border-cream/7 bg-ink-900/45 p-3.5">
            <div role="group" aria-label="Kinds" className="flex flex-wrap gap-1.5">
              {KINDS.slice(2).map(kindChip)}
            </div>
            <div role="group" aria-label="Areas" className="flex flex-wrap gap-1.5">
              {ALL_AREAS.map((area) => (
                <FilterChip key={area} on={areas.includes(area)} onClick={() => setAreas((list) => without(list, area))}>
                  {AREAS[area]}
                </FilterChip>
              ))}
            </div>
            <Divider />
            <Toggle
              label="Leave out routine checks"
              description="Looking for updates and finding none, telling friends you're online, checking on servers."
              checked={hideNoise}
              onChange={(next) => setPrefs({ hideNoise: next })}
            />
          </div>
        )}

        {error ? (
          <p role="alert" className="mt-3 rounded-xl bg-coral/10 p-3 text-[13px] text-coral">
            Couldn't read the log: {error}
          </p>
        ) : entries === null ? (
          <Skeleton className="mt-3 h-[440px] w-full rounded-xl" />
        ) : (
          <div
            ref={scroller}
            role="log"
            aria-live="off"
            aria-label="Log"
            tabIndex={0}
            onScroll={(event) => {
              const list = event.currentTarget;
              following.current = list.scrollHeight - list.scrollTop - list.clientHeight < 40;
            }}
            className="ui-well @container mt-3 h-[min(56vh,560px)] min-h-[300px] overflow-y-auto overscroll-contain rounded-xl border border-cream/7 bg-ink-900/60 p-2 text-[13px] leading-[1.6] outline-none focus-visible:border-cream/35"
          >
            {hasMore && (
              <div className="flex justify-center py-1.5">
                <button type="button" disabled={loadingMore} onClick={() => void loadEarlier()} className={smallButton}>
                  {loadingMore ? "Loading…" : "Load earlier lines"}
                </button>
              </div>
            )}
            {entries.length === 0 ? (
              <div className="flex h-full flex-col items-center justify-center gap-3 px-4 text-center text-[13.5px] text-mute">
                <p>{filtered ? "Nothing in the log matches that." : verbosity === "quiet" ? `No problems ${day === TODAY ? "today" : "here"}.` : `Nothing in the log ${day === TODAY ? "yet today" : "here"}.`}</p>
                {filtered && (
                  <Button variant="secondary" onClick={reset}>
                    Show all
                  </Button>
                )}
              </div>
            ) : (
              <ul className="flex flex-col">
                {entries.map((entry, index) => {
                  const date = day === ALL_DAYS ? dateKey(entry.at) : null;
                  const newDay = date !== null && (index === 0 || dateKey(entries[index - 1].at) !== date);
                  return (
                    <Fragment key={entry.id}>
                      {newDay && (
                        <li className="px-2 pb-1 pt-3 text-[12px] font-bold text-mute">
                          {dayName(date)}
                        </li>
                      )}
                      <LogRow entry={entry} open={open.has(entry.id)} onToggle={toggleOpen} showInstance={instance === "" && instances.length > 1} />
                    </Fragment>
                  );
                })}
              </ul>
            )}
          </div>
        )}

        <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 pt-2 text-[12.5px] text-mute-2">
          <span className="tabular-nums">
            {plural(entries?.length ?? 0, "line")} shown
            {hideNoise && hiddenNoise > 0 && `, ${plural(hiddenNoise, "routine check")} left out`}
          </span>
          <div className="-mr-2 flex flex-wrap items-center">
            <button type="button" onClick={() => void copy()} disabled={!entries?.length} className={smallButton}>
              {copied ? <Check size={13} className="text-moss-soft" aria-hidden="true" /> : <Copy size={13} aria-hidden="true" />}
              {copied ? "Copied" : "Copy"}
            </button>
            <button type="button" onClick={() => void save("txt")} disabled={!entries?.length} className={smallButton}>
              <Download size={13} aria-hidden="true" />
              Save as text
            </button>
            <button type="button" onClick={() => void save("jsonl")} disabled={!entries?.length} className={smallButton}>
              <Download size={13} aria-hidden="true" />
              Save as JSON
            </button>
          </div>
        </div>
      </Panel>

      <Panel
        title="Keeping logs"
        description={usage && usage.bytes > 0 ? `${formatBytes(usage.bytes)} from ${plural(usage.days, "day")}. The oldest go first when there's too much.` : "The oldest go first when there's too much."}
      >
        <Row label="Keep them for">
          <NumberField label="Days to keep logs" value={prefs.retentionDays} min={1} max={365} suffix="days" onCommit={(retentionDays) => setPrefs({ retentionDays })} />
        </Row>
        <Divider />
        <Row label="Use at most">
          <NumberField label="Most space for logs" value={prefs.maxTotalMb} min={10} max={1024} suffix="MB" onCommit={(maxTotalMb) => setPrefs({ maxTotalMb })} />
        </Row>
        <Divider />
        <div className="flex flex-wrap gap-2 pt-4">
          <Button variant="secondary" icon={FolderOpen} onClick={() => void openLogsFolder().catch((reason: unknown) => notify({ tone: "info", title: "Couldn't open the folder", body: failure(reason) }))}>
            Open folder
          </Button>
          {day !== ALL_DAYS && (
            <Button variant="secondary" icon={Trash2} onClick={() => setClearing("day")} disabled={!days.some((item) => item.date === (day === TODAY ? today : day))}>
              Delete {thisDay}
            </Button>
          )}
          <Button variant="secondary" icon={Trash2} onClick={() => setClearing("all")} disabled={!usage || usage.bytes === 0}>
            Delete all
          </Button>
        </div>
      </Panel>

      <Dialog
        open={clearing !== null}
        onClose={() => setClearing(null)}
        title={clearing === "day" ? `Delete the log for ${thisDay}?` : "Delete all logs?"}
        description="This can't be undone. Your instances, worlds, journal and crash reports stay."
        footer={
          <>
            <Button variant="secondary" onClick={() => setClearing(null)}>
              Keep
            </Button>
            <Button onClick={() => void clear()}>Delete</Button>
          </>
        }
      >
        {null}
      </Dialog>
    </>
  );
}

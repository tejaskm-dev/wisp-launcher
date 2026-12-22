import {
  Calendar,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  Download,
  Filter,
  FolderOpen,
  Pause,
  Play,
  RefreshCw,
  ScrollText,
  Search,
  SlidersHorizontal,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  clearAppLogs,
  exportAppLog,
  getAppLogDays,
  getAppLogUsage,
  onAppLog,
  openLogsFolder,
  queryAppLogs,
} from "../../data/api";
import type {
  AppLogDay,
  AppLogEntry,
  AppLogInstanceRef,
  AppLogLevel,
  AppLogLevelCounts,
  AppLogQuery,
  LogCategory,
  LogVerbosity,
} from "../../data/types";
import { cn } from "../../lib/cn";
import { formatBytes } from "../../lib/format";
import { useApp } from "../../state/AppContext";
import { Sparkle } from "../brand/Sparkle";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { Panel } from "../ui/Page";
import { Skeleton } from "../ui/Skeleton";
import { Toggle } from "../ui/Toggle";
import { Choice, Divider, Note, NumberField, Row, type SectionProps } from "./parts";

const PAGE_SIZE = 400;
const LIVE_CAP = 2000;

const TIER_ORDER: Record<LogVerbosity, number> = {
  quiet: 0,
  default: 1,
  detailed: 2,
  extreme: 3,
};

const VERBOSITY_OPTIONS: { value: LogVerbosity; label: string }[] = [
  { value: "quiet", label: "Quiet" },
  { value: "default", label: "Default" },
  { value: "detailed", label: "Detailed" },
  { value: "extreme", label: "Extreme" },
];

const VERBOSITY_NOTES: Record<LogVerbosity, string> = {
  quiet: "Only errors, crashes, panics, and failed launches.",
  default: "Startup milestones, settings, mods turning on or off, worlds opening or closing, server joins, warnings, and errors.",
  detailed: "Adds background services, sync phases, launch commands, notifications, UI navigation, and connection details.",
  extreme: "Shows every single raw Minecraft stdout/stderr line and internal debug trace.",
};

const CATEGORY_LABELS: Record<LogCategory, string> = {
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
  ui: "UI",
  system: "System",
};

const ALL_CATEGORIES = Object.keys(CATEGORY_LABELS) as LogCategory[];

const LEVEL_GROUPS: { id: string; label: string; levels: AppLogLevel[]; tone: string }[] = [
  { id: "errors", label: "Errors", levels: ["fatal", "error"], tone: "text-coral" },
  { id: "warn", label: "Warn", levels: ["warn"], tone: "text-amber-soft" },
  { id: "info", label: "Info", levels: ["info"], tone: "text-cream-300" },
  { id: "debug", label: "Debug", levels: ["debug"], tone: "text-sky" },
  { id: "trace", label: "Trace", levels: ["trace"], tone: "text-mute" },
];

const LEVEL_STYLE: Record<AppLogLevel, string> = {
  fatal: "text-coral font-bold",
  error: "text-coral",
  warn: "text-amber-soft",
  info: "text-cream-300",
  debug: "text-sky",
  trace: "text-mute",
};

const LEVEL_BADGE: Record<AppLogLevel, string> = {
  fatal: "bg-coral/20 text-coral",
  error: "bg-coral/15 text-coral",
  warn: "bg-amber/15 text-amber-soft",
  info: "bg-cream/8 text-cream-300",
  debug: "bg-sky/15 text-sky",
  trace: "bg-cream/5 text-mute",
};

const ZERO_COUNTS: AppLogLevelCounts = { fatal: 0, error: 0, warn: 0, info: 0, debug: 0, trace: 0 };

function utcOffsetMinutes(): number {
  return -new Date().getTimezoneOffset();
}

function localDateKey(ms: number): string {
  const d = new Date(ms);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

function localDayRange(dateStr: string): { startMs: number; endMs: number } {
  const [y, m, d] = dateStr.split("-").map(Number);
  return {
    startMs: new Date(y, m - 1, d, 0, 0, 0, 0).getTime(),
    endMs: new Date(y, m - 1, d + 1, 0, 0, 0, 0).getTime(),
  };
}

function formatDayLabel(dateStr: string): string {
  const today = localDateKey(Date.now());
  const yesterday = localDateKey(Date.now() - 86_400_000);
  if (dateStr === today) return "Today";
  if (dateStr === yesterday) return "Yesterday";
  const [y, m, d] = dateStr.split("-").map(Number);
  return new Date(y, m - 1, d).toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
}

function formatClock(ms: number, showDate: boolean): string {
  const d = new Date(ms);
  const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  if (!showDate) return time;
  const date = d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
  return `${date} ${time}`;
}

const failure = (error: unknown) => (error instanceof Error ? error.message : String(error));

function matchesLiveEntry(entry: AppLogEntry, query: AppLogQuery): boolean {
  if (query.startMs != null && entry.at < query.startMs) return false;
  if (query.endMs != null && entry.at >= query.endMs) return false;
  if (TIER_ORDER[entry.tier] > TIER_ORDER[query.verbosity]) return false;
  if (query.levels?.length && !query.levels.includes(entry.level)) return false;
  if (query.categories?.length && !query.categories.includes(entry.category)) return false;
  if (query.instanceId && entry.instanceId !== query.instanceId) return false;
  if (query.hideNoise && entry.noise) return false;
  const needle = query.search?.trim().toLowerCase();
  if (needle) {
    const hay = `${entry.summary} ${entry.detail ?? ""} ${entry.source} ${entry.category} ${entry.instanceName ?? ""} ${entry.world ?? ""}`.toLowerCase();
    if (!hay.includes(needle)) return false;
  }
  return true;
}

export function LogsSection({ settings, update }: SectionProps) {
  const { notify } = useApp();
  const prefs = settings.logs;
  const setPrefs = (patch: Partial<typeof prefs>) => update((current) => ({ logs: { ...current.logs, ...patch } }));

  // Filters (initialized from saved defaults, tweakable on the fly while browsing).
  const [verbosity, setVerbosity] = useState<LogVerbosity>(prefs.verbosity);
  const [hideNoise, setHideNoise] = useState<boolean>(prefs.hideNoise);
  const [selectedDay, setSelectedDay] = useState<string | null>(null);
  const [selectedLevelGroups, setSelectedLevelGroups] = useState<string[]>([]);
  const [selectedCategories, setSelectedCategories] = useState<LogCategory[]>([]);
  const [selectedInstance, setSelectedInstance] = useState<string>("");
  const [searchDraft, setSearchDraft] = useState("");
  const [search, setSearch] = useState("");
  const [showFilters, setShowFilters] = useState(false);
  const [live, setLive] = useState(true);

  // Data state.
  const [days, setDays] = useState<AppLogDay[] | null>(null);
  const [usage, setUsage] = useState<{ bytes: number; files: number; days: number } | null>(null);
  const [entries, setEntries] = useState<AppLogEntry[] | null>(null);
  const [hasMore, setHasMore] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [hiddenNoise, setHiddenNoise] = useState(0);
  const [counts, setCounts] = useState<AppLogLevelCounts>(ZERO_COUNTS);
  const [instances, setInstances] = useState<AppLogInstanceRef[]>([]);
  const [oldest, setOldest] = useState<{ at: number; id: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [copied, setCopied] = useState(false);
  const [confirmClear, setConfirmClear] = useState<"day" | "all" | null>(null);
  const [refreshTick, setRefreshTick] = useState(0);

  const scroller = useRef<HTMLDivElement>(null);
  const following = useRef(true);

  // Debounce search so typing stays snappy against large days.
  useEffect(() => {
    const id = window.setTimeout(() => setSearch(searchDraft), 180);
    return () => window.clearTimeout(id);
  }, [searchDraft]);

  const activeLevels = useMemo<AppLogLevel[]>(() => {
    if (selectedLevelGroups.length === 0) return [];
    return LEVEL_GROUPS.filter((g) => selectedLevelGroups.includes(g.id)).flatMap((g) => g.levels);
  }, [selectedLevelGroups]);

  const dayRange = useMemo(() => (selectedDay ? localDayRange(selectedDay) : null), [selectedDay]);

  const query = useMemo<AppLogQuery>(
    () => ({
      startMs: dayRange?.startMs ?? null,
      endMs: dayRange?.endMs ?? null,
      verbosity,
      levels: activeLevels,
      categories: selectedCategories,
      instanceId: selectedInstance || null,
      hideNoise,
      search: search.trim() || null,
      limit: PAGE_SIZE,
    }),
    [dayRange, verbosity, activeLevels, selectedCategories, selectedInstance, hideNoise, search],
  );

  const queryRef = useRef(query);
  queryRef.current = query;

  // Load days & disk usage.
  const refreshMeta = useCallback(() => {
    void getAppLogDays(utcOffsetMinutes()).then(
      (list) => setDays(list),
      () => setDays([]),
    );
    void getAppLogUsage().then(
      (info) => setUsage(info),
      () => {},
    );
  }, []);

  useEffect(() => {
    refreshMeta();
  }, [refreshMeta, refreshTick]);

  // Query entries whenever filters change.
  useEffect(() => {
    let active = true;
    setError(null);
    queryAppLogs(query).then(
      (page) => {
        if (!active) return;
        setEntries(page.entries);
        setHasMore(page.hasMore);
        setHiddenNoise(page.hiddenNoise);
        setCounts(page.counts);
        setInstances(page.instances);
        setOldest(page.oldestAt != null && page.oldestId != null ? { at: page.oldestAt, id: page.oldestId } : null);
        following.current = true;
      },
      (err: unknown) => {
        if (!active) return;
        setError(failure(err));
        setEntries([]);
      },
    );
    return () => {
      active = false;
    };
  }, [query, refreshTick]);

  // Live tail subscription.
  useEffect(() => {
    if (!live) return;
    return onAppLog((batch) => {
      const current = queryRef.current;
      const incoming = batch.filter((entry) => matchesLiveEntry(entry, current));
      const newNoise = current.hideNoise
        ? batch.filter((entry) => entry.noise && matchesLiveEntry(entry, { ...current, hideNoise: false })).length
        : 0;
      if (newNoise > 0) setHiddenNoise((prev) => prev + newNoise);
      if (incoming.length === 0) return;

      setEntries((prev) => {
        const base = prev ?? [];
        const seen = new Set(base.slice(-200).map((e) => e.id));
        const fresh = incoming.filter((e) => !seen.has(e.id));
        if (fresh.length === 0) return prev;
        return [...base, ...fresh].slice(-LIVE_CAP);
      });
      setCounts((prev) => {
        const next = { ...prev };
        for (const item of incoming) next[item.level] += 1;
        return next;
      });
      setDays((prev) => {
        if (!prev) return prev;
        const map = new Map(prev.map((d) => [d.date, { ...d }]));
        for (const item of batch) {
          const date = localDateKey(item.at);
          const day = map.get(date) ?? { date, count: 0, bytes: 0, warnCount: 0, errorCount: 0 };
          day.count += 1;
          if (item.level === "warn") day.warnCount += 1;
          if (item.level === "error" || item.level === "fatal") day.errorCount += 1;
          map.set(date, day);
        }
        return [...map.values()].sort((a, b) => b.date.localeCompare(a.date));
      });
    });
  }, [live]);

  // Auto-scroll when following the live bottom.
  useEffect(() => {
    const el = scroller.current;
    if (el && following.current && live) {
      el.scrollTop = el.scrollHeight;
    }
  }, [entries, live]);

  const loadEarlier = async () => {
    if (!oldest || loadingMore) return;
    setLoadingMore(true);
    following.current = false;
    try {
      const page = await queryAppLogs({ ...query, beforeAt: oldest.at, beforeId: oldest.id });
      setEntries((prev) => [...page.entries, ...(prev ?? [])]);
      setHasMore(page.hasMore);
      setOldest(page.oldestAt != null && page.oldestId != null ? { at: page.oldestAt, id: page.oldestId } : null);
    } catch (err) {
      notify({ tone: "info", title: "Couldn't load earlier logs", body: failure(err) });
    } finally {
      setLoadingMore(false);
    }
  };

  const toggleLevelGroup = (id: string) =>
    setSelectedLevelGroups((prev) => (prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id]));

  const toggleCategory = (cat: LogCategory) =>
    setSelectedCategories((prev) => (prev.includes(cat) ? prev.filter((item) => item !== cat) : [...prev, cat]));

  const resetFilters = () => {
    setSelectedLevelGroups([]);
    setSelectedCategories([]);
    setSelectedInstance("");
    setSearchDraft("");
    setSearch("");
  };

  const hasActiveFilters =
    selectedLevelGroups.length > 0 || selectedCategories.length > 0 || Boolean(selectedInstance) || Boolean(search.trim());

  const copyVisible = async () => {
    if (!entries?.length) return;
    const text = entries
      .map((entry) => {
        const iso = new Date(entry.at).toISOString();
        const tags = [`[${entry.category}]`, entry.instanceName ? `[${entry.instanceName}]` : null, entry.world ? `[world:${entry.world}]` : null]
          .filter(Boolean)
          .join(" ");
        const head = `${iso} ${entry.level.toUpperCase().padEnd(5)} ${tags} ${entry.summary}`;
        return entry.detail && entry.detail !== entry.summary ? `${head}\n    ${entry.detail.replace(/\n/g, "\n    ")}` : head;
      })
      .join("\n");
    try {
      await navigator.clipboard?.writeText(text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      notify({ tone: "info", title: "Couldn't copy logs", body: "Clipboard access was denied." });
    }
  };

  const doExport = async (format: "txt" | "jsonl") => {
    try {
      const label = selectedDay ? `wisp-logs-${selectedDay}` : "wisp-logs-all";
      const path = await exportAppLog(query, format, label);
      if (path) notify({ tone: "success", title: "Logs exported", body: path });
    } catch (err) {
      notify({ tone: "info", title: "Couldn't export logs", body: failure(err) });
    }
  };

  const doClear = async () => {
    const mode = confirmClear;
    setConfirmClear(null);
    if (!mode) return;
    try {
      const freed = mode === "day" && dayRange ? await clearAppLogs(dayRange.startMs, dayRange.endMs) : await clearAppLogs();
      if (mode === "day") setSelectedDay(null);
      setRefreshTick((t) => t + 1);
      notify({ tone: "success", title: mode === "day" ? "Day cleared" : "Logs cleared", body: `${formatBytes(freed)} freed.` });
    } catch (err) {
      notify({ tone: "info", title: "Couldn't clear logs", body: failure(err) });
    }
  };

  const groupCount = (levels: AppLogLevel[]) => levels.reduce((sum, lvl) => sum + counts[lvl], 0);

  return (
    <>
      <Panel
        title="Complete logs"
        icon={<ScrollText size={19} aria-hidden="true" />}
        description="Everything Wisp and Minecraft do, day by day. Secrets, API keys, tokens, and chat text are always redacted before saving."
      >
        <Row label="Detail level" description={VERBOSITY_NOTES[verbosity]} stacked>
          <Choice
            label="Detail level"
            value={verbosity}
            options={VERBOSITY_OPTIONS}
            onChange={(next) => {
              setVerbosity(next);
              setPrefs({ verbosity: next });
            }}
          />
          <Note>
            Wisp always records everything up to Extreme to disk (within your storage limit), so switching up reveals earlier detail right away.
          </Note>
        </Row>
        <Divider />
        <Toggle
          label="Hide routine background noise"
          description="Filters out periodic update checks with nothing new, presence heartbeats, server status pings, and no-op sync checks."
          checked={hideNoise}
          onChange={(next) => {
            setHideNoise(next);
            setPrefs({ hideNoise: next });
          }}
        />
        <Divider />
        <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 py-3.5">
          <div className="flex flex-wrap items-center gap-6">
            <div className="flex items-center gap-3">
              <span className="text-[13px] font-semibold text-cream-300">Keep for</span>
              <NumberField label="Retention days" value={prefs.retentionDays} min={1} max={365} suffix="days" onCommit={(retentionDays) => setPrefs({ retentionDays })} />
            </div>
            <div className="flex items-center gap-3">
              <span className="text-[13px] font-semibold text-cream-300">Max size</span>
              <NumberField label="Maximum log storage" value={prefs.maxTotalMb} min={10} max={1024} suffix="MB" onCommit={(maxTotalMb) => setPrefs({ maxTotalMb })} />
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Button variant="secondary" icon={FolderOpen} onClick={() => void openLogsFolder().catch((err: unknown) => notify({ tone: "info", title: "Couldn't open folder", body: failure(err) }))}>
              Open folder
            </Button>
            <Button variant="secondary" icon={Trash2} onClick={() => setConfirmClear("all")} disabled={!usage || usage.bytes === 0}>
              Clear all
            </Button>
          </div>
        </div>
        {usage && (
          <Note>
            Using {formatBytes(usage.bytes)} across {usage.days} {usage.days === 1 ? "day" : "days"} ({usage.files} {usage.files === 1 ? "file" : "files"}).
          </Note>
        )}
      </Panel>

      <div className="grid items-start gap-4 lg:grid-cols-[190px_minmax(0,1fr)]">
        <nav aria-label="Log days" className="ui-panel flex flex-col gap-1 rounded-[20px] border border-cream/8 bg-ink-800 p-3">
          <p className="mb-1 flex items-center gap-1.5 px-2 text-[11px] font-bold uppercase tracking-[0.12em] text-mute-2">
            <Calendar size={12} aria-hidden="true" />
            By day
          </p>
          <button
            type="button"
            onClick={() => setSelectedDay(null)}
            aria-current={selectedDay === null ? "true" : undefined}
            className={cn(
              "flex items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left text-[13px] font-semibold transition-colors",
              selectedDay === null ? "bg-cream text-ink-900" : "text-cream-300 hover:bg-cream/6 hover:text-cream",
            )}
          >
            <span>All days</span>
            {days && (
              <span className={cn("text-[11px] tabular-nums", selectedDay === null ? "text-ink-900/60" : "text-mute-2")}>
                {days.reduce((sum, day) => sum + day.count, 0)}
              </span>
            )}
          </button>
          {days === null ? (
            <div className="flex flex-col gap-1.5 p-1">
              <Skeleton className="h-8 rounded-xl" />
              <Skeleton className="h-8 rounded-xl" />
            </div>
          ) : days.length === 0 ? (
            <p className="px-2 py-3 text-xs text-mute-2">No logs saved yet.</p>
          ) : (
            days.map((day) => {
              const active = selectedDay === day.date;
              return (
                <button
                  key={day.date}
                  type="button"
                  onClick={() => setSelectedDay(day.date)}
                  aria-current={active ? "true" : undefined}
                  className={cn(
                    "flex flex-col gap-0.5 rounded-xl px-2.5 py-2 text-left transition-colors",
                    active ? "bg-cream text-ink-900" : "text-cream-300 hover:bg-cream/6 hover:text-cream",
                  )}
                >
                  <div className="flex items-center justify-between gap-1.5">
                    <span className="truncate text-[13px] font-semibold">{formatDayLabel(day.date)}</span>
                    <span className={cn("text-[11px] tabular-nums", active ? "text-ink-900/60" : "text-mute-2")}>{day.count}</span>
                  </div>
                  {(day.errorCount > 0 || day.warnCount > 0) && (
                    <div className="flex items-center gap-2 text-[10.5px] font-bold tabular-nums">
                      {day.errorCount > 0 && <span className={active ? "text-ink-900/80" : "text-coral"}>{day.errorCount} err</span>}
                      {day.warnCount > 0 && <span className={active ? "text-ink-900/70" : "text-amber-soft"}>{day.warnCount} warn</span>}
                    </div>
                  )}
                </button>
              );
            })
          )}
        </nav>

        <section aria-label="Log viewer" className="ui-panel flex min-w-0 flex-col gap-3 rounded-[20px] border border-cream/8 bg-ink-800 p-4">
          <div className="flex flex-wrap items-center gap-2">
            <label className="ui-field flex h-9 min-w-[180px] flex-1 items-center gap-2 rounded-full border border-cream/12 bg-ink-900/50 px-3 focus-within:border-cream/35">
              <Search size={13} className="shrink-0 text-mute" aria-hidden="true" />
              <span className="sr-only">Search logs</span>
              <input
                value={searchDraft}
                onChange={(e) => setSearchDraft(e.target.value)}
                placeholder="Search mods, worlds, errors…"
                spellCheck={false}
                className="min-w-0 flex-1 bg-transparent text-[13px] text-cream outline-none placeholder:text-mute-2"
              />
            </label>

            <button
              type="button"
              role="switch"
              aria-checked={hideNoise}
              onClick={() => setHideNoise((v) => !v)}
              className={cn(
                "flex h-9 items-center gap-1.5 rounded-full border px-3 text-[12.5px] font-bold transition-colors",
                hideNoise ? "border-cream bg-cream text-ink-900" : "ui-chip lit border-cream/12 text-cream-300 hover:border-cream/30 hover:text-cream",
              )}
            >
              {hideNoise && <Sparkle className="-ml-0.5 size-2.5 text-ember" />}
              Hide noise
              {hiddenNoise > 0 && (
                <span className={cn("tabular-nums", hideNoise ? "text-ink-900/60" : "text-mute-2")}>{hiddenNoise}</span>
              )}
            </button>

            <button
              type="button"
              onClick={() => setShowFilters((v) => !v)}
              aria-expanded={showFilters}
              className={cn(
                "flex h-9 items-center gap-1.5 rounded-full border px-3 text-[12.5px] font-bold transition-colors",
                showFilters || hasActiveFilters ? "border-cream/40 bg-cream/10 text-cream" : "ui-chip lit border-cream/12 text-cream-300 hover:border-cream/30 hover:text-cream",
              )}
            >
              <SlidersHorizontal size={13} aria-hidden="true" />
              Filters
              {hasActiveFilters && <span className="size-1.5 rounded-full bg-ember" aria-hidden="true" />}
            </button>

            <button
              type="button"
              onClick={() => setLive((v) => !v)}
              aria-pressed={live}
              className={cn(
                "flex h-9 items-center gap-1.5 rounded-full border px-3 text-[12.5px] font-bold transition-colors",
                live ? "border-moss/40 bg-moss/15 text-moss-soft" : "ui-chip lit border-cream/12 text-cream-300 hover:border-cream/30 hover:text-cream",
              )}
            >
              {live ? <Pause size={12} aria-hidden="true" /> : <Play size={12} aria-hidden="true" />}
              {live ? "Live" : "Paused"}
            </button>
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            {LEVEL_GROUPS.map((group) => {
              const on = selectedLevelGroups.includes(group.id);
              const n = groupCount(group.levels);
              return (
                <button
                  key={group.id}
                  type="button"
                  onClick={() => toggleLevelGroup(group.id)}
                  aria-pressed={on}
                  className={cn(
                    "flex h-7 items-center gap-1.5 rounded-full border px-2.5 text-[11.5px] font-bold transition-colors",
                    on ? "border-cream bg-cream text-ink-900" : "border-cream/10 text-cream-300 hover:border-cream/25",
                  )}
                >
                  <span className={on ? "" : group.tone}>{group.label}</span>
                  <span className={cn("tabular-nums", on ? "text-ink-900/60" : "text-mute-2")}>{n}</span>
                </button>
              );
            })}

            {instances.length > 0 && (
              <label className="ml-auto flex items-center gap-1.5 text-[11.5px] font-semibold text-mute">
                <Filter size={11} aria-hidden="true" />
                <span className="sr-only">Filter by instance</span>
                <select
                  value={selectedInstance}
                  onChange={(e) => setSelectedInstance(e.target.value)}
                  className="ui-field h-7 rounded-full border border-cream/12 bg-ink-900/60 px-2.5 text-[11.5px] font-semibold text-cream outline-none focus:border-cream/35"
                >
                  <option value="">All instances</option>
                  {instances.map((inst) => (
                    <option key={inst.id} value={inst.id}>
                      {inst.name}
                    </option>
                  ))}
                </select>
              </label>
            )}
          </div>

          {showFilters && (
            <div className="ui-well flex flex-col gap-2 rounded-xl border border-cream/7 bg-ink-900/45 p-3">
              <div className="flex items-center justify-between">
                <p className="text-[11px] font-bold uppercase tracking-[0.12em] text-mute-2">Categories</p>
                {hasActiveFilters && (
                  <button type="button" onClick={resetFilters} className="text-[11.5px] font-bold text-amber-soft hover:underline">
                    Reset filters
                  </button>
                )}
              </div>
              <div className="flex flex-wrap gap-1.5">
                {ALL_CATEGORIES.map((cat) => {
                  const on = selectedCategories.includes(cat);
                  return (
                    <button
                      key={cat}
                      type="button"
                      onClick={() => toggleCategory(cat)}
                      aria-pressed={on}
                      className={cn(
                        "rounded-full border px-2.5 py-1 text-[11.5px] font-semibold transition-colors",
                        on ? "border-cream bg-cream text-ink-900" : "border-cream/10 text-cream-300 hover:border-cream/25",
                      )}
                    >
                      {CATEGORY_LABELS[cat]}
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-cream/7 pt-2 text-[11.5px] text-mute-2">
            <span className="tabular-nums">
              {selectedDay ? formatDayLabel(selectedDay) : "All days"} · {entries?.length ?? 0} shown · {verbosity}
            </span>
            <div className="flex flex-wrap items-center gap-1.5">
              <button
                type="button"
                onClick={() => setRefreshTick((t) => t + 1)}
                className="flex h-7 items-center gap-1 rounded-lg px-2 font-semibold text-cream-300 hover:bg-cream/8 hover:text-cream"
                title="Refresh logs"
              >
                <RefreshCw size={12} aria-hidden="true" />
                Refresh
              </button>
              <button
                type="button"
                onClick={() => void copyVisible()}
                disabled={!entries?.length}
                className="flex h-7 items-center gap-1 rounded-lg px-2 font-semibold text-cream-300 hover:bg-cream/8 hover:text-cream disabled:opacity-40"
              >
                {copied ? <Check size={12} className="text-moss-soft" aria-hidden="true" /> : <Copy size={12} aria-hidden="true" />}
                {copied ? "Copied" : "Copy"}
              </button>
              <button
                type="button"
                onClick={() => void doExport("txt")}
                disabled={!entries?.length}
                className="flex h-7 items-center gap-1 rounded-lg px-2 font-semibold text-cream-300 hover:bg-cream/8 hover:text-cream disabled:opacity-40"
              >
                <Download size={12} aria-hidden="true" />
                Export .txt
              </button>
              <button
                type="button"
                onClick={() => void doExport("jsonl")}
                disabled={!entries?.length}
                className="flex h-7 items-center gap-1 rounded-lg px-2 font-semibold text-cream-300 hover:bg-cream/8 hover:text-cream disabled:opacity-40"
              >
                <Download size={12} aria-hidden="true" />
                Export .jsonl
              </button>
              {selectedDay && (
                <button
                  type="button"
                  onClick={() => setConfirmClear("day")}
                  className="flex h-7 items-center gap-1 rounded-lg px-2 font-semibold text-coral hover:bg-coral/10"
                >
                  <Trash2 size={12} aria-hidden="true" />
                  Clear day
                </button>
              )}
            </div>
          </div>

          {error ? (
            <p className="rounded-xl bg-coral/10 p-3 text-[13px] text-coral">{error}</p>
          ) : entries === null ? (
            <Skeleton className="h-[440px] w-full rounded-xl" />
          ) : (
            <div
              ref={scroller}
              role="log"
              aria-live={live ? "polite" : "off"}
              aria-label="Application log entries"
              onScroll={(e) => {
                const el = e.currentTarget;
                following.current = el.scrollHeight - el.scrollTop - el.clientHeight < 48;
              }}
              className="max-h-[60vh] min-h-[320px] overflow-auto rounded-xl bg-ink-950 p-2 font-mono text-[11.5px] leading-[1.55]"
            >
              {hasMore && (
                <div className="mb-2 flex justify-center">
                  <button
                    type="button"
                    disabled={loadingMore}
                    onClick={() => void loadEarlier()}
                    className="rounded-full border border-cream/15 px-3 py-1 font-sans text-xs font-bold text-cream-300 hover:border-cream/35 hover:text-cream disabled:opacity-50"
                  >
                    {loadingMore ? "Loading…" : "Load earlier entries"}
                  </button>
                </div>
              )}

              {entries.length === 0 ? (
                <p className="px-2 py-8 text-center font-sans text-[13px] text-mute">
                  No log entries match these filters. Try raising the detail level or turning off “Hide noise”.
                </p>
              ) : (
                <ul className="flex flex-col gap-0.5">
                  {entries.map((entry) => {
                    const hasDetail = Boolean(entry.detail && entry.detail !== entry.summary) || entry.data != null;
                    const open = Boolean(expanded[entry.id]);
                    return (
                      <li key={entry.id} className="rounded-lg transition-colors hover:bg-cream/[0.04]">
                        <div
                          role={hasDetail ? "button" : undefined}
                          tabIndex={hasDetail ? 0 : undefined}
                          aria-expanded={hasDetail ? open : undefined}
                          onClick={hasDetail ? () => setExpanded((prev) => ({ ...prev, [entry.id]: !prev[entry.id] })) : undefined}
                          onKeyDown={
                            hasDetail
                              ? (e) => {
                                  if (e.key === "Enter" || e.key === " ") {
                                    e.preventDefault();
                                    setExpanded((prev) => ({ ...prev, [entry.id]: !prev[entry.id] }));
                                  }
                                }
                              : undefined
                          }
                          className={cn("flex items-baseline gap-2 px-2 py-1", hasDetail && "cursor-pointer")}
                        >
                          <span className="w-3 shrink-0 text-mute-2" aria-hidden="true">
                            {hasDetail ? (open ? <ChevronDown size={11} className="translate-y-[1px]" /> : <ChevronRight size={11} className="translate-y-[1px]" />) : null}
                          </span>
                          <time dateTime={new Date(entry.at).toISOString()} className="shrink-0 tabular-nums text-mute-2">
                            {formatClock(entry.at, selectedDay === null)}
                          </time>
                          <span className={cn("w-[44px] shrink-0 rounded px-1 text-center text-[10px] font-bold uppercase", LEVEL_BADGE[entry.level])}>
                            {entry.level}
                          </span>
                          <span className="shrink-0 rounded bg-cream/6 px-1.5 text-[10.5px] font-semibold text-mute">
                            {CATEGORY_LABELS[entry.category]}
                          </span>
                          {entry.instanceName && (
                            <span className="shrink-0 truncate max-w-[120px] rounded bg-amber/10 px-1.5 text-[10.5px] font-semibold text-amber-soft" title={entry.instanceName}>
                              {entry.instanceName}
                            </span>
                          )}
                          {entry.world && (
                            <span className="shrink-0 truncate max-w-[120px] rounded bg-moss/15 px-1.5 text-[10.5px] font-semibold text-moss-soft" title={`World: ${entry.world}`}>
                              {entry.world}
                            </span>
                          )}
                          {entry.noise && <span className="shrink-0 text-[10px] font-semibold text-mute-2">[noise]</span>}
                          <span className={cn("min-w-0 flex-1 whitespace-pre-wrap break-words", LEVEL_STYLE[entry.level])}>
                            {entry.summary}
                          </span>
                        </div>
                        {open && hasDetail && (
                          <div className="ml-[28px] mr-2 mb-2 flex flex-col gap-1.5 rounded-lg bg-ink-900/90 p-2.5 text-[11px] text-cream-300">
                            <p className="text-mute-2">source: {entry.source} · tier: {entry.tier}</p>
                            {entry.detail && entry.detail !== entry.summary && (
                              <pre className="whitespace-pre-wrap break-all leading-relaxed">{entry.detail}</pre>
                            )}
                            {entry.data != null && (
                              <pre className="whitespace-pre-wrap break-all text-mute">{JSON.stringify(entry.data, null, 2)}</pre>
                            )}
                          </div>
                        )}
                      </li>
                    );
                  })}
                </ul>
              )}
            </div>
          )}
        </section>
      </div>

      <Dialog
        open={confirmClear !== null}
        onClose={() => setConfirmClear(null)}
        title={confirmClear === "day" ? `Clear logs for ${selectedDay ? formatDayLabel(selectedDay) : "this day"}?` : "Clear all saved logs?"}
        description="This deletes the selected Wisp log entries from disk. Your instances, worlds, journal notes, and crash reports are not touched."
        footer={
          <>
            <Button variant="secondary" onClick={() => setConfirmClear(null)}>
              Cancel
            </Button>
            <Button onClick={() => void doClear()}>{confirmClear === "day" ? "Clear day" : "Clear all logs"}</Button>
          </>
        }
      >
        {null}
      </Dialog>
    </>
  );
}

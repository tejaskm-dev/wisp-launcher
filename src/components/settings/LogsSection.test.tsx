import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS } from "../../data/defaults";
import type { AppLogEntry, AppLogLevel, AppLogQuery, LogVerbosity } from "../../data/types";
import { AppContext, type AppContextValue } from "../../state/AppContext";
import { LogsSection } from "./LogsSection";

const ORDER: Record<LogVerbosity, number> = { quiet: 0, default: 1, detailed: 2, extreme: 3 };
let log: AppLogEntry[] = [];
let hear: ((batch: AppLogEntry[]) => void) | null = null;

const entry = (n: number, summary: string, more: Partial<AppLogEntry> = {}): AppLogEntry => ({
  id: String(n).padStart(6, "0"),
  at: Date.now() - 1000,
  level: "info",
  tier: "default",
  category: "startup",
  source: "main",
  noise: false,
  summary,
  ...more,
});

const ask = vi.fn((query: AppLogQuery) => {
  const counts: Record<AppLogLevel, number> = { fatal: 0, error: 0, warn: 0, info: 0, debug: 0, trace: 0 };
  let hiddenNoise = 0;
  const found = log.filter((item) => {
    if (ORDER[item.tier] > ORDER[query.verbosity]) return false;
    if (item.noise && query.hideNoise) {
      hiddenNoise += 1;
      return false;
    }
    counts[item.level] += 1;
    return (!query.levels?.length || query.levels.includes(item.level)) && (!query.beforeId || item.id < query.beforeId);
  });
  const entries = found.slice(-(query.limit ?? 400));
  return Promise.resolve({ entries, hasMore: found.length > entries.length, hiddenNoise, counts, instances: [] });
});

vi.mock("../../data/api", () => ({
  getAppLogDays: () => Promise.resolve([]),
  queryAppLogs: (query: AppLogQuery) => ask(query),
  getAppLogUsage: () => Promise.resolve({ bytes: 300, files: 1, days: 1 }),
  onAppLog: (handler: (batch: AppLogEntry[]) => void) => {
    hear = handler;
    return () => {
      hear = null;
    };
  },
  clearAppLogs: vi.fn(() => Promise.resolve(300)),
  exportAppLog: vi.fn(() => Promise.resolve(null)),
  openLogsFolder: vi.fn(() => Promise.resolve()),
}));

function Page() {
  const [settings, setSettings] = useState(DEFAULT_SETTINGS);
  return (
    <AppContext.Provider value={{ notify: vi.fn() } as unknown as AppContextValue}>
      <LogsSection settings={settings} update={(patch) => setSettings((current) => ({ ...current, ...(typeof patch === "function" ? patch(current) : patch) }))} />
    </AppContext.Provider>
  );
}

const lines = () => within(screen.getByRole("log")).getAllByRole("listitem");

describe("the Logs page", () => {
  beforeEach(() => {
    log = [entry(1, "Wisp started"), entry(2, "Looked for updates", { noise: true }), entry(3, "Raw game line", { level: "trace", tier: "extreme" }), entry(4, "Launch failed", { level: "error", tier: "quiet" })];
    ask.mockClear();
  });

  it("shows the main events first, and everything on request", async () => {
    const user = userEvent.setup();
    render(<Page />);
    await screen.findByText("Wisp started");
    expect(screen.queryByText("Raw game line")).toBeNull();
    expect(screen.queryByText("Looked for updates")).toBeNull();
    expect(screen.getByText(/1 routine check left out/)).toBeTruthy();

    await user.click(screen.getByRole("radio", { name: "Everything" }));
    await screen.findByText("Raw game line");
    await user.click(screen.getByRole("button", { name: "More filters" }));
    await user.click(screen.getByRole("switch", { name: /Leave out routine checks/ }));
    await screen.findByText("Looked for updates");
  });

  it("keeps the other kinds' counts when one is picked", async () => {
    const user = userEvent.setup();
    log.push(entry(5, "Router said no", { level: "warn" }));
    render(<Page />);
    await user.click(await screen.findByRole("button", { name: /Errors\s*1/ }));
    await waitFor(() => expect(lines()).toHaveLength(1));
    expect(screen.getByRole("button", { name: /Warnings\s*1/ })).toBeTruthy();
  });

  it("adds lines as they happen, once each, and stops when paused", async () => {
    const user = userEvent.setup();
    render(<Page />);
    await screen.findByText("Wisp started");
    const next = entry(6, "World opened");
    act(() => {
      hear?.([next]);
      hear?.([next]);
    });
    expect(screen.getAllByText("World opened")).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Following" }));
    expect(hear).toBeNull();
  });

  it("loads earlier lines without a gap, also after a long stretch of new ones", async () => {
    const user = userEvent.setup();
    log = Array.from({ length: 900 }, (_, n) => entry(n, `line ${n}`));
    render(<Page />);
    await screen.findByText("line 899");
    // More arrives than the page keeps, so the oldest shown make room.
    const fresh = Array.from({ length: 1000 }, (_, n) => entry(900 + n, `line ${900 + n}`));
    log = [...log, ...fresh];
    act(() => hear?.(fresh));
    await screen.findByText("line 1899");
    expect(screen.queryByText("line 600")).toBeNull();
    for (;;) {
      const more = screen.queryByRole("button", { name: "Load earlier lines" });
      if (!more) break;
      const had = lines().length;
      await user.click(more);
      await waitFor(() => expect(lines().length).toBeGreaterThan(had));
    }
    expect(lines().map((line) => /line \d+/.exec(line.textContent ?? "")?.[0])).toEqual(log.map((item) => item.summary));
  }, 20_000);
});

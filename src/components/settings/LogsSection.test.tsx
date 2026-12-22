import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS } from "../../data/defaults";
import type { AppLogEntry, AppLogQuery } from "../../data/types";
import { AppContext, type AppContextValue } from "../../state/AppContext";
import { LogsSection } from "./LogsSection";

const MOCK_ENTRIES: AppLogEntry[] = [
  { id: "1", at: Date.now() - 60_000, level: "info", tier: "default", category: "startup", source: "main", noise: false, summary: "Wisp 0.3.1 starting" },
  { id: "2", at: Date.now() - 30_000, level: "info", tier: "default", category: "updates", source: "self_update", noise: true, summary: "Checked for updates (up to date)" },
  { id: "3", at: Date.now() - 10_000, level: "trace", tier: "extreme", category: "minecraft", source: "minecraft::output", instanceId: "i1", instanceName: "Fabric", noise: false, summary: "Raw MC tick line" },
];

const queryMock = vi.fn((query: AppLogQuery) => {
  const tierRank = { quiet: 0, default: 1, detailed: 2, extreme: 3 };
  const entries = MOCK_ENTRIES.filter((entry) => tierRank[entry.tier] <= tierRank[query.verbosity] && (!query.hideNoise || !entry.noise));
  return Promise.resolve({
    entries,
    hasMore: false,
    hiddenNoise: query.hideNoise ? 1 : 0,
    counts: { fatal: 0, error: 0, warn: 0, info: 1, debug: 0, trace: query.verbosity === "extreme" ? 1 : 0 },
    instances: [{ id: "i1", name: "Fabric" }],
    oldestAt: entries[0]?.at ?? null,
    oldestId: entries[0]?.id ?? null,
  });
});

vi.mock("../../data/api", () => ({
  getAppLogDays: vi.fn(() => Promise.resolve([{ date: "2026-12-22", count: 3, bytes: 300, warnCount: 0, errorCount: 0 }])),
  queryAppLogs: (query: AppLogQuery) => queryMock(query),
  getAppLogUsage: vi.fn(() => Promise.resolve({ bytes: 300, files: 1, days: 1 })),
  onAppLog: vi.fn(() => () => {}),
  clearAppLogs: vi.fn(() => Promise.resolve(300)),
  exportAppLog: vi.fn(() => Promise.resolve(null)),
  openLogsFolder: vi.fn(() => Promise.resolve()),
}));

function renderSection() {
  const ctx = {
    notify: vi.fn(),
  } as unknown as AppContextValue;
  const update = vi.fn();
  render(
    <AppContext.Provider value={ctx}>
      <LogsSection settings={DEFAULT_SETTINGS} update={update} />
    </AppContext.Provider>,
  );
  return { update };
}

describe("LogsSection", () => {
  it("loads logs at default verbosity with noise hidden, and reveals raw lines on Extreme", async () => {
    const user = userEvent.setup();
    const { update } = renderSection();

    await waitFor(() => expect(screen.getByText("Wisp 0.3.1 starting")).toBeTruthy());
    expect(screen.queryByText("Checked for updates (up to date)")).toBeNull();
    expect(screen.queryByText("Raw MC tick line")).toBeNull();

    await user.click(screen.getByRole("radio", { name: "Extreme" }));
    await waitFor(() => expect(screen.getByText("Raw MC tick line")).toBeTruthy());
    expect(update).toHaveBeenCalled();

    const noiseSwitch = screen.getByRole("switch", { name: /Hide noise/i });
    await user.click(noiseSwitch);
    await waitFor(() => expect(screen.getByText("Checked for updates (up to date)")).toBeTruthy());
  });
});

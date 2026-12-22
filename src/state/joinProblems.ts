import { useSyncExternalStore } from "react";
import { getJoinReport, isDesktop, onJoinProgress } from "../data/api";
import type { JoinReport } from "../data/types";

/**
 * Failed joins' reports (made by src-tauri/src/connections.rs): the newest is kept as joins
 * fail, so the page that started the join can offer "What went wrong", and the dialog shows the
 * one asked for.
 */
let latest: JoinReport | null = null;
let shown: JoinReport | null = null;
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((listener) => listener());

/** Keeps the newest failed join's report (call once, at startup). */
export function followJoinProblems(): () => void {
  // In the browser preview, ?joinproblem shows the dialog on a sample report.
  if (!isDesktop && new URLSearchParams(location.search).has("joinproblem")) {
    void getJoinReport("preview-report").then((view) => {
      latest = view.report;
      showJoinProblem(view.report);
    });
  }
  return onJoinProgress((progress) => {
    if (progress.step === "failed" && progress.report) latest = progress.report;
  });
}

/** The newest failed join's report, if it's for `joined` (or any, without it). */
export function latestJoinProblem(joined?: string): JoinReport | null {
  if (!latest) return null;
  return joined === undefined || latest.joined === joined || latest.joined.startsWith(joined) ? latest : null;
}

/** Opens the "What went wrong" dialog on a report. */
export function showJoinProblem(report: JoinReport) {
  shown = report;
  changed();
}

export function closeJoinProblem() {
  shown = null;
  changed();
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

/** The report the dialog shows, if any. */
export function useShownJoinProblem(): JoinReport | null {
  return useSyncExternalStore(subscribe, () => shown);
}

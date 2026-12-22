import { recordUiLog } from "../data/api";
import type { AppLogLevel, LogCategory, LogVerbosity, UiLogInput } from "../data/types";

const FLUSH_DELAY_MS = 500;
const FLUSH_AT_COUNT = 25;

let queue: UiLogInput[] = [];
let timer: number | null = null;
let installed = false;

function flush() {
  if (timer !== null) {
    window.clearTimeout(timer);
    timer = null;
  }
  if (queue.length === 0) return;
  const batch = queue;
  queue = [];
  void recordUiLog(batch).catch(() => {});
}

export function logUi(input: Omit<UiLogInput, "at">) {
  queue.push({ ...input, at: Date.now() });
  if (queue.length >= FLUSH_AT_COUNT) {
    flush();
    return;
  }
  if (timer === null && typeof window !== "undefined") {
    timer = window.setTimeout(flush, FLUSH_DELAY_MS);
  }
}

export function logUiAction(source: string, summary: string, extra?: { instanceId?: string; instanceName?: string; category?: LogCategory; level?: AppLogLevel; tier?: LogVerbosity; detail?: string }) {
  logUi({
    level: extra?.level ?? "info",
    tier: extra?.tier ?? "detailed",
    category: extra?.category ?? "ui",
    source,
    summary,
    detail: extra?.detail,
    instanceId: extra?.instanceId,
    instanceName: extra?.instanceName,
  });
}

export function logUiError(source: string, summary: string, error?: unknown) {
  const detail =
    error instanceof Error
      ? `${error.name}: ${error.message}\n${error.stack ?? ""}`.trim()
      : error !== undefined
        ? String(error)
        : undefined;
  logUi({
    level: "error",
    tier: "quiet",
    category: "ui",
    source,
    summary,
    detail,
  });
}

/** Captures uncaught frontend errors and unhandled promise rejections once per session. */
export function installUiErrorLogging() {
  if (installed || typeof window === "undefined") return;
  installed = true;

  window.addEventListener("error", (event) => {
    // The browser's note that a layout took another frame. Nothing is wrong.
    if (event.message?.startsWith("ResizeObserver loop")) return;
    const loc = event.filename ? `${event.filename}:${event.lineno}:${event.colno}` : "unknown location";
    logUiError("ui::window", event.message || "Uncaught window error", event.error ?? loc);
  });

  window.addEventListener("unhandledrejection", (event) => {
    const reason = event.reason;
    const summary = reason instanceof Error ? `Unhandled rejection: ${reason.message}` : "Unhandled promise rejection";
    logUiError("ui::promise", summary, reason);
  });

  window.addEventListener("pagehide", flush);
}

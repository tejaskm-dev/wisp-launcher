import { Check, Copy, FileWarning } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { getConnectionLog, getReceivedReports, onConnectionEntry } from "../../data/api";
import type { HostedView, NetEntry, ReceivedReport } from "../../data/types";
import { cn } from "../../lib/cn";
import { timeAgo } from "../../lib/format";
import { useApp } from "../../state/AppContext";
import { Steps } from "./JoinProblemDialog";

const AREA: Record<string, string> = {
  door: "Door",
  router: "Router",
  playit: "playit",
  link: "Link",
  join: "Joins",
  relays: "Relays",
  skins: "Skins",
  names: "Names",
  players: "Players",
  report: "Report",
  server: "Server",
  check: "Check",
};
const LEVEL_TEXT: Record<NetEntry["level"], string> = { info: "text-cream-300", warn: "text-amber-soft", problem: "text-coral" };
const LEVEL_DOT: Record<NetEntry["level"], string> = { info: "bg-mute-2", warn: "bg-amber", problem: "bg-coral" };
const MOST = 600;

const clock = (at: number) => new Date(at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });

/**
 * The server's ways in, as Wisp sees them (the console is the server's own log): the door,
 * the router's opening, playit's tunnel, friends asking to join, and reports players sent when
 * joining didn't work.
 */
export function ConnectionsTab({ server }: { server: HostedView }) {
  const { now } = useApp();
  const [entries, setEntries] = useState<NetEntry[] | null>(null);
  const [reports, setReports] = useState<ReceivedReport[]>([]);
  const [onlyProblems, setOnlyProblems] = useState(false);
  const [copied, setCopied] = useState(false);
  const scroller = useRef<HTMLDivElement>(null);
  const following = useRef(true);

  useEffect(() => {
    let active = true;
    void getConnectionLog(server.id).then((log) => active && setEntries(log), () => active && setEntries([]));
    void getReceivedReports(server.id).then((list) => active && setReports(list), () => undefined);
    const stop = onConnectionEntry((entry) => {
      // Host-wide notes (playit, the relays) belong to every server; joins of others' servers don't.
      const mine = entry.server ? entry.server === server.id : !entry.join && entry.area !== "join" && entry.area !== "report";
      if (!mine) return;
      setEntries((list) => [...(list ?? []), entry].slice(-MOST));
      if (entry.area === "report") void getReceivedReports(server.id).then(setReports, () => undefined);
    });
    return () => {
      active = false;
      stop();
    };
  }, [server.id]);

  const shown = useMemo(() => (entries ?? []).filter((entry) => !onlyProblems || entry.level !== "info"), [entries, onlyProblems]);
  const problems = useMemo(() => (entries ?? []).filter((entry) => entry.level === "problem").length, [entries]);
  useEffect(() => {
    const element = scroller.current;
    if (element && following.current) element.scrollTop = element.scrollHeight;
  }, [shown]);

  const copy = async () => {
    const text = (entries ?? []).map((entry) => `${new Date(entry.at).toISOString()} ${entry.level.toUpperCase().padEnd(7)} [${entry.area}] ${entry.text}`).join("\n");
    try {
      await navigator.clipboard?.writeText(`Wisp connection log for ${server.name}\n${text}`);
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      // Nothing copied; the button stays as it was.
    }
  };

  return (
    <div className="flex flex-col gap-4">
      {reports.length > 0 && <Reports reports={reports} now={now} />}
      <section className="flex flex-col overflow-hidden rounded-[22px] border border-cream/8 bg-ink-900">
        <header className="flex flex-wrap items-center gap-3 border-b border-cream/8 bg-ink-850 px-4 py-2.5">
          <p className="min-w-0 flex-1 text-xs text-mute">
            How players reach this server, as Wisp sees it. The Console tab is the server's own log.
            {problems > 0 && <span className="ml-1.5 font-bold text-coral">{problems === 1 ? "1 problem" : `${problems} problems`}</span>}
          </p>
          <label className="flex cursor-pointer items-center gap-2 text-xs text-cream-300">
            <input type="checkbox" checked={onlyProblems} onChange={(event) => setOnlyProblems(event.target.checked)} className="accent-amber" />
            Only problems
          </label>
          <button type="button" onClick={() => void copy()} disabled={!entries?.length} className="flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-xs font-bold text-cream-300 hover:bg-cream/8 hover:text-cream disabled:opacity-40">
            {copied ? <Check size={13} aria-hidden="true" /> : <Copy size={13} aria-hidden="true" />}
            {copied ? "Copied" : "Copy log"}
          </button>
        </header>
        <div
          ref={scroller}
          onScroll={(event) => {
            const element = event.currentTarget;
            following.current = element.scrollHeight - element.scrollTop - element.clientHeight < 40;
          }}
          className="h-[420px] overflow-y-auto px-4 py-3 text-[13px] leading-relaxed"
          role="log"
          aria-live="polite"
          aria-label="Connection log"
        >
          {entries === null ? (
            <p className="text-mute">Reading the log…</p>
          ) : shown.length === 0 ? (
            <p className="text-mute">{onlyProblems ? "No problems written down." : "Nothing yet. Start the server: Wisp writes down its door, the router's opening, playit's tunnel and everyone who asks to join."}</p>
          ) : (
            <ol className="flex flex-col gap-1">
              {shown.map((entry, index) => (
                <li key={`${entry.at}-${index}`} className="flex items-baseline gap-2.5">
                  <span aria-hidden="true" className={cn("size-1.5 shrink-0 translate-y-[-2px] rounded-full", LEVEL_DOT[entry.level])} />
                  <time dateTime={new Date(entry.at).toISOString()} className="w-[68px] shrink-0 font-mono text-[11.5px] text-mute-2">
                    {clock(entry.at)}
                  </time>
                  <span className="w-[58px] shrink-0 text-xs font-bold text-mute">{AREA[entry.area] ?? entry.area}</span>
                  <span className={cn("min-w-0 flex-1 break-words", LEVEL_TEXT[entry.level])}>{entry.text}</span>
                </li>
              ))}
            </ol>
          )}
        </div>
      </section>
    </div>
  );
}

/** Reports players sent when they couldn't join, newest first. */
function Reports({ reports, now }: { reports: ReceivedReport[]; now: number }) {
  const [open, setOpen] = useState<string | null>(null);
  const newest = [...reports].reverse().slice(0, 5);
  return (
    <section className="rounded-[22px] border border-coral/20 bg-coral/5 p-4">
      <h3 className="flex items-center gap-2 text-sm font-bold">
        <FileWarning size={16} className="text-coral" aria-hidden="true" />
        Players who couldn't join
      </h3>
      <ul className="mt-3 flex flex-col gap-2">
        {newest.map(({ from, receivedAt, report }) => {
          const expanded = open === report.id;
          return (
            <li key={report.id} className="rounded-2xl bg-ink-900/60 p-3">
              <button type="button" onClick={() => setOpen(expanded ? null : report.id)} aria-expanded={expanded} className="flex w-full items-start gap-3 text-left">
                <div className="min-w-0 flex-1">
                  <p className="text-sm">
                    <span className="font-bold">{from}</span> <span className="text-mute">· {timeAgo(receivedAt, now)}</span>
                  </p>
                  <p className="mt-0.5 text-sm text-cream-300">{report.cause.title}</p>
                </div>
                <span className="shrink-0 text-xs font-bold text-mute">{expanded ? "Hide" : "Details"}</span>
              </button>
              {expanded && (
                <div className="mt-2.5 flex flex-col gap-2 text-sm">
                  <p className="text-mute">{report.cause.detail}</p>
                  {report.cause.hostFix && (
                    <p>
                      <span className="font-bold">What you can do: </span>
                      {report.cause.hostFix}
                    </p>
                  )}
                  <p className="text-xs text-mute-2">
                    They saw: {report.error} ({report.wisp}, joining {report.how === "friend" ? "as a friend" : report.how === "code" ? "with the server code" : "by the address"})
                  </p>
                  <Steps steps={report.steps} />
                </div>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

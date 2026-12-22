import { Check, ChevronDown, Copy, Send } from "lucide-react";
import { useEffect, useState } from "react";
import { getJoinReport, sendJoinReport } from "../../data/api";
import type { JoinCause, JoinReport, JoinReportView, NetEntry } from "../../data/types";
import { cn } from "../../lib/cn";
import { closeJoinProblem, useShownJoinProblem } from "../../state/joinProblems";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";

const SIDE: Record<JoinCause["side"], { label: (host: string) => string; tone: string }> = {
  player: { label: () => "On your side", tone: "bg-amber/15 text-amber" },
  host: { label: (host) => `On ${host}'s side`, tone: "bg-sky/15 text-sky" },
  network: { label: () => "Between you", tone: "bg-cream/10 text-cream-300" },
  unknown: { label: () => "Not sure whose side", tone: "bg-cream/10 text-cream-300" },
};

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));

/** "What went wrong" for a failed join: the likely cause, what each side can try, Wisp's steps, and the report to send the host. Mounted once (App). */
export function JoinProblemDialog() {
  const report = useShownJoinProblem();
  const [view, setView] = useState<JoinReportView | null>(null);
  const [sent, setSent] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [steps, setSteps] = useState(false);

  useEffect(() => {
    setView(null);
    setSent(null);
    setProblem(null);
    setCopied(false);
    setSteps(false);
    if (!report) return;
    let active = true;
    getJoinReport(report.id).then(
      (found) => active && setView(found),
      () => active && setView({ report, text: plainText(report), sendTo: null }),
    );
    return () => {
      active = false;
    };
  }, [report]);

  if (!report) return null;
  const host = view?.sendTo && view.sendTo !== "whoever runs the server" ? view.sendTo : "the host";
  const side = SIDE[report.cause.side];
  const send = async () => {
    setSending(true);
    setProblem(null);
    try {
      setSent(await sendJoinReport(report.id));
    } catch (failure: unknown) {
      setProblem(message(failure));
    } finally {
      setSending(false);
    }
  };
  const copy = async () => {
    try {
      await navigator.clipboard?.writeText(view?.text ?? plainText(report));
      setCopied(true);
    } catch {
      setProblem("Couldn't copy it. Try again.");
    }
  };

  return (
    <Dialog
      open
      onClose={closeJoinProblem}
      title={`Couldn't join ${report.joined}`}
      description={report.error}
      footer={
        <>
          <Button variant="secondary" icon={copied ? Check : Copy} onClick={() => void copy()}>
            {copied ? "Copied" : "Copy report"}
          </Button>
          {view?.sendTo &&
            (sent ? (
              <Button icon={Check} disabled>
                Sent to {sent}
              </Button>
            ) : (
              <Button icon={Send} onClick={() => void send()} disabled={sending}>
                {sending ? "Sending…" : `Send to ${view.sendTo}`}
              </Button>
            ))}
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <section className="rounded-2xl border border-cream/10 bg-ink-900/50 p-4">
          <span className={cn("inline-flex rounded-full px-2.5 py-0.5 text-[11px] font-bold tracking-wide uppercase", side.tone)}>{side.label(host)}</span>
          <h3 className="mt-2 font-display text-lg font-bold">{report.cause.title}</h3>
          <p className="mt-1 text-sm leading-relaxed text-mute">{report.cause.detail}</p>
        </section>
        {(report.cause.playerFix || report.cause.hostFix) && (
          <div className="grid gap-3 sm:grid-cols-2">
            {report.cause.playerFix && <Fix title="What you can try" text={report.cause.playerFix} />}
            {report.cause.hostFix && <Fix title={`What ${host} can do`} text={report.cause.hostFix} />}
          </div>
        )}
        {view?.sendTo && !sent && <p className="text-xs text-mute-2">Sending it gives {view.sendTo === "whoever runs the server" ? "whoever runs the server" : view.sendTo} these steps on their server's Connections tab, so they can see what happened on your side.</p>}
        {!view?.sendTo && view && <p className="text-xs text-mute-2">Wisp can't write to this server's host: copy the report and send it to them.</p>}
        {problem && <p className="rounded-xl bg-coral/10 px-3.5 py-2.5 text-sm text-coral">{problem}</p>}
        <div>
          <button type="button" onClick={() => setSteps((open) => !open)} aria-expanded={steps} className="flex items-center gap-1.5 text-sm font-bold text-cream-300 hover:text-cream">
            <ChevronDown size={15} aria-hidden="true" className={cn("transition-transform", steps && "rotate-180")} />
            What Wisp did ({report.steps.length} steps)
          </button>
          {steps && <Steps steps={report.steps} />}
        </div>
      </div>
    </Dialog>
  );
}

function Fix({ title, text }: { title: string; text: string }) {
  return (
    <section className="rounded-2xl bg-cream/5 p-3.5">
      <h4 className="text-xs font-bold tracking-wide text-cream-300 uppercase">{title}</h4>
      <p className="mt-1 text-sm leading-relaxed">{text}</p>
    </section>
  );
}

const LEVEL_DOT: Record<NetEntry["level"], string> = { info: "bg-mute-2", warn: "bg-amber", problem: "bg-coral" };

/** A join's steps, each with how long after the first it came. */
export function Steps({ steps }: { steps: NetEntry[] }) {
  const start = steps[0]?.at ?? 0;
  return (
    <ol className="mt-2 flex max-h-64 flex-col gap-1.5 overflow-y-auto rounded-xl bg-ink-900/50 p-3 font-mono text-xs">
      {steps.map((step, index) => (
        <li key={index} className="flex items-baseline gap-2">
          <span aria-hidden="true" className={cn("size-1.5 shrink-0 translate-y-[-1px] rounded-full", LEVEL_DOT[step.level])} />
          <span className="w-16 shrink-0 text-right text-mute-2">+{((step.at - start) / 1000).toFixed(1)} s</span>
          <span className="w-14 shrink-0 text-mute">{step.area}</span>
          <span className={cn("min-w-0 flex-1", step.level === "problem" && "text-coral")}>{step.text}</span>
        </li>
      ))}
    </ol>
  );
}

/** The report as text when the desktop app can't make it (the preview). */
function plainText(report: JoinReport) {
  return [
    `Wisp join report: ${report.player} tried to join ${report.joined} (${report.how}), ${report.wisp}`,
    `What they saw: ${report.error}`,
    `Likely cause: ${report.cause.title}. ${report.cause.detail}`,
    ...report.steps.map((step) => `[${step.area}] ${step.text}`),
  ].join("\n");
}

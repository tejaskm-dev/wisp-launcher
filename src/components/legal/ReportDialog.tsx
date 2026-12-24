import { Ban, Check, Copy, Mail } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { blockFriend, openExternal } from "../../data/api";
import { LEGAL } from "../../data/legal";
import { cn } from "../../lib/cn";
import { reportLink, reportText } from "../../lib/report";
import type { Reported } from "../../state/legal";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { Toggle } from "../ui/Toggle";

const { note, danger, reasons } = LEGAL.report;
const WORDS_LIMIT = 1500;

/** Tells Wisp's developers about someone: what it's about, what happened, then the email Wisp writes of it. */
export function ReportDialog({ about, onClose }: { about: Reported | null; onClose: () => void }) {
  // Who it was about stays on the page while it closes.
  const [last, setLast] = useState<Reported | null>(about);
  if (about && about !== last) setLast(about);
  return last && <Reporting key={`${last.key ?? last.name}-${last.message?.at ?? ""}`} open={about !== null} who={last} onClose={onClose} />;
}

function Reporting({ open, who, onClose }: { open: boolean; who: Reported; onClose: () => void }) {
  const reasonsId = useId();
  const wordsId = useId();
  const [chosen, setChosen] = useState<string | null>(null);
  const [words, setWords] = useState("");
  const [block, setBlock] = useState(true);
  const [written, setWritten] = useState<{ whole: boolean; blocked: boolean } | null>(null);
  const [copied, setCopied] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    if (open) return;
    setChosen(null);
    setWords("");
    setWritten(null);
    setCopied(false);
    setProblem(null);
  }, [open]);
  const reason = reasons.find((one) => one.id === chosen);

  const copy = async () => {
    if (!reason) return false;
    try {
      await navigator.clipboard.writeText(reportText({ who, reason, words, version: __APP_VERSION__ }));
      setCopied(true);
      return true;
    } catch {
      return false;
    }
  };

  const write = async () => {
    if (!reason) return;
    setProblem(null);
    const { url, whole } = reportLink({ who, reason, words, version: __APP_VERSION__ });
    if (!whole && !(await copy())) {
      setProblem("That's too long to hand to your email app, and Wisp couldn't copy it. Shorten it a little and try again.");
      return;
    }
    // Blocking comes first: it helps even if the email never goes.
    let blocked = false;
    if (block && who.canBlock && who.key) {
      blocked = await blockFriend(who.key).then(
        () => true,
        () => false,
      );
      if (!blocked) setProblem(`Wisp couldn't block ${who.name}. Try again from their profile.`);
    }
    await openExternal(url).catch(() => setProblem(`Your email app didn't open. Copy the report and send it to ${LEGAL.contact}.`));
    setWritten({ whole, blocked });
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={written ? "Press Send in your email app" : `Report ${who.name}`}
      description={written ? undefined : note}
      footer={
        written ? (
          <>
            <Button variant="secondary" icon={copied ? Check : Copy} onClick={() => void copy()}>
              {copied ? "Copied" : "Copy the report"}
            </Button>
            <Button onClick={onClose}>Done</Button>
          </>
        ) : (
          <>
            <Button variant="secondary" onClick={onClose}>
              Cancel
            </Button>
            <Button icon={Mail} disabled={!reason} onClick={() => void write()}>
              Write the email
            </Button>
          </>
        )
      }
    >
      {written ? (
        <div role="status" className="flex flex-col gap-3 text-[14.5px] leading-relaxed text-cream-300">
          <p>{written.whole ? "Wisp put your report in a new email. It only reaches us once you send it." : "Wisp opened a new email and copied your report. Paste it in, then send it."}</p>
          <p className="text-mute">
            No email app here? Copy the report and send it to <span className="select-all font-semibold text-cream">{LEGAL.contact}</span> from anywhere.
          </p>
          {written.blocked && (
            <p className="flex items-center gap-2 font-semibold text-cream">
              <Ban size={16} aria-hidden="true" />
              {who.name} is blocked. They can't ask or write to you again.
            </p>
          )}
          {problem && <Problem>{problem}</Problem>}
        </div>
      ) : (
        <div className="flex flex-col gap-5">
          {who.message && (
            <blockquote className="ui-well max-h-28 overflow-y-auto whitespace-pre-wrap break-words rounded-2xl bg-ink-900/60 px-4 py-3 text-sm leading-relaxed text-cream-300">
              <span className="sr-only">They wrote: </span>
              <bdi>{who.message.text}</bdi>
            </blockquote>
          )}
          <fieldset>
            <legend id={reasonsId} className="mb-2.5 text-[15px] font-semibold">
              What's it about?
            </legend>
            <div role="radiogroup" aria-labelledby={reasonsId} className="grid gap-2 sm:grid-cols-2">
              {reasons.map((one) => (
                <button
                  key={one.id}
                  type="button"
                  role="radio"
                  aria-checked={one.id === chosen}
                  onClick={() => setChosen(one.id)}
                  className={cn(
                    "rounded-xl border px-4 py-2.5 text-left text-sm font-semibold transition-colors",
                    one.id === chosen ? "border-cream bg-cream text-ink-900" : "border-cream/12 bg-cream/4 text-cream-300 hover:border-cream/30 hover:text-cream",
                  )}
                >
                  {one.label}
                </button>
              ))}
            </div>
            {(chosen === "child" || chosen === "threats") && <p className="mt-3 text-sm font-semibold leading-relaxed text-amber-soft">{danger}</p>}
          </fieldset>
          <div>
            <label htmlFor={wordsId} className="mb-2 block text-[15px] font-semibold">
              What happened? <span className="font-normal text-mute">You can leave this empty.</span>
            </label>
            <textarea
              id={wordsId}
              value={words}
              maxLength={WORDS_LIMIT}
              rows={3}
              onChange={(event) => setWords(event.target.value)}
              className="ui-well w-full resize-none rounded-xl border border-cream/12 bg-ink-900/70 px-4 py-3 text-sm leading-relaxed text-cream outline-none focus:border-cream/40"
            />
          </div>
          {who.canBlock && who.key && <Toggle label={`Block ${who.name} too`} description="They're taken off your friends and can't ask or write to you again." checked={block} onChange={setBlock} />}
          {problem && <Problem>{problem}</Problem>}
        </div>
      )}
    </Dialog>
  );
}

const Problem = ({ children }: { children: string }) => (
  <p role="alert" className="rounded-2xl border border-coral/25 bg-coral/10 px-4 py-3 text-sm font-semibold leading-relaxed text-coral">
    {children}
  </p>
);

import { Check, Copy, Download, Globe2, Link2, LoaderCircle, Pencil, Radar, Router, X } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { checkServerAddress, getPlayit, linkPlayit, onConnectionEntry, onPlayit, openExternal, setUpServerAddress, updateHostedServer } from "../../data/api";
import type { AddressCheck, HostedView, PlayitView } from "../../data/types";
import { cn } from "../../lib/cn";
import { inviteLink } from "../../lib/links";
import { useApp } from "../../state/AppContext";
import { CopyButton } from "../friends/CopyButton";
import { Button } from "../ui/Button";
import { PLAYIT_AGENTS } from "./describe";
import { MakeRoom, PlayitControls, RetryLine } from "./PlayitControls";

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));
const PLAYIT_DOWNLOAD = "https://playit.gg/download";

/** A value to copy, with what it is. */
export function CopyLine({ label, value, hint, link }: { label: string; value: string; hint?: ReactNode; /** A link that does the same, to send instead. */ link?: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="ui-well flex items-center gap-3 rounded-xl bg-ink-900/60 py-2 pl-3.5 pr-2">
      <div className="min-w-0 flex-1">
        <p className="text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">{label}</p>
        <code className="block truncate font-mono text-sm text-cream-200">{value}</code>
        {hint && <div className="mt-0.5 text-xs text-mute">{hint}</div>}
      </div>
      {link && <CopyButton value={link} label="Copy link" icon={Link2} className="h-8 rounded-lg px-3" />}
      <button
        type="button"
        onClick={() =>
          void navigator.clipboard.writeText(value).then(() => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1500);
          })
        }
        className="flex h-8 shrink-0 items-center gap-1.5 rounded-lg bg-cream px-3 text-xs font-bold text-ink-900"
      >
        {copied ? <Check size={13} aria-hidden="true" /> : <Copy size={13} aria-hidden="true" />}
        {copied ? "Copied" : "Copy"}
      </button>
    </div>
  );
}

/**
 * How people reach a server: the same network, and an address that works from anywhere. Tester
 * builds get that address from playit by themselves (approve once in the browser); public builds
 * walk you through playit's own app, then check what you paste.
 */
export function AddressPanel({ server, onChange }: { server: HostedView; onChange: (server: HostedView) => void }) {
  const { notify } = useApp();
  const [playit, setPlayit] = useState<PlayitView | null>(null);
  const [step, setStep] = useState<"idle" | "approving" | "making">("idle");
  // Where linking is on playit's side, and since when it's been waiting for approval.
  const [claim, setClaim] = useState<{ step: "visit" | "approve" | "approved"; since: number } | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const [editing, setEditing] = useState(false);
  const [checking, setChecking] = useState(false);
  const [check, setCheck] = useState<AddressCheck | null>(null);
  // Why getting the address didn't work, shown with Try again.
  const [failure, setFailure] = useState<string | null>(null);
  const making = useRef(false);
  const tried = useRef<string | null>(null);

  useEffect(() => {
    getPlayit().then(
      (found) => {
        setPlayit(found);
        // A link waiting for approval carries on in the background; show it after coming back.
        if (found.linking) setStep((current) => (current === "idle" ? "approving" : current));
      },
      () => setPlayit(null),
    );
  }, []);

  // playit's agent reconnects by itself: what it says lands in the connection log, and the
  // status line below follows it.
  useEffect(
    () =>
      onConnectionEntry((entry) => {
        if (entry.area === "playit") void getPlayit().then(setPlayit, () => undefined);
      }),
    [],
  );

  // While approving, the hint about a full playit account shows after a while.
  useEffect(() => {
    if (step !== "approving") return;
    const timer = window.setInterval(() => setNow(Date.now()), 5_000);
    return () => window.clearInterval(timer);
  }, [step]);

  const runCheck = async () => {
    setChecking(true);
    try {
      setCheck(await checkServerAddress(server.id));
    } catch (failure: unknown) {
      setCheck({ reachable: false, hint: message(failure) });
    } finally {
      setChecking(false);
    }
  };

  const makeAddress = async () => {
    if (making.current) return;
    making.current = true;
    setStep("making");
    setFailure(null);
    try {
      onChange(await setUpServerAddress(server.id));
      setCheck(null);
    } catch (failed: unknown) {
      setFailure(message(failed));
    } finally {
      making.current = false;
      setStep("idle");
    }
  };

  // Linked: a server without an address gets one by itself, as soon as its page opens (Wisp
  // also does it when the server starts, and for every server right after linking).
  const wantsAddress = playit?.builtIn === true && playit.linked && !playit.problem && !playit.overLimit && !server.address && !server.playitOff && !server.addressWentTo && server.addressRetryAt === null;
  useEffect(() => {
    if (!wantsAddress || tried.current === server.id) return;
    tried.current = server.id;
    void makeAddress();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [wantsAddress, server.id]);

  // Once you approve Wisp on playit's page, the address comes by itself.
  useEffect(
    () =>
      onPlayit((event) => {
        if (event.kind === "step") {
          setStep((current) => (current === "idle" ? "approving" : current));
          setClaim((current) => (current?.step === event.step ? current : { step: event.step, since: Date.now() }));
        } else if (event.kind === "linked") {
          setClaim(null);
          setPlayit((current) => (current ? { ...current, linked: true, linking: null, problem: null } : current));
          void makeAddress();
        } else {
          setClaim(null);
          setStep("idle");
          notify({ tone: "info", title: "playit wasn't linked", body: event.message });
        }
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [server.id],
  );

  /** playit.gg forgot this computer: start a fresh link. */
  const linkAgain = async () => {
    // The old link stays until the new one is there: if playit.gg turns out to know this computer
    // after all, nothing is approved again (each approval leaves another agent on the account).
    setStep("approving");
    try {
      await linkPlayit();
    } catch (failure: unknown) {
      setStep("idle");
      notify({ tone: "info", title: "Couldn't open playit", body: message(failure) });
    }
  };

  const getAddress = async () => {
    if (!playit?.linked) {
      setStep("approving");
      try {
        await linkPlayit();
      } catch (failure: unknown) {
        setStep("idle");
        notify({ tone: "info", title: "Couldn't open playit", body: message(failure) });
      }
      return;
    }
    await makeAddress();
  };

  const running = server.state === "running";
  // Asked for from here, or by Wisp in the background: either way, how it's going shows here.
  const asking = step === "making" || (step === "idle" && server.addressAsking && !server.address && !server.addressProblem);
  const trouble = step === "approving" ? null : ((playit?.linked ? server.addressProblem : null) ?? failure);
  // Wisp keeps this address itself: its tunnel follows the server's port.
  const kept = Boolean(server.tunnel) && playit?.builtIn === true && playit.linked;
  const portOff = kept && server.tunnelPort !== null && server.tunnelPort !== server.port;
  // What's wrong with the playit account itself, with what fixes it.
  const accountNote = !playit?.builtIn || !playit.linked
    ? null
    : playit.overLimit
      ? `Your playit account has more computers linked than its plan allows, so playit switched this one off. Remove an old one on playit.gg${playit.name ? `, and keep "${playit.name}": that's this computer` : ""}. Wisp carries on by itself after that.`
      : playit.unverified
        ? "Confirm your playit account's email (the link is in playit's email): until then playit makes no new addresses."
        : playit.guest
          ? "This computer is linked to a playit guest account, which playit can end, taking every address with it. Link again signed in to playit to keep them."
          : null;

  // playit.gg forgot this computer: an address it kept answers nobody until it's linked again.
  const cutOff = playit?.builtIn === true && Boolean(playit.problem) && Boolean(server.tunnel || server.address?.endsWith(".ply.gg") || server.address?.endsWith(".joinmc.link"));
  const approving = (
    <div className="flex flex-col gap-2 rounded-xl bg-ember/8 p-3 text-xs leading-relaxed text-ember-soft">
      <p className="flex items-center gap-2 font-bold">
        <LoaderCircle size={13} className="animate-spin" aria-hidden="true" />
        {claim?.step === "approved" ? "Approved. Finishing the link…" : claim?.step === "visit" ? "Open playit.gg's page in your browser to approve Wisp" : "Approve Wisp on playit.gg in your browser"}
      </p>
      <p className="text-cream-300">Sign in there (a playit account keeps the address for good; a guest link can end), or carry on as a guest. Wisp finishes the rest by itself.</p>
      {claim?.step === "approve" && now - claim.since > 90_000 && (
        <p className="text-cream-300">Still waiting? If playit.gg says your account has no room for another agent, remove an old one there (Agents), then open the page again.</p>
      )}
      <button type="button" onClick={() => void linkPlayit()} className="self-start font-bold text-cream underline-offset-2 hover:underline">
        Open the page again
      </button>
    </div>
  );

  return (
    <section className="wisp-surface flex flex-col gap-3 rounded-[24px] p-5">
      <h2 className="flex items-center gap-2 font-display text-lg font-bold">
        <Router size={18} className="text-ember-soft" aria-hidden="true" />
        Ways in
      </h2>
      <p className="text-sm leading-relaxed text-mute">Friends with Wisp just press Join. Wisp brings them the mods and their skin, whichever way below reaches you.</p>
      {server.code && (
        <CopyLine
          label="Wisp code"
          value={server.code}
          link={inviteLink(server.code)}
          hint={server.address || server.publicAddress ? "Anyone with Wisp joins with it, from Servers, Join with a code." : "Anyone with Wisp joins with it (from anywhere once it has an address below; on your network now)."}
        />
      )}
      {server.lanAddress && <CopyLine label="Same network" value={server.lanAddress} hint="For people on your Wi-Fi, from the game's Multiplayer screen." />}
      {server.publicAddress && <CopyLine label="Through your router" value={server.publicAddress} hint="Your router opened the port." />}

      {server.address && !editing ? (
        <>
          <CopyLine label="From anywhere" value={server.address} hint={cutOff || step === "approving" ? "Not working until playit is linked again." : "Works in any launcher. Only whitelisted players get in."} />
          {step === "approving" ? (
            approving
          ) : (
            cutOff && (
              <div className="flex flex-col items-start gap-2.5 rounded-xl bg-amber/8 p-3 text-xs leading-relaxed text-amber-soft">
                <p>{playit?.problem}</p>
                <Button icon={Globe2} className="h-9 px-4 text-xs" onClick={() => void linkAgain()}>
                  Link playit again
                </Button>
              </div>
            )
          )}
          {accountNote && <p className="rounded-xl bg-amber/8 p-3 text-xs leading-relaxed text-amber-soft">{accountNote}</p>}
          {kept && !cutOff && step !== "approving" && (
            <div className="flex flex-col gap-1 text-xs text-mute">
              {portOff ? (
                <p className="flex items-center gap-2 text-amber-soft">
                  <LoaderCircle size={12} className="animate-spin" aria-hidden="true" />
                  playit sends players to port {server.tunnelPort}, but the server is on {server.port}. Wisp is pointing it at {server.port}.
                </p>
              ) : (
                <p className="flex items-center gap-2">
                  <Check size={12} className="text-moss" aria-hidden="true" />
                  playit sends players to this computer, port {server.port}: the server's. Wisp keeps it that way.
                </p>
              )}
              {running && (
                <p className="flex items-center gap-2">
                  <span aria-hidden="true" className={cn("mx-[3px] size-1.5 rounded-full", playit?.connected ? "bg-moss" : "animate-pulse bg-amber")} />
                  {playit?.connected ? "playit is connected: players can come in through this address." : "Wisp is connecting to playit.gg again by itself. Players can't come in through this address until then."}
                </p>
              )}
            </div>
          )}
          <div className="flex flex-wrap items-center gap-2">
            <Button variant="secondary" className="h-9 px-4 text-xs" icon={checking ? undefined : Radar} onClick={() => void runCheck()} disabled={checking}>
              {checking ? "Checking…" : "Check it"}
            </Button>
            <button type="button" onClick={() => setEditing(true)} className="flex h-8 items-center gap-1.5 rounded-full px-2.5 text-xs font-bold text-mute transition-colors hover:text-cream">
              <Pencil size={12} aria-hidden="true" />
              {kept ? "Use my own address" : "Change"}
            </button>
          </div>
          {kept && running && !cutOff && playit && !playit.connected && <RetryLine at={playit.retryAt} asking={false} />}
          {check && (
            <p className={cn("rounded-xl p-3 text-xs leading-relaxed", check.reachable ? "bg-moss/10 text-moss-soft" : "bg-amber/8 text-amber-soft")}>
              {check.reachable ? "It answers from the internet, as a game would see it." : check.hint}
            </p>
          )}
          {kept && playit && <PlayitControls server={server} playit={playit} onChange={onChange} onOwn={() => setEditing(true)} onLinking={() => setStep("approving")} />}
        </>
      ) : editing || playit === null ? (
        <OwnAddress server={server} onChange={onChange} onDone={() => setEditing(false)} canCancel={editing} />
      ) : playit.builtIn ? (
        <div className="ui-well flex flex-col gap-3 rounded-2xl border border-cream/8 bg-ink-900/40 p-4">
          <p className="text-sm leading-relaxed text-cream-300">
            {playit.linked
              ? "A free address anyone can join from, through playit.gg. Wisp makes it and keeps it working by itself."
              : "Make this server joinable from anywhere, free, through playit.gg. Nothing to install: approve Wisp once in your browser, and Wisp makes and keeps every server's address by itself from then on."}
          </p>
          {accountNote && <p className="rounded-xl bg-amber/8 p-3 text-xs leading-relaxed text-amber-soft">{accountNote}</p>}
          {server.addressWentTo && step === "idle" && (
            <p className="rounded-xl bg-amber/8 p-3 text-xs leading-relaxed text-amber-soft">
              Your playit account had room for no more addresses, so this server (stopped at the time) gave its address to {server.addressWentTo}. It gets one again
              when it starts, from whichever server has been stopped longest.
            </p>
          )}
          {server.lostAddress && !playit.problem && (
            <p className="text-xs leading-relaxed text-mute">
              Its old address, {server.lostAddress}, stopped working{server.playitOff ? "." : ". Wisp is getting it another."}
            </p>
          )}
          {trouble && !playit.problem && !playit.overLimit && <p className="rounded-xl bg-amber/8 p-3 text-xs leading-relaxed text-amber-soft">{trouble}</p>}
          {playit.overLimit && (
            <Button icon={Globe2} onClick={() => void openExternal(PLAYIT_AGENTS)} className="self-start">
              Open playit.gg's computers
            </Button>
          )}
          {trouble && server.accountFull && !playit.problem && <MakeRoom server={server} room />}
          {trouble && !playit.problem && <RetryLine at={server.addressRetryAt ?? (playit.overLimit ? playit.retryAt : null)} asking={asking || server.addressAsking} onNow={() => void getAddress()} />}
          {playit.problem && step === "idle" && (
            <div className="flex flex-col items-start gap-2.5 rounded-xl bg-amber/8 p-3 text-xs leading-relaxed text-amber-soft">
              <p>{playit.problem}</p>
              <Button icon={Globe2} className="h-9 px-4 text-xs" onClick={() => void linkAgain()}>
                Link playit again
              </Button>
            </div>
          )}
          {step === "approving" ? (
            approving
          ) : (
            // While Wisp tries by itself, the line above has the button.
            !(trouble && (server.addressRetryAt !== null || server.addressAsking)) &&
            !playit.problem &&
            !playit.overLimit && (
              <Button onClick={() => void getAddress()} disabled={asking} icon={asking ? undefined : Globe2} className="self-start">
                {asking ? "Getting the address from playit…" : !playit.linked ? "Make it public" : trouble ? "Try again" : "Create the address"}
              </Button>
            )
          )}
          {playit.linked ? (
            <PlayitControls server={server} playit={playit} onChange={onChange} onOwn={() => setEditing(true)} onLinking={() => setStep("approving")} />
          ) : (
            <button type="button" onClick={() => setEditing(true)} className="self-start text-xs font-bold text-mute transition-colors hover:text-cream">
              I have my own address
            </button>
          )}
        </div>
      ) : (
        <PlayitGuide server={server} onChange={onChange} onOwn={() => setEditing(true)} />
      )}
      {!running && server.address && <p className="text-xs text-mute-2">The address answers while the server runs.</p>}
    </section>
  );
}

/** Public builds: playit's own app, step by step, then the address it gives. */
function PlayitGuide({ server, onChange, onOwn }: { server: HostedView; onChange: (server: HostedView) => void; onOwn: () => void }) {
  return (
    <div className="ui-well flex flex-col gap-3 rounded-2xl border border-cream/8 bg-ink-900/40 p-4">
      <p className="text-sm leading-relaxed text-cream-300">For an address anyone can join from, even when your router is strict: playit.gg gives one free. Four steps, once.</p>
      <ol className="flex flex-col gap-3 text-sm">
        <GuideStep n={1} title="Get playit">
          <Button variant="secondary" icon={Download} onClick={() => void openExternal(PLAYIT_DOWNLOAD)} className="mt-1.5 h-9 self-start px-4 text-xs">
            Download playit
          </Button>
        </GuideStep>
        <GuideStep n={2} title="Open it and sign in">
          <p className="text-xs leading-relaxed text-mute">It opens playit.gg in your browser. A guest account works.</p>
        </GuideStep>
        <GuideStep n={3} title="Add a tunnel for this server">
          <p className="mb-1.5 text-xs leading-relaxed text-mute">Pick Minecraft Java, and point it at this computer:</p>
          <div className="flex flex-col gap-1.5">
            <CopyLine label="Local address" value="127.0.0.1" />
            <CopyLine label="Local port" value={String(server.port)} />
          </div>
        </GuideStep>
        <GuideStep n={4} title="Paste the address playit shows">
          <OwnAddress server={server} onChange={onChange} placeholder="name.gl.joinmc.link" compact />
        </GuideStep>
      </ol>
      <button type="button" onClick={onOwn} className="self-start text-xs font-bold text-mute transition-colors hover:text-cream">
        I have my own address
      </button>
    </div>
  );
}

function GuideStep({ n, title, children }: { n: number; title: string; children: React.ReactNode }) {
  return (
    <li className="flex gap-3">
      <span className="grid size-6 shrink-0 place-items-center rounded-full bg-cream/10 font-display text-xs font-bold text-cream-200">{n}</span>
      <div className="flex min-w-0 flex-1 flex-col">
        <p className="font-bold text-cream-200">{title}</p>
        {children}
      </div>
    </li>
  );
}

/** Typing in an address: playit's, or your own (a forwarded port, a domain). */
function OwnAddress({
  server,
  onChange,
  onDone,
  canCancel = false,
  placeholder = "play.example.com",
  compact = false,
}: {
  server: HostedView;
  onChange: (server: HostedView) => void;
  onDone?: () => void;
  canCancel?: boolean;
  placeholder?: string;
  compact?: boolean;
}) {
  const { notify } = useApp();
  const [value, setValue] = useState(server.address ?? "");
  const [saving, setSaving] = useState(false);
  const save = async (address: string) => {
    setSaving(true);
    try {
      onChange(await updateHostedServer(server.id, { address }));
      onDone?.();
    } catch (failure: unknown) {
      notify({ tone: "info", title: "Couldn't use that address", body: message(failure) });
    } finally {
      setSaving(false);
    }
  };
  return (
    <form
      className={cn("flex flex-col gap-2", !compact && "rounded-2xl border border-cream/8 bg-ink-900/40 p-4")}
      onSubmit={(event) => {
        event.preventDefault();
        void save(value.trim());
      }}
    >
      {!compact && <p className="text-sm leading-relaxed text-cream-300">The address people use to reach this computer: a playit tunnel's, a forwarded port, or your own domain.</p>}
      <div className={cn("flex gap-2", compact && "flex-col")}>
        <input
          value={value}
          onChange={(event) => setValue(event.target.value)}
          placeholder={placeholder}
          spellCheck={false}
          aria-label="The server's address"
          className="h-9 min-w-0 flex-1 rounded-xl border border-cream/10 bg-ink-900 px-3 font-mono text-sm text-cream outline-none transition-colors placeholder:text-mute-2 focus:border-cream/30"
        />
        <Button type="submit" icon={saving ? undefined : Check} className={cn("h-9 px-4 text-xs", compact && "self-start")} disabled={saving || value.trim() === (server.address ?? "")}>
          {saving ? "Saving…" : "Save"}
        </Button>
      </div>
      {(canCancel || server.address) && (
        <div className="flex gap-3">
          {canCancel && (
            <button type="button" onClick={onDone} className="text-xs font-bold text-mute transition-colors hover:text-cream">
              Cancel
            </button>
          )}
          {server.address && (
            <button type="button" onClick={() => void save("")} className="flex items-center gap-1 text-xs font-bold text-mute transition-colors hover:text-coral">
              <X size={12} aria-hidden="true" />
              Remove the address
            </button>
          )}
        </div>
      )}
    </form>
  );
}

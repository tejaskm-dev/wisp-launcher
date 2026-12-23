import { ChevronDown, LoaderCircle, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useId, useState, type ReactNode } from "react";
import { getPlayitAccount, leaveServerPrivate, linkPlayit, openExternal, reconnectPlayit, removePlayitTunnel, renewServerAddress, unlinkPlayit } from "../../data/api";
import type { HostedView, PlayitAccount, PlayitTunnel, PlayitView } from "../../data/types";
import { cn } from "../../lib/cn";
import { useNow } from "../../lib/hooks";
import { useApp } from "../../state/AppContext";
import { Button } from "../ui/Button";
import { PLAYIT_AGENTS, retryIn } from "./describe";

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));

/** When Wisp tries again by itself, counting down, with a button for not waiting. */
export function RetryLine({ at, asking, onNow, className }: { at: number | null; asking: boolean; onNow?: () => void; className?: string }) {
  const now = useNow(1_000);
  if (!asking && at === null) return null;
  return (
    <div role="status" className={cn("flex items-center gap-2.5 text-xs font-bold text-cream-300", className)}>
      {asking ? <LoaderCircle size={14} className="animate-spin text-ember-soft" aria-hidden="true" /> : <RefreshCw size={14} className="text-ember-soft" aria-hidden="true" />}
      <span className="tabular-nums">{asking || at === null ? "Trying now…" : retryIn(at, now)}</span>
      {onNow && !asking && (
        <button type="button" onClick={onNow} className="rounded-full border border-cream/20 px-3 py-1 text-cream transition-colors hover:border-cream/45 hover:bg-cream/8">
          Try now
        </button>
      )}
    </div>
  );
}

const USED_FOR: Record<PlayitTunnel["kind"], string> = { minecraft: "", phones: "for phones", voice: "for voice chat", other: "not for Minecraft" };

/** Whose a tunnel is, as somebody deciding whether it can go would ask. */
function belongs(tunnel: PlayitTunnel, server: string): string {
  const used = USED_FOR[tunnel.kind];
  const whose = tunnel.server
    ? tunnel.server === server
      ? "Used by this server"
      : `Used by your server ${tunnel.server}`
    : tunnel.here
      ? "On this computer, but no server uses it"
      : tunnel.computer
        ? `Another computer or an old link (${tunnel.computer})`
        : "No computer uses it";
  return [whose, used].filter(Boolean).join(", ");
}

/**
 * What's on the playit account, each with a way to remove it: room is made without leaving Wisp.
 * `room`: only what takes the room a server's address needs (voice chat has room of its own).
 */
export function MakeRoom({ server, room = false }: { server: HostedView; room?: boolean }) {
  const { notify } = useApp();
  const [account, setAccount] = useState<PlayitAccount | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [asking, setAsking] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const load = useCallback(
    () =>
      getPlayitAccount().then(
        (found) => {
          setAccount(found);
          setFailure(null);
        },
        (failed: unknown) => setFailure(message(failed)),
      ),
    [],
  );
  // Read again whenever this server's address moves on: something there changed.
  useEffect(() => void load(), [load, server.address, server.addressProblem]);

  const remove = async (tunnel: PlayitTunnel) => {
    setRemoving(tunnel.id);
    try {
      await removePlayitTunnel(tunnel.id);
    } catch (failed: unknown) {
      notify({ tone: "info", title: "Wisp couldn't remove it", body: `${message(failed)} You can remove it on playit.gg, under Tunnels.` });
    } finally {
      setRemoving(null);
      setAsking(null);
      void load();
    }
  };

  if (failure) return <p className="text-xs leading-relaxed text-mute">{failure}</p>;
  if (!account) return <p className="text-xs text-mute">Reading your playit account…</p>;
  const tunnels = room ? account.tunnels.filter((tunnel) => tunnel.kind !== "voice" && tunnel.address) : account.tunnels;
  return (
    <div className="flex flex-col gap-2">
      <p className="text-xs text-mute">
        {account.used} of {account.allowed} addresses used{account.name ? `. This computer is "${account.name}" there.` : "."}
      </p>
      {tunnels.length > 0 && (
        <ul className="flex flex-col divide-y divide-cream/8 overflow-hidden rounded-xl border border-cream/10">
          {tunnels.map((tunnel) => (
            <li key={tunnel.id} className="flex flex-wrap items-center gap-x-3 gap-y-2 px-3 py-2.5">
              <div className="min-w-0 flex-1">
                <p className="truncate text-sm font-bold text-cream-200">{tunnel.name || "A tunnel without a name"}</p>
                <p className="text-xs leading-relaxed text-mute">{belongs(tunnel, server.name)}</p>
                <p className="truncate font-mono text-[11px] text-mute-2">{tunnel.address ?? "Waiting for an address"}</p>
              </div>
              {asking === tunnel.id ? (
                <span className="flex items-center gap-2 text-xs font-bold">
                  <button type="button" disabled={removing !== null} onClick={() => void remove(tunnel)} className="rounded-full bg-coral/15 px-3 py-1.5 text-coral transition-colors hover:bg-coral/25">
                    {removing === tunnel.id ? "Removing…" : tunnel.address ? "Remove, its address stops working" : "Remove"}
                  </button>
                  <button type="button" onClick={() => setAsking(null)} className="px-1 py-1.5 text-mute transition-colors hover:text-cream">
                    Keep
                  </button>
                </span>
              ) : (
                <button type="button" onClick={() => setAsking(tunnel.id)} className="rounded-full border border-cream/15 px-3 py-1.5 text-xs font-bold text-cream-300 transition-colors hover:border-coral/50 hover:text-coral">
                  Remove
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function Control({ title, says, children }: { title: string; says: string; children: ReactNode }) {
  return (
    <li className="flex flex-wrap items-center gap-x-4 gap-y-2 py-3">
      <div className="min-w-48 flex-1">
        <p className="text-sm font-bold text-cream-200">{title}</p>
        <p className="text-xs leading-relaxed text-mute">{says}</p>
      </div>
      {children}
    </li>
  );
}

/** The player's own hand on what Wisp otherwise does by itself, tucked away until it's wanted. */
export function PlayitControls({ server, playit, onChange, onOwn, onLinking }: { server: HostedView; playit: PlayitView; onChange: (server: HostedView) => void; onOwn: () => void; onLinking: () => void }) {
  const { notify } = useApp();
  const id = useId();
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [sure, setSure] = useState<"renew" | "relink" | null>(null);
  const [account, setAccount] = useState(false);
  const run = async (what: string, action: () => Promise<unknown>, failed: string) => {
    setBusy(what);
    setSure(null);
    try {
      await action();
    } catch (failure: unknown) {
      notify({ tone: "info", title: failed, body: message(failure) });
    } finally {
      setBusy(null);
    }
  };
  const small = "h-9 px-4 text-xs";
  return (
    <div className="border-t border-cream/8 pt-2">
      <button type="button" aria-expanded={open} aria-controls={id} onClick={() => setOpen((now) => !now)} className="flex items-center gap-1.5 py-1 text-xs font-bold text-mute transition-colors hover:text-cream">
        <ChevronDown size={14} className={cn("transition-transform duration-200", open && "rotate-180")} aria-hidden="true" />
        Do it yourself
      </button>
      {open && (
        <ul id={id} className="flex flex-col divide-y divide-cream/8">
          <Control title="Connect to playit.gg again" says="If friends can't get in though everything here looks right. Anyone playing through playit drops for a moment.">
            <Button variant="secondary" className={small} disabled={busy !== null} onClick={() => void run("reconnect", reconnectPlayit, "Couldn't connect to playit.gg")}>
              {busy === "reconnect" ? "Connecting…" : "Reconnect"}
            </Button>
          </Control>
          <Control title="Get a different address" says={server.address ? "The one it has now stops working for good. Friends with Wisp find the new one by themselves." : "Asks playit for a new one from scratch."}>
            <Button
              variant={sure === "renew" ? "primary" : "secondary"}
              className={small}
              disabled={busy !== null}
              onClick={() => (server.address && sure !== "renew" ? setSure("renew") : void run("renew", async () => onChange(await renewServerAddress(server.id)), "No new address yet"))}
            >
              {busy === "renew" ? "Getting it…" : sure === "renew" ? "Yes, replace it" : "New address"}
            </Button>
          </Control>
          {!server.accountFull && <Control title="What's on your playit account" says="Every address it has, from this computer and others. Remove what you don't need.">
            <Button variant="secondary" className={small} onClick={() => setAccount((now) => !now)}>
              {account ? "Hide" : "Show"}
            </Button>
            {account && (
              <div className="w-full">
                <MakeRoom server={server} />
                <p className="mt-2 text-xs leading-relaxed text-mute">
                  Old computers are removed on playit.gg.{" "}
                  <button type="button" onClick={() => void openExternal(PLAYIT_AGENTS)} className="font-bold text-cream-300 underline-offset-2 hover:underline">
                    Open its list of agents
                  </button>
                  {playit.name && `, and keep "${playit.name}": that's this one`}.
                </p>
              </div>
            )}
          </Control>}
          <Control title="Use another playit account" says="Opens playit.gg to approve this computer there. Servers here get new addresses.">
            <Button
              variant={sure === "relink" ? "primary" : "secondary"}
              className={small}
              disabled={busy !== null}
              onClick={() =>
                sure !== "relink"
                  ? setSure("relink")
                  : void run(
                      "relink",
                      async () => {
                        await unlinkPlayit();
                        onLinking();
                        await linkPlayit();
                      },
                      "Couldn't open playit.gg",
                    )
              }
            >
              {sure === "relink" ? "Yes, link another" : "Switch account"}
            </Button>
          </Control>
          <Control title="Type in an address of your own" says="A port you forwarded, or a domain. Wisp then leaves playit out of it.">
            <Button variant="secondary" className={small} onClick={onOwn}>
              Enter it
            </Button>
          </Control>
          {!server.playitOff && (
            <Control title="Keep this server private" says="No public address, and Wisp stops asking for one until you want it again.">
              <Button variant="secondary" className={small} disabled={busy !== null} onClick={() => void run("private", async () => onChange(await leaveServerPrivate(server.id)), "Couldn't change it")}>
                {busy === "private" ? "Stopping…" : "Make it private"}
              </Button>
            </Control>
          )}
        </ul>
      )}
    </div>
  );
}

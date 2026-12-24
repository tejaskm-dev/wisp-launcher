import { Ban, LoaderCircle, Play, RefreshCw, RotateCcw, Send, ShieldCheck, Smartphone, Square, UserMinus, UserPlus, Undo2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { getModeratedServers, moderateServer, onSocialChange } from "../../data/api";
import type { ModAction, ModeratedServer, ModView, RolePower } from "../../data/types";
import { cn } from "../../lib/cn";
import { useApp } from "../../state/AppContext";
import { requestFriendsView } from "../../state/friendsNav";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { Select } from "../ui/Select";
import { onPhone, playerLabel } from "./describe";

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));

/** Powers that work from here (the others are for in the game). */
const FROM_HERE: RolePower[] = ["operator", "kick", "ban", "whitelist", "wisp-console", "wisp-power"];
/** How often a server listed here is asked how it is. */
const LOOK_EVERY = 60_000;

/** Friends' servers we have a role on: on the Servers page, with the ones hosted here. */
export function ModerateSection() {
  const [servers, setServers] = useState<ModeratedServer[]>([]);
  const [open, setOpen] = useState<ModeratedServer | null>(null);
  // As it is now, not as it was when it was opened.
  const managing = open && (servers.find((server) => server.host === open.host && server.serverId === open.serverId) ?? open);
  useEffect(() => {
    let active = true;
    const load = () => void getModeratedServers().then((found) => active && setServers(found), () => undefined);
    load();
    const stop = onSocialChange(load);
    return () => {
      active = false;
      stop();
    };
  }, []);
  if (servers.length === 0) return null;
  return (
    <section className="flex flex-col gap-3">
      <h2 className="text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">Friends' servers you help run</h2>
      <ul className="grid gap-3 xl:grid-cols-2">
        {servers.map((server) => (
          <li key={`${server.host}/${server.serverId}`} className="flex">
            <ModeratedCard server={server} onManage={() => setOpen(server)} />
          </li>
        ))}
      </ul>
      {managing && <ModerateDialog server={managing} onClose={() => setOpen(null)} />}
    </section>
  );
}

/** One of them: how it is now, a way in, and what our role lets us do from here. */
function ModeratedCard({ server, onManage }: { server: ModeratedServer; onManage: () => void }) {
  const { navigate } = useApp();
  const { host, serverId, hostOn } = server;
  // Null while the host's Wisp hasn't answered; "away" when it didn't.
  const [view, setView] = useState<ModView | "away" | null>(null);
  useEffect(() => {
    let active = true;
    const look = () => void moderateServer(host, serverId, { kind: "look" }).then((found) => active && setView(found), () => active && setView("away"));
    look();
    const timer = window.setInterval(look, LOOK_EVERY);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [host, serverId, hostOn]);
  const running = view !== null && view !== "away" && view.state === "running";
  const state = view === null || view === "away" ? (!hostOn ? `${server.hostName} isn't on Wisp right now` : view ? `${server.hostName}'s Wisp isn't answering` : "Checking") : `${STATE_WORDS[view.state]}${running ? ` · ${view.players.length} of ${view.maxPlayers} on` : ""}`;
  return (
    <article className="wisp-card ui-card flex min-w-0 flex-1 flex-wrap items-center gap-4 rounded-[22px] border border-cream/10 bg-ink-900/40 p-4">
      <span className="grid size-11 shrink-0 place-items-center rounded-2xl bg-cream/8 text-cream-300">
        <ShieldCheck size={20} aria-hidden="true" />
      </span>
      <div className="min-w-[160px] flex-1">
        <h3 className="truncate font-display text-[15px] font-bold">{server.serverName}</h3>
        <p className="truncate text-xs text-mute">
          {server.hostName}'s server · You're {server.role}
        </p>
        <p className={cn("mt-1 flex items-center gap-1.5 text-xs font-bold", running ? "text-moss" : "text-mute")}>
          <span aria-hidden="true" className={cn("size-1.5 rounded-full", running ? "bg-moss" : "bg-mute-2")} />
          <span className="truncate">{state}</span>
        </p>
      </div>
      <div className="flex shrink-0 items-center gap-2">
        {server.powers.some((power) => FROM_HERE.includes(power)) && (
          <Button variant="secondary" icon={ShieldCheck} className="h-9 px-4 text-xs" onClick={onManage}>
            Manage
          </Button>
        )}
        <Button icon={Play} className="h-9 px-4 text-xs" disabled={!running} onClick={() => {
            requestFriendsView({ join: { code: host, serverId } });
            navigate("friends");
          }}>
          Join
        </Button>
      </div>
    </article>
  );
}

const STATE_WORDS: Record<ModView["state"], string> = {
  stopped: "Stopped",
  preparing: "Getting ready",
  starting: "Starting",
  running: "Running",
  stopping: "Stopping",
  crashed: "Stopped by itself",
};

/** A friend's server, run from here as far as our role goes. Every action asks the host's Wisp. */
function ModerateDialog({ server, onClose }: { server: ModeratedServer; onClose: () => void }) {
  const { notify } = useApp();
  const [view, setView] = useState<ModView | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [plays, setPlays] = useState<"computer" | "phone">("computer");
  const [command, setCommand] = useState("");
  const consoleEnd = useRef<HTMLDivElement>(null);

  const ask = useCallback(
    async (action: ModAction, label: string | null) => {
      setBusy(label ?? "look");
      try {
        const answer = await moderateServer(server.host, server.serverId, action);
        setView(answer);
        setFailure(null);
        if (label) notify({ tone: "success", title: label });
        return true;
      } catch (problem: unknown) {
        if (label) notify({ tone: "info", title: "Couldn't do that", body: message(problem) });
        else setFailure(message(problem));
        return false;
      } finally {
        setBusy(null);
      }
    },
    [server.host, server.serverId, notify],
  );

  // How it is now, and again every 15 seconds while this is open.
  useEffect(() => {
    void ask({ kind: "look" }, null);
    const timer = window.setInterval(() => void ask({ kind: "look" }, null), 15_000);
    return () => window.clearInterval(timer);
  }, [ask, server.hostOn]);
  useEffect(() => consoleEnd.current?.scrollIntoView({ block: "end" }), [view?.console.length]);

  const powers = view?.powers ?? server.powers;
  const may = (power: RolePower) => powers.includes(power) || (powers.includes("operator") && power !== "wisp-console" && power !== "wisp-power");
  const running = view?.state === "running";
  const stopped = view?.state === "stopped" || view?.state === "crashed";
  const phone = plays === "phone" && view?.phones === true;

  const addToWhitelist = (event: FormEvent) => {
    event.preventDefault();
    const typed = name.trim();
    const who = phone ? `.${typed.replace(/^\./, "")}` : typed;
    if (typed) void ask({ kind: "whitelist", name: who, add: true }, `Added ${playerLabel(who)} to the whitelist`).then((done) => done && setName(""));
  };
  const run = (event: FormEvent) => {
    event.preventDefault();
    const typed = command.trim();
    if (typed) void ask({ kind: "command", command: typed }, null).then((done) => done && setCommand(""));
  };

  return (
    <Dialog
      open
      wide
      onClose={onClose}
      title={server.serverName}
      description={`${server.hostName}'s server. You're ${view?.role ?? server.role}: what you do here, ${server.hostName}'s Wisp does on the server.`}
      footer={
        <Button variant="secondary" onClick={onClose}>
          Done
        </Button>
      }
    >
      <div className="flex flex-col gap-5">
        <div className="flex flex-wrap items-center gap-3">
          <span className={cn("flex items-center gap-2 text-sm font-bold", running ? "text-moss" : "text-mute")}>
            <span aria-hidden="true" className={cn("size-2 rounded-full", running ? "bg-moss" : "bg-mute-2")} />
            {view ? `${STATE_WORDS[view.state]}${running ? ` · ${view.players.length} of ${view.maxPlayers} on` : ""}` : !server.hostOn ? "Not on right now" : failure ? "Can't reach it" : "Asking…"}
          </span>
          <span className="flex-1" />
          {powers.includes("wisp-power") && view && (
            <>
              {stopped ? (
                <Button icon={Play} className="h-9 px-4 text-xs" disabled={busy !== null} onClick={() => void ask({ kind: "start" }, "Starting it")}>
                  Start
                </Button>
              ) : (
                <>
                  <Button variant="secondary" icon={RotateCcw} className="h-9 px-4 text-xs" disabled={busy !== null || !running} onClick={() => void ask({ kind: "restart" }, "Restarting it")}>
                    Restart
                  </Button>
                  <Button variant="secondary" icon={Square} className="h-9 px-4 text-xs" disabled={busy !== null} onClick={() => void ask({ kind: "stop" }, "Stopping it")}>
                    Stop
                  </Button>
                </>
              )}
            </>
          )}
          <button
            type="button"
            aria-label="Ask again"
            onClick={() => void ask({ kind: "look" }, null)}
            disabled={busy !== null}
            className="grid size-9 place-items-center rounded-xl border border-cream/12 text-cream-300 transition-colors hover:border-cream/35 hover:text-cream disabled:opacity-50"
          >
            {busy === "look" ? <LoaderCircle size={14} className="animate-spin" aria-hidden="true" /> : <RefreshCw size={14} aria-hidden="true" />}
          </button>
        </div>
        {!view &&
          (server.hostOn ? (
            failure && <p className="rounded-xl bg-coral/10 px-3.5 py-2.5 text-sm text-coral">{failure}</p>
          ) : (
            <p className="rounded-xl bg-cream/6 px-3.5 py-2.5 text-sm text-cream-300">
              {server.hostName} isn't on right now. This server is on their computer, so it can be reached once Wisp is open there. It shows up here by itself when they're back.
            </p>
          ))}

        {view && (
          <section className="flex flex-col gap-2">
            <h3 className="text-[13px] font-semibold text-mute">Online now</h3>
            {view.players.length === 0 ? (
              <p className="text-sm text-mute">{running ? "Nobody's on." : "Nobody: it isn't running."}</p>
            ) : (
              <ul className="flex flex-col divide-y divide-cream/7">
                {view.players.map((player) => (
                  <li key={player} className="flex items-center gap-3 py-2">
                    <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-cream/8 font-display text-sm font-bold text-cream-300">{player.charAt(0).toUpperCase()}</span>
                    <span className="min-w-0 flex-1 truncate text-sm font-bold">{player}</span>
                    {may("kick") && (
                      <Button variant="secondary" icon={UserMinus} className="h-8 px-3 text-xs" disabled={busy !== null} onClick={() => void ask({ kind: "kick", name: player }, `Kicked ${player}`)}>
                        Kick
                      </Button>
                    )}
                    {may("ban") && (
                      <Button variant="secondary" icon={Ban} className="h-8 px-3 text-xs" disabled={busy !== null} onClick={() => void ask({ kind: "ban", name: player }, `Banned ${player}`)}>
                        Ban
                      </Button>
                    )}
                  </li>
                ))}
              </ul>
            )}
          </section>
        )}

        {view && may("whitelist") && (
          <section className="flex flex-col gap-2">
            <h3 className="text-[13px] font-semibold text-mute">Whitelist</h3>
            <form onSubmit={addToWhitelist} className="flex gap-2">
              <label className="ui-field flex h-10 min-w-0 flex-1 items-center rounded-xl border border-cream/12 bg-ink-900/60 px-3 focus-within:border-cream/35">
                <span className="sr-only">{phone ? "Their gamertag" : "Minecraft name"}</span>
                <input value={name} maxLength={phone ? 20 : 16} onChange={(event) => setName(event.target.value)} placeholder={phone ? "Their gamertag" : "Minecraft name"} spellCheck={false} className="min-w-0 flex-1 bg-transparent text-sm text-cream outline-none placeholder:text-mute-2" />
              </label>
              {view.phones && (
                <div className="w-40">
                  <Select
                    label="Plays on"
                    value={plays}
                    options={[
                      { value: "computer", label: "On a computer" },
                      { value: "phone", label: "On a phone" },
                    ]}
                    onChange={(on) => setPlays(on as "computer" | "phone")}
                  />
                </div>
              )}
              <Button type="submit" variant="secondary" icon={UserPlus} disabled={!name.trim() || busy !== null}>
                Add
              </Button>
            </form>
            <div className="flex flex-wrap gap-1.5">
              {view.whitelist.map((player) => (
                <span key={player} className="flex items-center gap-1 rounded-full bg-cream/8 py-1 pl-2.5 pr-1 text-xs font-bold text-cream-300">
                  {onPhone(player) && <Smartphone size={11} className="text-mute" aria-label="Plays on a phone" />}
                  {playerLabel(player)}
                  <button type="button" aria-label={`Take ${playerLabel(player)} off the whitelist`} disabled={busy !== null} onClick={() => void ask({ kind: "whitelist", name: player, add: false }, `Took ${playerLabel(player)} off the whitelist`)} className="grid size-5 place-items-center rounded-full hover:bg-cream/10 hover:text-cream">
                    <UserMinus size={11} aria-hidden="true" />
                  </button>
                </span>
              ))}
            </div>
          </section>
        )}

        {view && may("ban") && view.banned.length > 0 && (
          <section className="flex flex-col gap-2">
            <h3 className="text-[13px] font-semibold text-mute">Banned</h3>
            <ul className="flex flex-col divide-y divide-cream/7">
              {view.banned.map((player) => (
                <li key={player} className="flex items-center gap-3 py-2">
                  <span className="min-w-0 flex-1 truncate text-sm font-bold">{player}</span>
                  <Button variant="secondary" icon={Undo2} className="h-8 px-3 text-xs" disabled={busy !== null} onClick={() => void ask({ kind: "pardon", name: player }, `Unbanned ${player}`)}>
                    Unban
                  </Button>
                </li>
              ))}
            </ul>
          </section>
        )}

        {view && powers.includes("wisp-console") && (
          <section className="flex flex-col gap-2">
            <h3 className="text-[13px] font-semibold text-mute">Console</h3>
            <div className="ui-well max-h-64 overflow-y-auto rounded-xl bg-ink-950/70 p-3 font-mono text-[12px] leading-relaxed text-cream-200">
              {view.console.length === 0 ? <p className="text-mute">{running ? "Nothing yet." : "The console fills in while it runs."}</p> : view.console.map((line, index) => <p key={index}>{line}</p>)}
              <div ref={consoleEnd} />
            </div>
            <form onSubmit={run} className="flex gap-2">
              <label className="ui-field flex h-10 min-w-0 flex-1 items-center rounded-xl border border-cream/12 bg-ink-900/60 px-3 font-mono focus-within:border-cream/35">
                <span className="sr-only">Command</span>
                <span className="mr-1 text-mute">/</span>
                <input value={command} maxLength={256} onChange={(event) => setCommand(event.target.value)} placeholder="say Back in five" spellCheck={false} disabled={!running} className="min-w-0 flex-1 bg-transparent text-sm text-cream outline-none placeholder:text-mute-2" />
              </label>
              <Button type="submit" variant="secondary" icon={Send} disabled={!command.trim() || busy !== null || !running}>
                Run
              </Button>
            </form>
          </section>
        )}
      </div>
    </Dialog>
  );
}

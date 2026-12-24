import { AlertTriangle, AudioLines, Ban, Crown, Globe2, LoaderCircle, MoreHorizontal, PackageMinus, Send, Settings2, Smartphone, Undo2, UserMinus, UserPlus, Users } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { dismissVoiceChat, getPlayit, getReceivedReports, getServerProperties, getSocial, inviteToServer, linkPlayit, onConnectionEntry, onPlayit, putBackServerMod, sendServerCommand, setServerPlayer, setServerProperties, setUpServerAddress, setUpVoiceChat } from "../../data/api";
import type { HostedView, PlayitView, ReceivedReport, SocialView } from "../../data/types";
import { cn } from "../../lib/cn";
import { timeAgo } from "../../lib/format";
import { inviteLink } from "../../lib/links";
import { useApp } from "../../state/AppContext";
import { Button } from "../ui/Button";
import { Chips } from "../ui/Chips";
import { ContextMenu, type MenuAt } from "../ui/ContextMenu";
import { Panel } from "../ui/Page";
import { Skeleton } from "../ui/Skeleton";
import { Toggle } from "../ui/Toggle";
import { CopyLine } from "./AddressPanel";
import { missingAddress, playerLabel, playitWorks } from "./describe";
import { RetryLine } from "./PlayitControls";
import { PhonesSwitch, PhonesTile, useLetIn } from "./Phones";

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));

/** The server page's sections; Home links to the others. */
export type ServerTab = "home" | "players" | "content" | "world" | "look" | "console" | "connections" | "settings";

/** playit on this computer, kept current. */
function usePlayit() {
  const [playit, setPlayit] = useState<PlayitView | null>(null);
  useEffect(() => {
    let active = true;
    const load = () => void getPlayit().then((found) => active && setPlayit(found), () => undefined);
    load();
    const stop = onPlayit(load);
    // Its agent coming and going only shows in the connection log.
    const stopEntries = onConnectionEntry((entry) => {
      if (entry.area === "playit") load();
    });
    return () => {
      active = false;
      stop();
      stopEntries();
    };
  }, []);
  return playit;
}

/** Has playit make the server's address now (or try again), and says how it went. */
function useMakeAddress(server: HostedView, onChange: (server: HostedView) => void) {
  const { notify } = useApp();
  const [making, setMaking] = useState(false);
  const make = async () => {
    if (making) return;
    setMaking(true);
    try {
      const updated = await setUpServerAddress(server.id);
      onChange(updated);
      notify({ tone: "success", title: `${server.name} has its address`, body: updated.address });
    } catch (failure: unknown) {
      notify({ tone: "info", title: "playit didn't make the address", body: message(failure) });
    } finally {
      setMaking(false);
    }
  };
  return { making, make };
}

/** Every state a missing address can be in, as its tile says it, and what a click does. */
const MISSING: Record<ReturnType<typeof missingAddress>, { says: string; stopped?: string; action: string }> = {
  asking: { says: "Getting the address…", action: "Details" },
  full: { says: "Your playit account is full", action: "Make room" },
  stuck: { says: "playit didn't make it yet", action: "Try now" },
  missing: { says: "No address yet", stopped: "Gets its address when it starts", action: "Create it" },
  given: { says: "Gets one again when it starts", action: "Details" },
  setup: { says: "Not public yet", action: "Make it public" },
};

/**
 * Every way in, side by side under the header: the Wisp code, the address on this network, the
 * one from anywhere (with playit's state), each ready to copy. A server without that one makes
 * it from here; linking playit in the first place is on Connections.
 */
export function JoinStrip({ server, onChange, onOpen }: { server: HostedView; onChange: (server: HostedView) => void; onOpen: (tab: ServerTab) => void }) {
  const playit = usePlayit();
  const { making, make } = useMakeAddress(server, onChange);
  const without = making ? "asking" : missingAddress(server, playit);
  const makes = without === "stuck" || without === "missing";
  const running = server.state === "running";
  const managed = playitWorks(playit);
  // playit.gg forgot this computer: its address answers nobody until it's linked again.
  const cutOff = Boolean(server.tunnel || server.address) && playit?.builtIn === true && playit.linked && !managed;
  const anywhere = server.address ?? server.publicAddress;
  return (
    <div className="grid gap-3 [grid-template-columns:repeat(auto-fit,minmax(230px,1fr))]">
      {server.code && <CopyLine label="Wisp code" value={server.code} link={inviteLink(server.code)} />}
      {server.lanAddress && <CopyLine label="Same network" value={server.lanAddress} />}
      {anywhere ? (
        <CopyLine
          label="From anywhere"
          value={anywhere}
          hint={
            cutOff && server.address ? (
              <button type="button" onClick={() => onOpen("connections")} className="flex items-center gap-1.5 font-semibold text-amber-soft underline-offset-2 hover:underline">
                <span aria-hidden="true" className="size-1.5 rounded-full bg-amber" />
                Not working: link playit again
              </button>
            ) : server.tunnel && managed && running ? (
              <span className="flex items-center gap-1.5">
                <span aria-hidden="true" className={cn("size-1.5 rounded-full", playit?.connected ? "bg-moss" : "animate-pulse bg-amber")} />
                {playit?.connected ? "playit connected" : "playit reconnecting"}
              </span>
            ) : running ? undefined : (
              "Answers while it runs"
            )
          }
        />
      ) : (
        <button
          type="button"
          onClick={() => (makes ? void make() : onOpen("connections"))}
          className="ui-well group flex items-center gap-3 rounded-xl bg-ink-900/60 py-2 pl-3.5 pr-3 text-left transition-colors hover:bg-ink-900/80"
        >
          <div className="min-w-0 flex-1">
            <p className="text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">From anywhere</p>
            <p className={cn("truncate text-sm", without === "stuck" || without === "full" ? "text-amber-soft" : "text-cream-200")}>{(!running && !server.playitOff && MISSING[without].stopped) || MISSING[without].says}</p>
          </div>
          <span className="flex h-8 shrink-0 items-center gap-1.5 rounded-lg border border-cream/15 px-3 text-xs font-bold text-cream-300 transition-colors group-hover:border-cream/35 group-hover:text-cream">
            {without === "asking" ? <LoaderCircle size={13} className="animate-spin" aria-hidden="true" /> : <Globe2 size={13} aria-hidden="true" />}
            {MISSING[without].action}
          </span>
        </button>
      )}
      <PhonesTile server={server} />
      {server.voice?.address && <CopyLine label="Voice chat" value={server.voice.address} hint="Players' voice chat finds it by itself" />}
    </div>
  );
}

/** Home: who's on and what you can do about them, what needs you, the settings people change most, and friends to invite. */
export function ServerHome({ server, onChange, onOpen }: { server: HostedView; onChange: (server: HostedView) => void; onOpen: (tab: ServerTab) => void }) {
  return (
    <div className="grid items-start gap-5 lg:grid-cols-[minmax(0,1fr)_380px]">
      <div className="flex min-w-0 flex-col gap-5">
        <OnlineNow server={server} onOpen={onOpen} />
        <FriendsPanel server={server} onChange={onChange} />
      </div>
      <aside className="flex flex-col gap-5">
        <NeedsALook server={server} onChange={onChange} onOpen={onOpen} />
        <QuickSettings server={server} onChange={onChange} onOpen={onOpen} />
      </aside>
    </div>
  );
}

function Face({ name }: { name: string }) {
  return <span className="grid size-9 shrink-0 place-items-center rounded-xl bg-cream/8 font-display font-bold text-cream-300">{name.charAt(0).toUpperCase()}</span>;
}

/** A player's role's name, if they have one. */
const roleOf = (server: HostedView, name: string) => {
  const member = server.roles.members.find((candidate) => candidate.name.toLowerCase() === name.toLowerCase());
  return member ? (server.roles.roles.find((role) => role.id === member.role)?.name ?? null) : null;
};

/** Who's on right now, each with what you can do to them. */
function OnlineNow({ server, onOpen }: { server: HostedView; onOpen: (tab: ServerTab) => void }) {
  const { notify } = useApp();
  const [menu, setMenu] = useState<{ at: MenuAt; name: string } | null>(null);
  const running = server.state === "running";
  const act = (work: () => Promise<unknown>, done: string, failed: string) =>
    void work().then(
      () => notify({ tone: "success", title: done }),
      (failure: unknown) => notify({ tone: "info", title: failed, body: message(failure) }),
    );
  return (
    <Panel
      title="Online now"
      icon={<Users size={19} aria-hidden="true" />}
      description={running ? (server.players.length === 0 ? "Nobody's on. Friends with Wisp join from their Friends page or with the Wisp code." : `${server.players.length} of ${server.maxPlayers}.`) : "Players show here while the server runs."}
      action={
        <Button variant="secondary" className="h-9 px-4 text-xs" onClick={() => onOpen("players")}>
          Players and roles
        </Button>
      }
    >
      {server.players.length > 0 && (
        <ul className="mt-1 flex flex-col divide-y divide-cream/7">
          {server.players.map((name) => (
            <li key={name} className="ui-row flex items-center gap-3 py-2.5">
              <Face name={name} />
              <p className="min-w-0 flex-1 truncate text-sm font-bold">{name}</p>
              {roleOf(server, name) && <span className="shrink-0 rounded-full bg-cream/8 px-2.5 py-0.5 text-[11px] font-bold text-cream-300">{roleOf(server, name)}</span>}
              <button
                type="button"
                aria-label={`What to do with ${name}`}
                onClick={(event) => {
                  const box = event.currentTarget.getBoundingClientRect();
                  setMenu({ at: { x: box.right - 4, y: box.bottom + 4 }, name });
                }}
                className="grid size-8 place-items-center rounded-lg border border-cream/12 text-cream-300 transition-colors hover:border-cream/35 hover:text-cream"
              >
                <MoreHorizontal size={15} aria-hidden="true" />
              </button>
            </li>
          ))}
        </ul>
      )}
      <ContextMenu
        at={menu?.at ?? null}
        label={menu ? `What to do with ${menu.name}` : "Player"}
        onClose={() => setMenu(null)}
        items={
          menu
            ? [
                { label: "Make operator", icon: Crown, onSelect: () => act(() => setServerPlayer(server.id, "ops", menu.name, true), `${menu.name} is an operator`, "Couldn't make them an operator") },
                { label: "Kick", icon: UserMinus, onSelect: () => act(() => sendServerCommand(server.id, `kick ${menu.name}`), `Kicked ${menu.name}`, "Couldn't kick them") },
                { kind: "separator" },
                { label: "Ban", icon: Ban, danger: true, onSelect: () => act(() => setServerPlayer(server.id, "banned", menu.name, true), `Banned ${menu.name}`, "Couldn't ban them") },
              ]
            : []
        }
      />
    </Panel>
  );
}

/** Friends to invite (everyone on the list can join when Friends can join is on). */
function FriendsPanel({ server, onChange }: { server: HostedView; onChange: (server: HostedView) => void }) {
  const { notify, navigate } = useApp();
  const [social, setSocial] = useState<SocialView | null | "off">(null);
  const [inviting, setInviting] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    getSocial().then(
      (found) => active && setSocial(found.enabled ? found : "off"),
      () => active && setSocial("off"),
    );
    return () => {
      active = false;
    };
  }, []);

  const invite = async (code: string, name: string) => {
    setInviting(code);
    try {
      onChange(await inviteToServer(server.id, code));
      notify({ tone: "success", title: `Invited ${name}`, body: server.state === "running" ? "They can join from their Friends page." : "They can join once the server's running." });
    } catch (failure: unknown) {
      notify({ tone: "info", title: "Couldn't send the invite", body: message(failure) });
    } finally {
      setInviting(null);
    }
  };

  return (
    <Panel title="Friends" icon={<UserPlus size={19} aria-hidden="true" />} description={server.friendsJoin ? "Everyone on your friends list can join while it runs. Invite them so they see it." : "Only friends you invite can join."}>
      {social === null ? (
        <Skeleton className="mt-2 h-24 rounded-2xl" />
      ) : social === "off" ? (
        <div className="mt-2 flex flex-wrap items-center gap-3">
          <p className="min-w-[220px] flex-1 text-sm leading-relaxed text-mute">Friends join through the Friends page. Turn it on to invite them.</p>
          <Button variant="secondary" onClick={() => navigate("friends")}>
            Open Friends
          </Button>
        </div>
      ) : social.friends.length === 0 ? (
        <p className="mt-2 text-sm text-mute">No friends yet. Add them on the Friends page with their friend code.</p>
      ) : (
        <ul className="mt-1 flex flex-col divide-y divide-cream/7">
          {social.friends.map((friend) => {
            const invited = server.invited.includes(friend.code);
            const joined = server.friendsIn.includes(friend.code);
            return (
              <li key={friend.code} className="ui-row flex items-center gap-3 py-2.5">
                {friend.profile.face ? <img src={friend.profile.face} alt="" className="size-9 rounded-xl [image-rendering:pixelated]" /> : <Face name={friend.profile.name} />}
                <div className="min-w-0 flex-1">
                  <p className="truncate text-sm font-bold">{friend.profile.name}</p>
                  <p className="truncate text-xs text-mute">{joined ? "Connected to it" : invited ? "Invited" : friend.status.state === "offline" ? "Offline" : "Online"}</p>
                </div>
                <button
                  type="button"
                  onClick={() => void invite(friend.code, friend.profile.name)}
                  disabled={inviting !== null}
                  className="flex h-8 items-center gap-1.5 rounded-full border border-cream/15 px-3 text-xs font-bold text-cream-300 transition-colors hover:border-cream/35 hover:text-cream disabled:opacity-50"
                >
                  {inviting === friend.code ? <LoaderCircle size={12} className="animate-spin" aria-hidden="true" /> : <Send size={12} aria-hidden="true" />}
                  {invited ? "Invite again" : "Invite"}
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </Panel>
  );
}

/** What needs the host: a crash, mods Wisp set aside, players who couldn't get in, a strict router. */
function NeedsALook({ server, onChange, onOpen }: { server: HostedView; onChange: (server: HostedView) => void; onOpen: (tab: ServerTab) => void }) {
  const { notify, now } = useApp();
  const playit = usePlayit();
  const [reports, setReports] = useState<ReceivedReport[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    void getReceivedReports(server.id).then((list) => active && setReports(list), () => undefined);
    return () => {
      active = false;
    };
  }, [server.id]);
  // Reports from the last day: older ones are history, on Connections.
  const recent = useMemo(() => reports.filter((report) => now - report.receivedAt < 24 * 60 * 60 * 1000), [reports, now]);

  const putBack = async (file: string, name: string) => {
    setBusy(file);
    try {
      onChange(await putBackServerMod(server.id, file));
      notify({ tone: "success", title: `${name} is back in the server`, body: "It starts with it from now on." });
    } catch (failure: unknown) {
      notify({ tone: "info", title: `Couldn't put ${name} back`, body: message(failure) });
    } finally {
      setBusy(null);
    }
  };

  const { making, make } = useMakeAddress(server, onChange);
  const linkAgain = () => linkPlayit().catch((failure: unknown) => notify({ tone: "info", title: "Couldn't open playit.gg", body: message(failure) }));

  const voiceUp = async (yes: boolean) => {
    setBusy("voice");
    try {
      onChange(yes ? await setUpVoiceChat(server.id) : await dismissVoiceChat(server.id));
      if (yes) notify({ tone: "success", title: "Voice chat is set up", body: server.state === "running" ? "It works for everyone once the server restarts." : "It works for everyone from the next start." });
    } catch (failure: unknown) {
      notify({ tone: "info", title: "Couldn't set voice chat up", body: message(failure) });
    } finally {
      setBusy(null);
    }
  };

  const { letting, letIn } = useLetIn(server);
  const knocks = server.whitelist ? (server.phonePlay?.knocks ?? []) : [];
  const strict = server.reach?.strictRouter && !server.reach.routerOpened && !server.address;
  const crashed = server.state === "crashed" && server.failure;
  // Simple Voice Chat talks on a port of its own: asked once per server.
  const playitReady = playitWorks(playit);
  const playitLost = playit?.builtIn === true && playit.linked && !playitReady && !server.playitOff && Boolean(server.address || server.tunnel);
  const addressStuck = !server.address && !server.playitOff && playitReady && server.addressProblem !== null;
  const askVoice = server.voiceChat && !server.voice && !server.voiceAsked;
  const voiceLocal = server.voiceChat && server.voice && !server.voice.address;
  const nothing = !crashed && knocks.length === 0 && server.setAside.length === 0 && recent.length === 0 && !strict && !askVoice && !voiceLocal && !playitLost && !addressStuck;
  return (
    <Panel title="Needs a look" icon={<AlertTriangle size={19} aria-hidden="true" />}>
      {nothing ? (
        <p className="mt-1 text-sm text-mute">Nothing needs you right now.</p>
      ) : (
        <ul className="mt-1 flex flex-col divide-y divide-cream/7">
          {crashed && (
            <li className="flex items-start gap-3 py-2.5">
              <p className="min-w-0 flex-1 text-sm leading-relaxed text-coral">It stopped by itself: {server.failure}</p>
              <Button variant="secondary" className="h-8 px-3 text-xs" onClick={() => onOpen("console")}>
                Console
              </Button>
            </li>
          )}
          {knocks.map((name) => (
            <li key={name} className="flex items-center gap-3 py-2.5">
              <Smartphone size={15} className="shrink-0 text-mute" aria-hidden="true" />
              <p className="min-w-0 flex-1 text-sm leading-relaxed">
                <span className="font-semibold">{playerLabel(name)}</span> tried to join on a phone, and isn't on the whitelist.
              </p>
              <Button className="h-8 px-3 text-xs" disabled={letting !== null} onClick={() => void letIn(name)}>
                {letting === name ? "Letting them in…" : "Let them in"}
              </Button>
            </li>
          ))}
          {playitLost && (
            <li className="flex items-center gap-3 py-2.5">
              <p className="min-w-0 flex-1 text-sm leading-relaxed">playit.gg doesn't know this computer any more, so nobody can use this server's address. Link it again, signed in to playit so it lasts.</p>
              <Button className="h-8 px-3 text-xs" disabled={busy !== null || playit.linking !== null} onClick={() => void linkAgain()}>
                {playit.linking ? "Waiting for you…" : "Link again"}
              </Button>
            </li>
          )}
          {addressStuck && (
            <li className="flex flex-col gap-2.5 py-2.5">
              <p className="text-sm leading-relaxed">
                {server.accountFull ? server.addressProblem : `playit hasn't given this server its public address: ${server.addressProblem}`}
              </p>
              <RetryLine at={server.addressRetryAt} asking={making || server.addressAsking} onNow={() => void make()} />
              <div className="flex flex-wrap gap-2">
                <Button variant={server.accountFull ? "primary" : "secondary"} className="h-8 px-3.5 text-xs" onClick={() => onOpen("connections")}>
                  {server.accountFull ? "Make room" : "Details"}
                </Button>
                {server.addressRetryAt === null && !making && !server.addressAsking && (
                  <Button variant="secondary" className="h-8 px-3.5 text-xs" onClick={() => void make()}>
                    Try now
                  </Button>
                )}
              </div>
            </li>
          )}
          {server.setAside.map((mod) => (
            <li key={mod.file} className="flex items-center gap-3 py-2.5">
              <PackageMinus size={15} className="shrink-0 text-mute" aria-hidden="true" />
              <p className="min-w-0 flex-1 text-sm leading-relaxed">
                {mod.name || mod.file} only runs in the game, so Wisp left it out. Players still get it.
              </p>
              <button
                type="button"
                onClick={() => void putBack(mod.file, mod.name || mod.file)}
                disabled={busy !== null}
                className="flex h-8 shrink-0 items-center gap-1.5 rounded-full border border-cream/15 px-3 text-xs font-bold text-cream-300 transition-colors hover:border-cream/35 hover:text-cream disabled:opacity-50"
              >
                {busy === mod.file ? <LoaderCircle size={12} className="animate-spin" aria-hidden="true" /> : <Undo2 size={12} aria-hidden="true" />}
                Put back
              </button>
            </li>
          ))}
          {recent.length > 0 && (
            <li className="flex items-center gap-3 py-2.5">
              <p className="min-w-0 flex-1 text-sm leading-relaxed">
                {recent.length === 1 ? `${recent[0].report.player} couldn't join, ${timeAgo(recent[0].receivedAt, now)}: ${recent[0].report.cause.title}` : `${recent.length} players couldn't join today.`}
              </p>
              <Button variant="secondary" className="h-8 px-3 text-xs" onClick={() => onOpen("connections")}>
                Details
              </Button>
            </li>
          )}
          {askVoice && (
            <li className="flex flex-col gap-2.5 py-2.5">
              <p className="flex items-start gap-2.5 text-sm leading-relaxed">
                <AudioLines size={15} className="mt-0.5 shrink-0 text-mute" aria-hidden="true" />
                {playitReady
                  ? "Simple Voice Chat is on this server. It needs its own address for friends to talk: Wisp gets one from playit and sets the mod up."
                  : "Simple Voice Chat is on this server. Friends outside your network need a public address to talk: get one on Connections first."}
              </p>
              <div className="flex flex-wrap gap-2 pl-[25px]">
                {playitReady ? (
                  <Button className="h-8 px-3.5 text-xs" disabled={busy !== null} onClick={() => void voiceUp(true)}>
                    {busy === "voice" ? "Setting it up…" : "Set up voice chat"}
                  </Button>
                ) : (
                  <Button className="h-8 px-3.5 text-xs" onClick={() => onOpen("connections")}>
                    Connections
                  </Button>
                )}
                <Button variant="secondary" className="h-8 px-3.5 text-xs" disabled={busy !== null} onClick={() => void voiceUp(false)}>
                  Not now
                </Button>
              </div>
            </li>
          )}
          {voiceLocal && (
            <li className="flex items-center gap-3 py-2.5">
              <p className="min-w-0 flex-1 text-sm leading-relaxed">Voice chat works on your network only: it has no public address yet.</p>
              <Button variant="secondary" className="h-8 px-3 text-xs" disabled={busy !== null || !playitReady} onClick={() => void voiceUp(true)}>
                Try again
              </Button>
            </li>
          )}
          {strict && (
            <li className="flex items-center gap-3 py-2.5">
              <p className="min-w-0 flex-1 text-sm leading-relaxed text-amber-soft">Your router is strict about incoming connections, so a friend whose router is strict too may not get through. A public address fixes that for everyone.</p>
              <Button variant="secondary" className="h-8 px-3 text-xs" onClick={() => onOpen("connections")}>
                Fix it
              </Button>
            </li>
          )}
        </ul>
      )}
    </Panel>
  );
}

type Difficulty = "peaceful" | "easy" | "normal" | "hard";
const DIFFICULTIES: { value: Difficulty; label: string }[] = [
  { value: "peaceful", label: "Peaceful" },
  { value: "easy", label: "Easy" },
  { value: "normal", label: "Normal" },
  { value: "hard", label: "Hard" },
];

/** The settings hosts change most, saved at once (and applied at once where the game allows). */
function QuickSettings({ server, onChange, onOpen }: { server: HostedView; onChange: (server: HostedView) => void; onOpen: (tab: ServerTab) => void }) {
  const { notify } = useApp();
  const [values, setValues] = useState<Record<string, string> | null>(null);
  const running = server.state === "running";
  useEffect(() => {
    let active = true;
    getServerProperties(server.id).then(
      (found) => active && setValues(Object.fromEntries(found)),
      () => active && setValues({}),
    );
    return () => {
      active = false;
    };
  }, [server.id]);

  // The game takes whitelist and difficulty while it runs; the rest waits for a restart.
  const change = async (key: string, value: string, live?: string) => {
    setValues((current) => ({ ...current, [key]: value }));
    try {
      setValues(Object.fromEntries(await setServerProperties(server.id, [[key, value]])));
      if (running && live) await sendServerCommand(server.id, live);
      else if (running) notify({ tone: "info", title: "Saved", body: "It applies when the server restarts." });
    } catch (failure: unknown) {
      notify({ tone: "info", title: "Couldn't change that", body: message(failure) });
    }
  };

  return (
    <Panel
      title="Quick settings"
      icon={<Settings2 size={19} aria-hidden="true" />}
      action={
        <button type="button" onClick={() => onOpen("settings")} className="text-xs font-bold text-cream-300 underline-offset-4 hover:text-cream hover:underline">
          All settings
        </button>
      }
    >
      {values === null ? (
        <Skeleton className="mt-2 h-32 rounded-2xl" />
      ) : (
        <div className="flex flex-col divide-y divide-cream/7">
          <Toggle
            label="Only whitelisted players"
            description="Friends who join through Wisp are added by themselves."
            checked={values["white-list"] === "true"}
            onChange={(on) => void change("white-list", String(on), `whitelist ${on ? "on" : "off"}`)}
          />
          <PhonesSwitch server={server} onChange={onChange} />
          <Toggle label="Players can hurt each other" checked={values.pvp !== "false"} onChange={(on) => void change("pvp", String(on))} />
          <div className="flex flex-col gap-2 py-3">
            <p className="text-sm font-semibold">Difficulty</p>
            <Chips<Difficulty>
              label="Difficulty"
              value={(DIFFICULTIES.some((option) => option.value === values.difficulty) ? values.difficulty : "easy") as Difficulty}
              options={DIFFICULTIES}
              onChange={(difficulty) => void change("difficulty", difficulty, `difficulty ${difficulty}`)}
            />
          </div>
        </div>
      )}
    </Panel>
  );
}

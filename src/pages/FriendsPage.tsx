import { Check, ClipboardCopy, Gamepad2, KeyRound, LoaderCircle, Lock, ShieldCheck, Users, WifiOff } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Ghost } from "../components/brand/Ghost";
import { AddFriendDialog } from "../components/friends/AddFriendDialog";
import { ChatView } from "../components/friends/ChatView";
import { FriendAvatar } from "../components/friends/FriendAvatar";
import { FriendRail } from "../components/friends/FriendRail";
import { FriendsHome } from "../components/friends/FriendsHome";
import { GroupDialog, type Grouping } from "../components/friends/GroupDialog";
import { GroupFace } from "../components/friends/GroupFace";
import { InviteButton, InviteDialog, type Inviting } from "../components/friends/InviteDialog";
import { GroupPane, ProfilePane } from "../components/friends/ProfilePane";
import { selectionKey, selectionOf, type Selection } from "../components/friends/selection";
import { ServersRail, type ServerDoes } from "../components/friends/ServerList";
import { PaneToggle, ServerHeader, ServerPane } from "../components/friends/ServerPane";
import { useServerChats } from "../components/friends/useServerChats";
import { failureText, useSocial } from "../components/friends/useSocial";
import { Button } from "../components/ui/Button";
import { EmptyState } from "../components/ui/EmptyState";
import { Loading, Skeleton } from "../components/ui/Skeleton";
import { forgetServerChat, getJoinLog, isDesktop, joinFriendServer, joinParty, onJoinProgress, setServerChatMuted, setServerChatShared, setServerChatSilenced, setSocialEnabled } from "../data/api";
import type { JoinProgress, ServerCard, SocialView } from "../data/types";
import { AgreeLine } from "../components/legal/LegalText";
import { cn } from "../lib/cn";
import { formatBytes } from "../lib/format";
import { playerOf, presenceOf, shortKey } from "../lib/friends";
import { easeOutExpo, fadeUp } from "../lib/motion";
import { latestJoinProblem, showJoinProblem } from "../state/joinProblems";
import { useApp } from "../state/AppContext";
import { onFriendsView } from "../state/friendsNav";
import { report } from "../state/legal";

/**
 * Friends, laid out like a chat app: everyone on the left, the open conversation (or what's waiting
 * for you) in the middle, and who they are on the right. Everything travels end-to-end encrypted
 * over public Nostr relays; nothing here needs an account. The servers you're in are chats here
 * too, and work without turning Friends on.
 */
export function FriendsPage() {
  const { notify, now, openHosted, addAccount } = useApp();
  const { servers, reload: reloadServers, act: actOnServers } = useServerChats();
  const { social, failed, busy, act, reload, setSocial } = useSocial();
  const [selected, setSelected] = useState<Selection>({ kind: "home" });
  const [adding, setAdding] = useState(false);
  const [inviting, setInviting] = useState<Inviting | null>(null);
  const [grouping, setGrouping] = useState<Grouping | null>(null);
  // The details pane sits beside the chat when there's room for both, and slides over it when
  // there isn't (the chat keeps a readable width either way).
  const [frame, setFrame] = useState<HTMLDivElement | null>(null);
  const roomy = useRoomy(frame);
  const [showProfile, setShowProfile] = useState(true);
  const [drawer, setDrawer] = useState(false);
  const paneOpen = roomy ? showProfile : drawer;
  const togglePane = () => (roomy ? setShowProfile((value) => !value) : setDrawer((value) => !value));
  const [joining, setJoining] = useState<(JoinProgress & { name: string }) | null>(null);

  // A notification asked for a conversation, the requests, or a join.
  const join = useCallback(
    async (code: string, server: Pick<ServerCard, "id" | "name">) => {
      setJoining({ code, serverId: server.id, name: server.name, step: "asking", doneBytes: 0, totalBytes: 0, message: null });
      try {
        await joinFriendServer(code, server.id);
      } catch (failure: unknown) {
        setJoining(null);
        notify({
          tone: "info",
          title: `Couldn't join ${server.name}`,
          body: failureText(failure),
          action: isDesktop ? { label: "What went wrong", run: () => explainJoinFailure() } : undefined,
          lifetimeMs: 12_000,
        });
      }
    },
    [notify],
  );
  useEffect(
    () =>
      onFriendsView((target) => {
        if ("conversation" in target) {
          setSelected(selectionOf(target.conversation));
        } else if ("requests" in target) {
          setSelected({ kind: "home" });
        } else {
          void join(target.join.code, { id: target.join.serverId, name: "their server" });
        }
      }),
    [join],
  );

  useEffect(
    () =>
      onJoinProgress((progress) => {
        setJoining((current) => (current && current.serverId === progress.serverId ? { ...progress, name: current.name } : current));
        if (progress.step === "done" || progress.step === "failed") window.setTimeout(() => setJoining((current) => (current?.serverId === progress.serverId ? null : current)), progress.step === "done" ? 2500 : 0);
      }),
    [],
  );

  // The friend or group that's open went away (removed, blocked, the group ended): back home. A group
  // just joined from a notification can be newer than what's here, so it's looked for once more.
  const friend = selected.kind === "friend" ? (social?.friends.find((candidate) => candidate.code === selected.code) ?? null) : null;
  const openGroup = selected.kind === "party" ? (social?.groups.find((group) => group.id === selected.id) ?? null) : null;
  const seenGroup = useRef<string | null>(null);
  useEffect(() => {
    if (!social) return;
    if (selected.kind === "friend" && !friend) setSelected({ kind: "home" });
    if (selected.kind !== "party") return;
    if (openGroup) {
      seenGroup.current = selected.id;
    } else if (seenGroup.current === selected.id) {
      setSelected({ kind: "home" });
    } else {
      seenGroup.current = selected.id;
      reload();
    }
  }, [social, selected, friend, openGroup, reload]);

  // The server that's open went away (removed, deleted): back home. One a notification just opened
  // can be newer than the list here, so it's looked for once more first.
  const openChat = selected.kind === "server" ? selected.conversation : null;
  const server = openChat ? (servers?.find((candidate) => candidate.conversation === openChat) ?? null) : null;
  const lookedFor = useRef<string | null>(null);
  const [notThere, setNotThere] = useState<string | null>(null);
  useEffect(() => {
    if (!openChat || !servers) return;
    if (server) {
      lookedFor.current = null;
      setNotThere(null);
    } else if (notThere === openChat) {
      setSelected({ kind: "home" });
    } else if (lookedFor.current !== openChat) {
      lookedFor.current = openChat;
      void reloadServers().then(() => setNotThere(openChat));
    }
  }, [openChat, servers, server, notThere, reloadServers]);

  const selectedKey = selectionKey(selected);
  useEffect(() => setDrawer(false), [selectedKey]);
  useEffect(() => {
    if (!drawer || roomy) return;
    // Before anything else hears it (the list's own Esc goes home): this Esc only closes the panel.
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || document.querySelector("[role=dialog],[role=menu]")) return;
      event.stopPropagation();
      setDrawer(false);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [drawer, roomy]);

  // Opening a chat reads it: its count goes at once, before the next refresh says so.
  const openCode = selected.kind === "friend" ? selected.code : null;
  useEffect(() => {
    if (!openCode) return;
    setSocial((current) => (current && current.friends.some((f) => f.code === openCode && f.unread > 0) ? { ...current, friends: current.friends.map((f) => (f.code === openCode ? { ...f, unread: 0 } : f)), conversations: current.conversations.map((c) => (c.conversation === `friend:${openCode}` ? { ...c, unread: 0 } : c)) } : current));
  }, [openCode, social?.friends, setSocial]);

  const openGroupId = openGroup?.id ?? null;
  useEffect(() => {
    if (!openGroupId) return;
    const read = (group: SocialView["groups"][number]) => (group.id === openGroupId && group.chat.unread > 0 ? { ...group, chat: { ...group.chat, unread: 0 } } : group);
    setSocial((current) => (current?.groups.some((group) => read(group) !== group) ? { ...current, groups: current.groups.map(read) } : current));
  }, [openGroupId, social?.groups, setSocial]);

  const nameOf = useCallback((code: string) => (social?.code === code ? (social.profile.name || "You") : (social?.friends.find((candidate) => candidate.code === code)?.name ?? social?.groups.flatMap((group) => group.membersShown).find((member) => member.code === code)?.name ?? shortKey(code))), [social]);
  const faceOf = useCallback((code: string) => (social?.code === code ? social.profile.face : (social?.friends.find((candidate) => candidate.code === code)?.profile.face ?? null)), [social]);

  // On a server, everyone goes by their Minecraft name. A friend's face goes with theirs on servers
  // of yours and your friends'; on others, anyone could be using the name.
  const speaksAs = server?.player ?? null;
  const known = server !== null && server.kind !== "address";
  const playerName = useCallback((from: string) => (from === "me" ? (speaksAs ?? "You") : playerOf(from)), [speaksAs]);
  const playerFace = useCallback(
    (from: string) => {
      if (!social) return null;
      if (from === "me") return social.profile.face;
      const name = playerOf(from).toLowerCase();
      return known ? (social.friends.find((candidate) => candidate.profile.name.toLowerCase() === name)?.profile.face ?? null) : null;
    },
    [social, known],
  );
  // Read as it's opened, before the next list says so.
  const listed = useMemo(() => servers?.map((candidate) => (candidate.conversation === openChat && candidate.unread > 0 ? { ...candidate, unread: 0 } : candidate)), [servers, openChat]);

  const friendsOn = social?.enabled ?? false;
  const serverDoes: ServerDoes = {
    setMuted: (target, muted) => void actOnServers(() => setServerChatMuted(target.conversation, muted), "Couldn't change that"),
    forget: (target) =>
      void actOnServers(() => forgetServerChat(target.conversation), `Couldn't remove ${target.name}`).then((ok) => {
        if (ok) setSelected((current) => (current.kind === "server" && current.conversation === target.conversation ? { kind: "home" } : current));
      }),
    openPage: (target) => target.serverId && openHosted(target.serverId),
    joinOf: (target) => {
      const card = friendsOn && !joining && !target.playing ? social?.friends.find((candidate) => candidate.code === target.host)?.hosting.find((hosted) => hosted.id === target.serverId && hosted.online) : null;
      return card && target.host ? () => void join(target.host!, card) : null;
    },
  };
  const silence = async (serverId: string, name: string, silenced: boolean) => {
    const done = await actOnServers(() => setServerChatSilenced(serverId, name, silenced), "Couldn't change that");
    if (done && silenced) notify({ tone: "info", title: `${name} can't write from Wisp here now`, body: "They can still write in the game.", action: { label: "Undo", run: () => void silence(serverId, name, false) } });
  };
  const serverChat =
    selected.kind !== "server" ? null : server ? (
      <ChatView
        key={server.conversation}
        conversation={server.conversation}
        unreadAtOpen={server.unread}
        me="me"
        nameOf={playerName}
        faceOf={playerFace}
        group
        server
        placeholder={`Message ${server.name}`}
        now={now}
        notice={server.notice}
        emptyLine={server.kind === "address" ? "What players say shows up here while you play." : "What players say shows up here."}
        closed={server.canSend ? null : (server.why ?? "You can't write here right now.")}
        closedAction={
          server.kind === "own" ? (
            server.player === null ? (
              <Button variant="secondary" className="h-9 shrink-0 px-4 text-xs [--tail:20px]" onClick={() => addAccount()}>
                Add an account
              </Button>
            ) : server.state === "stopped" ? (
              <Button variant="secondary" className="h-9 shrink-0 px-4 text-xs [--tail:20px]" onClick={() => serverDoes.openPage(server)}>
                Go to the server
              </Button>
            ) : undefined
          ) : server.kind === "friend" && social && !friendsOn ? (
            <Button variant="secondary" className="h-9 shrink-0 px-4 text-xs [--tail:20px]" onClick={() => setSelected({ kind: "home" })}>
              Turn on Friends
            </Button>
          ) : undefined
        }
        onReport={(message) => report({ name: playerName(message.from), server: server.name, message })}
        onSilence={server.kind === "own" && server.serverId ? (from) => void silence(server.serverId!, playerOf(from), true) : undefined}
        onJoinServer={() => {}}
        onJoinParty={() => {}}
        onFailed={(title, message) => notify({ tone: "info", title, body: message })}
        header={<ServerHeader server={server} does={serverDoes} paneOpen={paneOpen} onTogglePane={togglePane} onInvite={server.kind === "own" && server.serverId ? () => setInviting({ kind: "server", id: server.serverId! }) : undefined} />}
      />
    ) : (
      <Loading label="Loading the chat" className="flex h-full flex-col gap-4 p-6">
        <Skeleton className="h-9 w-56 rounded-xl" />
      </Loading>
    );
  const serverPane = server && <ServerPane server={server} does={serverDoes} friendsOn={friendsOn} faceOf={playerFace} onShared={(shared) => server.serverId && void actOnServers(() => setServerChatShared(server.serverId!, shared), "Couldn't change that")} onSilenced={(name, silenced) => server.serverId && void silence(server.serverId, name, silenced)} />;

  const inviteDialog = <InviteDialog inviting={inviting} onClose={() => setInviting(null)} social={social} act={act} now={now} />;

  // Without Friends (off, or it couldn't start), servers' chat works all the same: they're listed
  // beside what the page has to say about Friends.
  if (listed && listed.length > 0 && (social ? !social.enabled : failed)) {
    return (
      <Shell frameRef={setFrame}>
        <ServersRail servers={listed} selected={selected} onSelect={setSelected} does={serverDoes} line={social ? "Friends is off" : "Friends couldn't start"} />
        <div className="min-w-0 flex-1 overflow-y-auto">
          {serverChat ?? (social ? <Intro bare relays={social.relays} busy={busy === "enable"} onEnable={() => void act("enable", () => setSocialEnabled(true), "Couldn't turn friends on")} /> : <EmptyState pose="sleep" art={<Ghost size={64} floating sleeping />} title="Friends couldn't start" body={failed ?? ""} actions={<Button onClick={reload}>Try again</Button>} />)}
        </div>
        <SidePane roomy={roomy} open={paneOpen && serverPane !== null} onClose={() => setDrawer(false)}>
          {serverPane}
        </SidePane>
        {inviteDialog}
      </Shell>
    );
  }
  if (failed && !social) {
    return (
      <Shell>
        <EmptyState pose="sleep"
          art={<Ghost size={64} floating sleeping />}
          title={isDesktop ? "Friends couldn't start" : "Friends needs the desktop app"}
          body={isDesktop ? failed : "Friends talks to the relays from Wisp's Rust side, which the browser preview doesn't have. Add ?friends=on to the address to try it with made-up friends."}
          actions={isDesktop ? <Button onClick={reload}>Try again</Button> : undefined}
        />
      </Shell>
    );
  }
  // With Friends off, whether there are servers decides what the page looks like.
  if (social === null || (!social.enabled && !servers)) {
    return (
      <Shell>
        <Loading label="Loading friends" className="flex h-full gap-0">
          <Skeleton className="h-full w-[300px] rounded-none" />
          <div className="flex-1" />
        </Loading>
      </Shell>
    );
  }
  if (!social.enabled) {
    return (
      <Shell plain>
        <Intro relays={social.relays} busy={busy === "enable"} onEnable={() => void act("enable", () => setSocialEnabled(true), "Couldn't turn friends on")} />
      </Shell>
    );
  }

  const group = openGroup;
  const pane =
    selected.kind === "friend" && friend ? (
      <ProfilePane friend={friend} social={social} act={act} now={now} joining={joining !== null} onInvite={() => setInviting({ kind: "friend", code: friend.code })} onJoin={(code, server) => void join(code, server)} onGone={() => setSelected({ kind: "home" })} />
    ) : group ? (
      <GroupPane group={group} busy={busy} act={act} faceOf={faceOf} onInvite={() => setInviting({ kind: "party", id: group.id })} onEdit={() => setGrouping({ kind: "edit", id: group.id })} onLeft={() => setSelected({ kind: "home" })} />
    ) : (
      serverPane
    );

  return (
    <Shell frameRef={setFrame}>
      <FriendRail social={social} servers={listed} serverDoes={serverDoes} selected={selected} onSelect={setSelected} onAddFriend={() => setAdding(true)} onNewGroup={() => setGrouping({ kind: "new" })} busy={busy} act={act} now={now} onJoin={(code, server) => void join(code, server)} joining={joining !== null} />

      <div className="relative flex min-w-0 flex-1 flex-col">
        {/* It has no bearing on servers that don't go through a friend's Wisp. */}
        {social.relaysConnected === 0 && (selected.kind !== "server" || server?.kind === "friend") && (
          <p role="status" className="flex items-center gap-2 border-b border-amber/20 bg-amber/10 px-6 py-2 text-xs font-semibold text-amber-soft">
            <WifiOff size={13} aria-hidden="true" />
            {selected.kind === "server" ? "Can't reach any relay right now. Wisp keeps trying." : "Can't reach any relay right now. Wisp keeps trying; messages wait and go when one answers."}
          </p>
        )}
        <AnimatePresence>{joining && <JoinBanner joining={joining} />}</AnimatePresence>
        <div className="min-h-0 flex-1">
          {selected.kind === "friend" && friend ? (
            <ChatView
              key={friend.code}
              conversation={`friend:${friend.code}`}
              unreadAtOpen={friend.unread}
              me={social.code}
              nameOf={nameOf}
              faceOf={faceOf}
              placeholder={`Message ${friend.name}`}
              now={now}
              onJoinServer={(code, server) => void join(code, server)}
              onReport={(message) => report({ name: friend.name, key: friend.code, friendCode: friend.friendCode, message, canBlock: true })}
              onJoinParty={(partyId) =>
                social.groups.some((one) => one.id === partyId)
                  ? setSelected({ kind: "party", id: partyId })
                  : void act(`join-${partyId}`, () => joinParty(partyId), "Couldn't join it").then((ok) => ok && setSelected({ kind: "party", id: partyId }))
              }
              onFailed={(title, message) => notify({ tone: "info", title, body: message })}
              header={<ChatHeader friendName={friend.name} face={friend.profile.face} line={presenceOf(friend, now)} showProfile={paneOpen} onToggleProfile={togglePane} onInvite={() => setInviting({ kind: "friend", code: friend.code })} />}
            />
          ) : group ? (
            <ChatView
              key={`party-${group.id}`}
              conversation={`party:${group.id}`}
              unreadAtOpen={group.chat.unread}
              emptyLine={group.members.length === 1 ? "Just you in here so far. Invite your friends, then say hi." : undefined}
              me={social.code}
              nameOf={nameOf}
              faceOf={faceOf}
              group
              placeholder={`Message ${group.name}`}
              onReport={(message) => report({ name: nameOf(message.from), key: message.from, friendCode: social.friends.find((friend) => friend.code === message.from)?.friendCode, message, canBlock: true })}
              now={now}
              onJoinServer={(code, server) => void join(code, server)}
              onJoinParty={() => {}}
              onFailed={(title, message) => notify({ tone: "info", title, body: message })}
              header={
                <header className="flex h-16 shrink-0 items-center gap-3 border-b border-cream/7 px-6">
                  <GroupFace picture={group.picture} members={group.membersShown} faceOf={faceOf} />
                  <div className="min-w-0 flex-1">
                    <p className="truncate font-display text-base font-bold leading-tight">{group.name}</p>
                    <p className="truncate text-xs text-mute">{group.members.length === 1 ? "Group, just you so far" : `Group, ${group.members.length} people`}</p>
                  </div>
                  <InviteButton onClick={() => setInviting({ kind: "party", id: group.id })} />
                  <PaneToggle open={paneOpen} onToggle={togglePane} />
                </header>
              }
            />
          ) : serverChat ? (
            serverChat
          ) : (
            <FriendsHome
              social={social}
              busy={busy}
              act={act}
              now={now}
              joining={joining !== null}
              onChat={(code) => setSelected({ kind: "friend", code })}
              onJoin={(code, server) => void join(code, server)}
              onAddFriend={() => setAdding(true)}
              onOpenGroup={(id) => setSelected({ kind: "party", id })}
              onNewGroup={() => setGrouping({ kind: "new" })}
            />
          )}
        </div>
      </div>

      <SidePane roomy={roomy} open={paneOpen && pane !== null} onClose={() => setDrawer(false)}>
        {pane}
      </SidePane>

      {inviteDialog}
      <GroupDialog
        grouping={grouping}
        onClose={() => setGrouping(null)}
        social={social}
        busy={busy}
        act={act}
        faceOf={faceOf}
        onMade={(id) => {
          setSelected({ kind: "party", id });
          setInviting({ kind: "party", id });
        }}
      />
      <AddFriendDialog
        open={adding}
        onClose={() => setAdding(false)}
        social={social}
        onAdded={(next: SocialView, name: string) => {
          setSocial(next);
          notify({ tone: "success", title: `Request sent to ${name}`, body: "You'll get a note in the bell when they accept." });
        }}
      />
    </Shell>
  );
}

/** The page's frame: one surface filling the window under the top bar. (Native's mossy border is thick: what's inside keeps clear of it.) */
function Shell({ children, plain = false, frameRef }: { children: ReactNode; plain?: boolean; frameRef?: (element: HTMLDivElement | null) => void }) {
  return (
    <m.div variants={fadeUp} initial="hidden" animate="show" exit={{ opacity: 0, transition: { duration: 0.15 } }} className="px-7 pb-6">
      <div ref={frameRef} className={cn("h-[calc(100dvh-96px)] min-h-[520px]", plain ? "overflow-y-auto" : "wisp-surface relative flex overflow-hidden rounded-[26px] [[data-skin=native]_&]:p-5")}>
        {children}
      </div>
    </m.div>
  );
}

/** Room for the list, a chat at least 440 wide and the details pane side by side. */
const ROOMY_WIDTH = 1040;

function useRoomy(frame: HTMLElement | null) {
  const [roomy, setRoomy] = useState(true);
  useEffect(() => {
    if (!frame) return;
    const measure = () => {
      const width = frame.getBoundingClientRect().width;
      if (width > 0) setRoomy(width >= ROOMY_WIDTH);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(frame);
    return () => observer.disconnect();
  }, [frame]);
  return roomy;
}

const paneEase = { duration: 0.32, ease: easeOutExpo };

/**
 * The details pane: a column that opens beside the chat when there's room, a panel sliding over
 * it (with a dimmed chat behind, a click on which closes it) when there isn't.
 */
function SidePane({ roomy, open, onClose, children }: { roomy: boolean; open: boolean; onClose: () => void; children: ReactNode }) {
  if (roomy) {
    return (
      <AnimatePresence initial={false}>
        {open && (
          <m.div key="pane" initial={{ width: 0, opacity: 0 }} animate={{ width: 300, opacity: 1 }} exit={{ width: 0, opacity: 0 }} transition={paneEase} className="h-full shrink-0 overflow-hidden">
            <div className="h-full w-[300px]">{children}</div>
          </m.div>
        )}
      </AnimatePresence>
    );
  }
  return (
    <AnimatePresence>
      {open && (
        <>
          <m.div key="scrim" aria-hidden="true" className="absolute inset-0 z-20 bg-ink-950/45" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.2 }} onClick={onClose} />
          <m.div key="drawer" className="absolute inset-y-0 right-0 z-30 w-[300px] bg-ink-900 shadow-[-24px_0_48px_-12px_rgba(0,0,0,0.6)]" initial={{ x: "100%" }} animate={{ x: 0 }} exit={{ x: "100%" }} transition={paneEase}>
            {children}
          </m.div>
        </>
      )}
    </AnimatePresence>
  );
}

function ChatHeader({ friendName, face, line, showProfile, onToggleProfile, onInvite }: { friendName: string; face: string | null; line: ReturnType<typeof presenceOf>; showProfile: boolean; onToggleProfile: () => void; onInvite: () => void }) {
  return (
    <header className="flex h-16 shrink-0 items-center gap-3 border-b border-cream/7 px-6">
      <FriendAvatar face={face} name={friendName} tone={line.tone} size="sm" ring="border-ink-800" />
      <div className="min-w-0 flex-1">
        <p className="truncate font-display text-base font-bold leading-tight">{friendName}</p>
        <p className={cn("truncate text-xs", line.tone === "hosting" ? "text-ember-soft" : line.tone === "playing" ? "text-moss-soft" : "text-mute")}>{line.line}</p>
      </div>
      <span className="hidden items-center gap-1 text-[11px] font-semibold text-mute-2 lg:flex" title="Only you and them can read these messages">
        <Lock size={11} aria-hidden="true" />
        End-to-end encrypted
      </span>
      <InviteButton onClick={onInvite} />
      <PaneToggle open={showProfile} onToggle={onToggleProfile} />
    </header>
  );
}

/** Copies the join log (this player's latest join steps). */
async function copySteps() {
  try {
    const lines = await getJoinLog();
    await navigator.clipboard?.writeText(lines.join("\n"));
  } catch {
    // Nothing to copy.
  }
}

/** Opens the failed join's report (made as it failed), or copies the join log when there isn't one. */
function explainJoinFailure() {
  const report = latestJoinProblem();
  if (report) return showJoinProblem(report);
  void copySteps();
}

const JOIN_STEPS: Record<JoinProgress["step"], string> = {
  asking: "Asking their Wisp…",
  waiting: "Waiting for the server to start…",
  connecting: "Connecting to their computer…",
  mods: "Getting the server's mods…",
  launching: "Starting Minecraft…",
  done: "In the game",
  failed: "Couldn't join",
};

function JoinBanner({ joining }: { joining: JoinProgress & { name: string } }) {
  const share = joining.step === "mods" && joining.totalBytes > 0 ? Math.min(1, joining.doneBytes / joining.totalBytes) : null;
  const order: JoinProgress["step"][] = ["asking", "waiting", "connecting", "mods", "launching", "done"];
  const reached = order.indexOf(joining.step);
  return (
    <m.section
      role="status"
      initial={{ height: 0, opacity: 0 }}
      animate={{ height: "auto", opacity: 1 }}
      exit={{ height: 0, opacity: 0 }}
      className="shrink-0 overflow-hidden border-b border-cream/7 bg-ink-850"
    >
      <div className="flex items-center gap-4 px-6 py-3">
        {joining.step === "done" ? <Check size={18} className="shrink-0 text-moss-soft" aria-hidden="true" /> : <LoaderCircle size={18} className="shrink-0 animate-spin text-cream-300" aria-hidden="true" />}
        <div className="min-w-0 flex-1">
          <p className="truncate text-sm font-bold">
            Joining {joining.name} <span className="font-normal text-mute">· {JOIN_STEPS[joining.step]}</span>
            {share !== null && <span className="font-normal text-mute"> {Math.floor(share * 100)}% of {formatBytes(joining.totalBytes)}</span>}
          </p>
          <span className="mt-2 flex gap-1" aria-hidden="true">
            {order.slice(0, -1).map((step, index) => (
              <span key={step} className="h-1 flex-1 overflow-hidden rounded-full bg-cream/10">
                <span
                  className="block h-full rounded-full bg-cream transition-[width] duration-500"
                  style={{ width: index < reached ? "100%" : index === reached ? (share !== null ? `${share * 100}%` : "40%") : "0%" }}
                />
              </span>
            ))}
          </span>
        </div>
        {isDesktop && (
          <button type="button" onClick={() => void copySteps()} title="Copy what happened so far, for a bug report" className="grid size-8 place-items-center rounded-lg text-mute hover:bg-cream/8 hover:text-cream">
            <ClipboardCopy size={14} aria-hidden="true" />
          </button>
        )}
      </div>
    </m.section>
  );
}

function Intro({ relays, busy, bare = false, onEnable }: { relays: string[]; busy: boolean; /** Beside the servers' list, on the page's own surface. */ bare?: boolean; onEnable: () => void }) {
  const points: { icon: ReactNode; title: string; body: string }[] = [
    { icon: <KeyRound size={18} aria-hidden="true" />, title: "A friend code, not an account", body: "Twelve letters to share. No sign-up, no email, nothing to remember." },
    { icon: <Lock size={18} aria-hidden="true" />, title: "Private by design", body: "Messages and requests are end-to-end encrypted and sent from a throwaway key: the relays carrying them can't read them or tell who sent them." },
    { icon: <Gamepad2 size={18} aria-hidden="true" />, title: "Play together in a click", body: "See who's on and what they're playing, chat, make groups, and join a friend's server with its mods set up for you." },
  ];
  return (
    <section className={cn("relative flex min-h-full items-center overflow-hidden p-10", !bare && "wisp-surface rounded-[26px]")}>
      <div className="pointer-events-none absolute -right-16 -top-16 size-96 rounded-full bg-[radial-gradient(circle,rgba(244,238,228,0.1),transparent_65%)]" />
      <div className="relative mx-auto flex max-w-[980px] flex-wrap items-center gap-10">
        <div className="flex min-w-[300px] flex-1 flex-col gap-6">
          <div className="flex items-center gap-4">
            <Ghost size={64} floating className="drop-shadow-[0_0_16px_rgba(244,238,228,0.3)]" />
            <h2 className="font-display text-[34px] font-extrabold leading-tight tracking-[-0.02em]">Play with friends</h2>
          </div>
          <ul className="flex flex-col gap-4">
            {points.map((point) => (
              <li key={point.title} className="flex gap-3">
                <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-cream/7 text-cream-300">{point.icon}</span>
                <span>
                  <span className="block text-[15px] font-bold">{point.title}</span>
                  <span className="block text-sm leading-relaxed text-mute">{point.body}</span>
                </span>
              </li>
            ))}
          </ul>
          <div className="flex flex-wrap items-center gap-3">
            <Button size="lg" icon={busy ? undefined : Users} onClick={onEnable} disabled={busy}>
              {busy ? "Connecting…" : "Turn on friends"}
            </Button>
            <span className="text-xs text-mute">You can turn it off any time in Settings.</span>
          </div>
          <AgreeLine to="friends" className="max-w-[480px]" />
        </div>
        <div className="ui-well w-full max-w-[320px] rounded-2xl bg-ink-900/60 p-5 text-xs leading-relaxed text-mute">
          <p className="mb-2 flex items-center gap-1.5 font-bold text-cream-300">
            <ShieldCheck size={14} aria-hidden="true" />
            How it works
          </p>
          Wisp has no servers. Messages travel through public Nostr relays, which anyone can run:
          <ul className="my-2 flex flex-col gap-0.5 font-mono text-[11px] text-cream-400">
            {relays.map((relay) => (
              <li key={relay}>{relay.replace("wss://", "")}</li>
            ))}
          </ul>
          A relay can see that someone sent your code a message and when, but not who or what. Your key stays on this computer.
        </div>
      </div>
    </section>
  );
}

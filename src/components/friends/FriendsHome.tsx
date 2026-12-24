import { Ban, Boxes, Flag, Link2, LogIn, MessageCircle, MessageCirclePlus, Server, UserPlus } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { acceptFriend, blockFriend, declineFriend, declineParty, declineServerInvite, joinParty, leaveSetup, removeFriend } from "../../data/api";
import type { ServerCard, SocialView } from "../../data/types";
import { presenceOf, serverLine, shortKey } from "../../lib/friends";
import { timeAgo } from "../../lib/format";
import { cn } from "../../lib/cn";
import { inviteLink } from "../../lib/links";
import { rowMotion } from "../../lib/motion";
import { useApp } from "../../state/AppContext";
import { report } from "../../state/legal";
import { Ghost } from "../brand/Ghost";
import { Button } from "../ui/Button";
import { CopyButton } from "./CopyButton";
import { FriendAvatar } from "./FriendAvatar";
import { GroupFace } from "./GroupFace";
import { useSetups } from "../instance/Setups";
import { failureText, type Act } from "./useSocial";

interface FriendsHomeProps {
  social: SocialView;
  busy: string | null;
  act: Act;
  now: number;
  joining: boolean;
  onChat: (code: string) => void;
  onJoin: (code: string, server: ServerCard) => void;
  onAddFriend: () => void;
  onOpenGroup: (id: string) => void;
  onNewGroup: () => void;
}

/** The middle of the Friends page when no conversation is open: what's waiting for you, and who's around. */
export function FriendsHome({ social, busy, act, now, joining, onChat, onJoin, onAddFriend, onOpenGroup, onNewGroup }: FriendsHomeProps) {
  const [setups, setSetups] = useSetups();
  const offers = setups?.following.filter((setup) => setup.instanceId === null) ?? [];
  const { getSetup, installs, notify } = useApp();
  const around = social.friends.filter((friend) => presenceOf(friend, now).tone !== "offline");
  const nameOf = (code: string) => social.friends.find((friend) => friend.code === code)?.name ?? shortKey(code);
  const faceOf = (code: string) => social.friends.find((friend) => friend.code === code)?.profile.face ?? null;
  const waiting = social.incoming.length + social.outgoing.length + social.serverInvites.length + social.invites.length + offers.length;

  if (social.friends.length === 0 && social.groups.length === 0 && waiting === 0) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-4 px-8 text-center">
        <Ghost size={72} floating />
        <h2 className="font-display text-[26px] font-extrabold tracking-[-0.02em]">Bring your people</h2>
        <p className="max-w-[380px] text-sm leading-relaxed text-mute">Send someone your link or your friend code, or add them with theirs. Once they accept, you'll see when they're on, chat, and join their servers in one click.</p>
        <p className="ui-well rounded-2xl bg-ink-850 px-5 py-3 font-mono text-2xl font-bold tracking-[0.12em]">{social.friendCode}</p>
        <div className="flex items-center gap-3">
          <Button icon={UserPlus} onClick={onAddFriend}>
            Add a friend
          </Button>
          <CopyButton value={inviteLink(social.friendCode)} label="Copy your link" icon={Link2} className="h-11 px-5 text-sm" />
        </div>
      </div>
    );
  }

  return (
    <div className="h-full overflow-y-auto px-7 pb-10 pt-6">
      <div className="mx-auto flex max-w-[820px] flex-col gap-8">
        {waiting > 0 && (
          <section aria-labelledby="waiting-title">
            <h2 id="waiting-title" className="mb-3 font-display text-lg font-bold">
              Waiting for you
            </h2>
            <ul className="flex flex-col gap-2">
              <AnimatePresence initial={false}>
              {social.incoming.map((request) => (
                <Card key={request.code}>
                  <FriendAvatar face={request.profile.face} name={request.profile.name} />
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-sm font-bold">{request.profile.name} wants to be friends</p>
                    <p className="truncate text-xs text-mute">{request.note ? `“${request.note}” · ` : ""}{timeAgo(request.at, now)}</p>
                  </div>
                  <IconAction label={`Block ${request.profile.name}`} onClick={() => void act(`block-${request.code}`, () => blockFriend(request.code), "Couldn't block them")}>
                    <Ban size={14} aria-hidden="true" />
                  </IconAction>
                  <IconAction label={`Report ${request.profile.name}`} onClick={() => report({ name: request.profile.name, key: request.code, message: request.note ? { text: request.note, at: request.at } : undefined, canBlock: true })}>
                    <Flag size={14} aria-hidden="true" />
                  </IconAction>
                  <Quiet onClick={() => void act(`decline-${request.code}`, () => declineFriend(request.code), "Couldn't decline it")}>Decline</Quiet>
                  <Bright busy={busy === `accept-${request.code}`} onClick={() => void act(`accept-${request.code}`, () => acceptFriend(request.code), "Couldn't accept it")}>
                    Accept
                  </Bright>
                </Card>
              ))}
              {social.serverInvites.map((invite) => {
                const live = social.friends.find((friend) => friend.code === invite.from)?.hosting.find((server) => server.id === invite.server.id);
                return (
                  <Card key={`${invite.from}-${invite.server.id}`}>
                    <span className="grid size-10 shrink-0 place-items-center rounded-[14px] bg-ember/15 text-ember-soft">
                      <Server size={18} aria-hidden="true" />
                    </span>
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-sm font-bold">
                        {nameOf(invite.from)} invited you to {invite.server.name}
                      </p>
                      <p className="truncate text-xs text-mute">
                        {serverLine(live ?? invite.server)} · {live?.online ? "Up now" : live?.starting ? "Starting up" : "Not running right now"}
                      </p>
                    </div>
                    <Quiet onClick={() => void act(`decline-server-${invite.server.id}`, () => declineServerInvite(invite.from, invite.server.id), "Couldn't decline it")}>Decline</Quiet>
                    <Bright disabled={joining} onClick={() => onJoin(invite.from, live ?? invite.server)}>
                      Join
                    </Bright>
                  </Card>
                );
              })}
              {offers.map((setup) => {
                const coming = installs[`setup:${setup.from}:${setup.id}`]?.update.phase;
                return (
                  <Card key={`setup-${setup.from}-${setup.id}`}>
                    <span className="grid size-10 shrink-0 place-items-center rounded-[14px] bg-sky/15 text-sky">
                      <Boxes size={18} aria-hidden="true" />
                    </span>
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-sm font-bold">
                        {nameOf(setup.from)} shared {setup.name}
                      </p>
                      <p className="truncate text-xs text-mute">
                        {setup.label} · {setup.files} mods and packs · keeps up with theirs
                      </p>
                    </div>
                    <Quiet onClick={() => void leaveSetup(setup.from, setup.id).then(setSetups, (failure: unknown) => notify({ tone: "info", title: "Couldn't decline it", body: failureText(failure) }))}>Decline</Quiet>
                    <Bright busy={coming !== undefined && coming !== "failed"} onClick={() => getSetup(setup.from, setup.id, setup.name)}>
                      Get it
                    </Bright>
                  </Card>
                );
              })}
              {social.invites.map((invite) => (
                <Card key={invite.party.id}>
                  <GroupFace picture={invite.party.picture} />
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-sm font-bold">
                      {nameOf(invite.from)} invited you to {invite.party.name}
                    </p>
                    <p className="truncate text-xs text-mute">
                      Group · {invite.party.members.length} in it · {timeAgo(invite.at, now)}
                    </p>
                  </div>
                  <Quiet onClick={() => void act(`decline-party-${invite.party.id}`, () => declineParty(invite.party.id), "Couldn't decline it")}>Decline</Quiet>
                  <Bright busy={busy === `join-${invite.party.id}`} onClick={() => void act(`join-${invite.party.id}`, () => joinParty(invite.party.id), "Couldn't join it").then((ok) => ok && onOpenGroup(invite.party.id))}>
                    Join
                  </Bright>
                </Card>
              ))}
              {social.outgoing.map((request) => (
                <Card key={request.code} dim>
                  <FriendAvatar face={request.profile.face} name={request.profile.name || "?"} />
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-sm font-bold text-cream-400">{request.profile.name || shortKey(request.code)}</p>
                    <p className="truncate text-xs text-mute">You asked {timeAgo(request.at, now)} · waiting for them to accept</p>
                  </div>
                  <Quiet onClick={() => void act(`cancel-${request.code}`, () => removeFriend(request.code), "Couldn't cancel it")}>Cancel</Quiet>
                </Card>
              ))}
              </AnimatePresence>
            </ul>
          </section>
        )}

        <section aria-labelledby="around-title">
          <div className="mb-3 flex items-baseline justify-between">
            <h2 id="around-title" className="font-display text-lg font-bold">
              Around now
            </h2>
            <span className="text-xs text-mute">
              {around.length} of {social.friends.length} on
            </span>
          </div>
          {around.length === 0 ? (
            <div className="ui-well flex items-center gap-4 rounded-[22px] bg-ink-850 p-5">
              <Ghost size={40} sleeping floating />
              <p className="text-sm leading-relaxed text-mute">Nobody's on right now. You'll get a quiet note in the bell when friends start hosting.</p>
            </div>
          ) : (
            <ul className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
              {around.map((friend) => {
                const presence = presenceOf(friend, now);
                const server = friend.hosting[0];
                return (
                  <li key={friend.code} className="wisp-card lift flex flex-col gap-3 p-4 [--tail:28px]">
                    <div className="flex items-center gap-3">
                      <FriendAvatar face={friend.profile.face} name={friend.name} tone={presence.tone} size="lg" />
                      <div className="min-w-0 flex-1">
                        <p className="truncate font-display text-[15px] font-bold">{friend.name}</p>
                        <p className={cn("line-clamp-2 text-xs leading-snug", presence.tone === "hosting" ? "font-semibold text-ember-soft" : presence.tone === "playing" ? "font-semibold text-moss-soft" : "text-mute")}>{presence.line}</p>
                      </div>
                    </div>
                    {friend.note && <p className="ui-well line-clamp-2 rounded-xl bg-ink-900/60 px-3 py-2 text-xs italic text-cream-400">“{friend.note}”</p>}
                    <div className="mt-auto flex gap-2">
                      <button type="button" onClick={() => onChat(friend.code)} className="ui-btn-secondary flex h-9 flex-1 items-center justify-center gap-1.5 rounded-full bg-cream/8 text-xs font-bold transition-colors hover:bg-cream/15">
                        <MessageCircle size={13} aria-hidden="true" />
                        Message
                      </button>
                      {server && (
                        <button
                          type="button"
                          disabled={joining}
                          onClick={() => onJoin(friend.code, server)}
                          className="tail wag flex h-9 flex-1 items-center justify-center gap-1.5 rounded-full bg-cream text-xs font-bold text-ink-900 [--tail:17px] disabled:opacity-50"
                          title={`${server.name} · ${serverLine(server)}`}
                        >
                          <LogIn size={13} aria-hidden="true" />
                          Join
                        </button>
                      )}
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </section>

        <Groups social={social} onOpen={onOpenGroup} onNew={onNewGroup} faceOf={faceOf} />
      </div>
    </div>
  );
}

function Groups({ social, onOpen, onNew, faceOf }: { social: SocialView; onOpen: (id: string) => void; onNew: () => void; faceOf: (code: string) => string | null }) {
  const none = social.groups.length === 0;
  return (
    <section aria-labelledby="groups-title">
      <div className="mb-3 flex items-center justify-between gap-3">
        <h2 id="groups-title" className="font-display text-lg font-bold">
          Your groups
        </h2>
        {!none && (
          <Button variant="secondary" className="h-9 px-4 text-xs [--tail:18px]" icon={MessageCirclePlus} onClick={onNew}>
            New group
          </Button>
        )}
      </div>
      {none ? (
        <div className="ui-well flex flex-wrap items-center gap-4 rounded-[22px] bg-ink-850 p-5">
          <GroupFace picture="pair" size="lg" />
          <p className="min-w-[200px] flex-1 text-sm leading-relaxed text-mute">One chat for a few of you. Make as many as you like; they stay until you leave them.</p>
          <Button icon={MessageCirclePlus} onClick={onNew}>
            New group
          </Button>
        </div>
      ) : (
        <ul className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
          {social.groups.map((group) => {
            const on = group.membersShown.filter((member) => !member.me && member.status.state !== "offline").length;
            return (
              <li key={group.id}>
                <button type="button" onClick={() => onOpen(group.id)} className="wisp-card lift flex w-full items-center gap-3 p-4 text-left [--tail:28px]">
                  <GroupFace picture={group.picture} members={group.membersShown} faceOf={faceOf} size="lg" />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate font-display text-[15px] font-bold">{group.name}</span>
                    <span className="block truncate text-xs text-mute">{group.members.length === 1 ? "Just you so far" : `${group.members.length} people${on > 0 ? `, ${on} on now` : ""}`}</span>
                  </span>
                  {group.chat.unread > 0 && <span className="ui-count grid h-5 min-w-5 shrink-0 place-items-center rounded-full bg-ember px-1.5 text-[11px] font-bold text-ink-900">{group.chat.unread > 99 ? "99+" : group.chat.unread}</span>}
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

function Card({ children, dim = false }: { children: React.ReactNode; dim?: boolean }) {
  return (
    <m.li {...rowMotion} className={cn("ui-well flex items-center gap-3 rounded-[18px] bg-ink-850 p-3 pr-3.5", dim && "bg-ink-850/60")}>
      {children}
    </m.li>
  );
}

function Quiet({ onClick, children }: { onClick: () => void; children: React.ReactNode }) {
  return (
    <button type="button" onClick={onClick} className="h-9 shrink-0 rounded-full px-3 text-xs font-bold text-cream-300 transition-colors hover:bg-cream/8 hover:text-cream">
      {children}
    </button>
  );
}

function Bright({ onClick, children, busy = false, disabled = false }: { onClick: () => void; children: React.ReactNode; busy?: boolean; disabled?: boolean }) {
  return (
    <button type="button" onClick={onClick} disabled={busy || disabled} className="h-9 shrink-0 rounded-full bg-cream px-4 text-xs font-bold text-ink-900 transition-transform active:scale-95 disabled:opacity-50">
      {children}
    </button>
  );
}

function IconAction({ label, onClick, children }: { label: string; onClick: () => void; children: React.ReactNode }) {
  return (
    <button type="button" aria-label={label} title={label} onClick={onClick} className="grid size-9 shrink-0 place-items-center rounded-full text-mute transition-colors hover:bg-cream/8 hover:text-cream">
      {children}
    </button>
  );
}

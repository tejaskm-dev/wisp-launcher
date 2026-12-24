import { Ban, Bell, BellOff, Crown, Flag, LogIn, LogOut, PartyPopper, Pencil, Server, Star, UserRoundX } from "lucide-react";
import { useEffect, useState } from "react";
import { blockFriend, inviteToParty, leaveParty, removeFriend, setFriendFavorite, setFriendMuted, setFriendNickname } from "../../data/api";
import type { Friend, PartyView, ServerCard, SocialView } from "../../data/types";
import { cn } from "../../lib/cn";
import { presenceOf, serverLine, shortKey } from "../../lib/friends";
import { report } from "../../state/legal";
import { FriendAvatar } from "./FriendAvatar";
import type { Act } from "./useSocial";

const since = (at: number) => new Date(at).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });

/** The right of the Friends page with a friend open: who they are, their servers, and what you can do. */
export function ProfilePane({ friend, social, busy, act, now, joining, onJoin, onGone }: { friend: Friend; social: SocialView; busy: string | null; act: Act; now: number; joining: boolean; onJoin: (code: string, server: ServerCard) => void; onGone: () => void }) {
  const presence = presenceOf(friend, now);
  const [confirm, setConfirm] = useState<"remove" | "block" | null>(null);
  const [editing, setEditing] = useState(false);
  const [nickname, setNickname] = useState(friend.nickname ?? "");
  useEffect(() => {
    setNickname(friend.nickname ?? "");
    setConfirm(null);
    setEditing(false);
  }, [friend.code, friend.nickname]);
  const inParty = social.party?.members.includes(friend.code) ?? false;

  const saveNickname = () => {
    setEditing(false);
    if (nickname.trim() === (friend.nickname ?? "")) return;
    void act("nickname", () => setFriendNickname(friend.code, nickname), "Couldn't change their nickname");
  };

  return (
    <aside aria-label={`About ${friend.name}`} className="flex h-full min-h-0 w-[300px] shrink-0 flex-col overflow-y-auto border-l border-cream/7 p-5">
      <div className="flex flex-col items-center text-center">
        <FriendAvatar face={friend.profile.face} name={friend.name} tone={presence.tone} size="xl" ring="border-ink-900" />
        {editing ? (
          <input
            autoFocus
            value={nickname}
            maxLength={32}
            onChange={(event) => setNickname(event.target.value)}
            onBlur={saveNickname}
            onKeyDown={(event) => {
              if (event.key === "Enter") saveNickname();
              if (event.key === "Escape") (setNickname(friend.nickname ?? ""), setEditing(false));
            }}
            placeholder={friend.profile.name}
            aria-label="Nickname"
            className="mt-4 w-full rounded-xl border border-cream/20 bg-ink-900/70 px-3 py-1.5 text-center font-display text-xl font-bold text-cream outline-none focus:border-cream/40"
          />
        ) : (
          <button type="button" onClick={() => setEditing(true)} className="group mt-4 flex items-center gap-1.5 font-display text-xl font-bold" title="Give them a nickname (only you see it)">
            {friend.name}
            <Pencil size={13} className="text-mute opacity-0 transition-opacity group-hover:opacity-100" aria-hidden="true" />
          </button>
        )}
        {friend.nickname && <p className="text-xs text-mute">{friend.profile.name}</p>}
        <p className={cn("mt-1 text-[13px] font-semibold", presence.tone === "hosting" ? "text-ember-soft" : presence.tone === "playing" ? "text-moss-soft" : "text-mute")}>{presence.line}</p>
        {friend.note && <p className="ui-well mt-3 w-full rounded-2xl bg-ink-850 px-3.5 py-2.5 text-[13px] italic text-cream-300">“{friend.note}”</p>}
      </div>

      {friend.hosting.length > 0 && (
        <section className="mt-6">
          <h3 className="mb-2 text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">Their servers</h3>
          <ul className="flex flex-col gap-2">
            {friend.hosting.map((server) => (
              <li key={server.id} className="wisp-card flex flex-col gap-2.5 p-3.5 [--tail:22px]">
                <div className="flex items-center gap-2.5">
                  <Server size={16} className="shrink-0 text-ember-soft" aria-hidden="true" />
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-sm font-bold">{server.name}</p>
                    <p className="truncate text-xs text-mute">
                      {serverLine(server)} · {server.starting && !server.online ? "starting" : `${server.players}/${server.maxPlayers} on`}
                    </p>
                  </div>
                </div>
                <button type="button" disabled={joining} onClick={() => onJoin(friend.code, server)} className="flex h-9 items-center justify-center gap-1.5 rounded-full bg-cream text-xs font-bold text-ink-900 transition-transform active:scale-[0.98] disabled:opacity-50">
                  <LogIn size={13} aria-hidden="true" />
                  Join {server.name}
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}

      <section className="mt-6 flex flex-col gap-1">
        {social.party?.leading &&
          (inParty ? (
            <p className="flex items-center gap-2 rounded-xl px-3 py-2 text-[13px] font-semibold text-cream-400">
              <PartyPopper size={15} aria-hidden="true" />
              In your party
            </p>
          ) : (
            <PaneButton icon={<PartyPopper size={15} aria-hidden="true" />} disabled={busy === `invite-${friend.code}`} onClick={() => void act(`invite-${friend.code}`, () => inviteToParty(friend.code), "Couldn't send the invite")}>
              Invite to {social.party.name}
            </PaneButton>
          ))}
        <PaneButton icon={<Star size={15} className={friend.favorite ? "fill-amber text-amber" : undefined} aria-hidden="true" />} onClick={() => void act("favorite", () => setFriendFavorite(friend.code, !friend.favorite), "Couldn't change that")}>
          {friend.favorite ? "Favourite" : "Add to favourites"}
        </PaneButton>
        <PaneButton icon={friend.muted ? <BellOff size={15} aria-hidden="true" /> : <Bell size={15} aria-hidden="true" />} onClick={() => void act("mute", () => setFriendMuted(friend.code, !friend.muted), "Couldn't change that")}>
          {friend.muted ? "Muted: messages don't alert" : "Mute alerts from them"}
        </PaneButton>
      </section>

      <p className="mt-6 text-xs text-mute">
        Friends since {since(friend.since)}
        <br />
        <span className="font-mono text-mute-2" title={friend.code}>
          {shortKey(friend.code)}
        </span>
      </p>

      <section className="mt-auto flex flex-col gap-1 border-t border-cream/7 pt-4">
        {confirm ? (
          <div className="rounded-2xl bg-coral/10 p-3.5">
            <p className="text-[13px] font-bold">{confirm === "remove" ? `Remove ${friend.name}?` : `Block ${friend.name}?`}</p>
            <p className="mt-1 text-xs leading-relaxed text-mute">{confirm === "remove" ? "Your chat with them goes too. You can add each other again later." : "They're removed, and nothing they send gets through, requests included."}</p>
            <div className="mt-3 flex gap-2">
              <button
                type="button"
                onClick={() => void act(confirm, () => (confirm === "remove" ? removeFriend(friend.code) : blockFriend(friend.code)), confirm === "remove" ? "Couldn't remove them" : "Couldn't block them").then((ok) => ok && onGone())}
                className="h-8 rounded-full bg-coral px-3.5 text-xs font-bold text-ink-900"
              >
                {confirm === "remove" ? "Remove" : "Block"}
              </button>
              <button type="button" onClick={() => setConfirm(null)} className="h-8 rounded-full px-3 text-xs font-bold text-cream-300 hover:bg-cream/8">
                Keep
              </button>
            </div>
          </div>
        ) : (
          <>
            <PaneButton danger icon={<UserRoundX size={15} aria-hidden="true" />} onClick={() => setConfirm("remove")}>
              Remove friend
            </PaneButton>
            <PaneButton danger icon={<Ban size={15} aria-hidden="true" />} onClick={() => setConfirm("block")}>
              Block
            </PaneButton>
            <PaneButton danger icon={<Flag size={15} aria-hidden="true" />} onClick={() => report({ name: friend.name, key: friend.code, friendCode: friend.friendCode, canBlock: true })}>
              Report
            </PaneButton>
          </>
        )}
      </section>
    </aside>
  );
}

/** The right of the Friends page with the party open: who's in it. */
export function PartyPane({ party, busy, act, faceOf, onLeft }: { party: PartyView; busy: string | null; act: Act; faceOf: (code: string) => string | null; onLeft: () => void }) {
  return (
    <aside aria-label={party.name} className="flex h-full min-h-0 w-[300px] shrink-0 flex-col overflow-y-auto border-l border-cream/7 p-5">
      <h3 className="mb-3 text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">In the party · {party.membersShown.length}</h3>
      <ul className="flex flex-col gap-2.5">
        {party.membersShown.map((member) => {
          const playing = member.status.state === "playing";
          return (
            <li key={member.code} className="flex items-center gap-3">
              <FriendAvatar face={member.face ?? faceOf(member.code)} name={member.name} tone={playing ? "playing" : member.status.state === "online" ? "online" : "offline"} />
              <div className="min-w-0 flex-1">
                <p className="flex items-center gap-1.5 truncate text-sm font-bold">
                  {member.name}
                  {member.me && <span className="font-normal text-mute">(you)</span>}
                  {member.leader && <Crown size={12} className="text-amber-soft" aria-label="Leader" />}
                </p>
                <p className={cn("truncate text-xs", playing ? "font-semibold text-moss-soft" : "text-mute")}>
                  {member.status.state === "playing" ? [member.status.label, member.status.world].filter(Boolean).join(" · ") || "Playing" : member.status.state === "online" ? "In Wisp" : "Offline"}
                </p>
              </div>
            </li>
          );
        })}
      </ul>
      {party.leading && <p className="mt-4 text-xs leading-relaxed text-mute">Invite friends from their profile.</p>}
      <button
        type="button"
        onClick={() => void act("leave", leaveParty, "Couldn't leave the party").then((ok) => ok && onLeft())}
        disabled={busy === "leave"}
        className="mt-auto flex h-10 items-center justify-center gap-1.5 rounded-full border border-cream/15 text-xs font-bold text-cream-300 transition-colors hover:border-cream/35 hover:text-cream"
      >
        <LogOut size={13} aria-hidden="true" />
        {party.leading ? "End the party" : "Leave the party"}
      </button>
    </aside>
  );
}

export function PaneButton({ icon, onClick, children, danger = false, disabled = false }: { icon: React.ReactNode; onClick: () => void; children: React.ReactNode; danger?: boolean; disabled?: boolean }) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className={cn("flex items-center gap-2.5 rounded-xl px-3 py-2 text-left text-[13px] font-semibold transition-colors disabled:opacity-50", danger ? "text-coral hover:bg-coral/10" : "text-cream-300 hover:bg-cream/[0.06] hover:text-cream")}
    >
      {icon}
      {children}
    </button>
  );
}

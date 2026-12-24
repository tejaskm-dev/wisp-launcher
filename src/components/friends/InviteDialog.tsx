import { Link2, MessageCirclePlus, Search, Server, UserPlus } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { createParty, getHostedServers, inviteToParty, inviteToServer } from "../../data/api";
import type { Friend, HostedView, PartyView, SocialView } from "../../data/types";
import { cn } from "../../lib/cn";
import { filterFriends, presenceOf } from "../../lib/friends";
import { inviteLink } from "../../lib/links";
import { useApp } from "../../state/AppContext";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { CopyButton } from "./CopyButton";
import { FriendAvatar } from "./FriendAvatar";
import { newestOwn } from "./GroupDialog";
import { GroupFace } from "./GroupFace";
import { failureText, type Act } from "./useSocial";

/** Who's invited where: one friend to any of your places, or any friend to one of them. */
export type Inviting = { kind: "friend"; code: string } | { kind: "party"; id: string } | { kind: "server"; id: string };

/** With more friends than this, there's a box to find one. */
const MANY = 7;

/** The button above a chat that opens it. */
export function InviteButton({ onClick, className }: { onClick: () => void; className?: string }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={cn("ui-btn-secondary flex h-9 shrink-0 items-center gap-1.5 rounded-full border border-cream/15 px-3.5 text-xs font-bold text-cream-300 transition-colors hover:border-cream/35 hover:text-cream", className)}
    >
      <UserPlus size={14} aria-hidden="true" />
      Invite
    </button>
  );
}

interface InviteDialogProps {
  inviting: Inviting | null;
  onClose: () => void;
  social: SocialView | null;
  act: Act;
  now: number;
}

/**
 * Inviting, from the chat you're in: a friend to a group or a server of yours, or friends to the
 * group or the server whose chat it is. Who isn't on your list yet gets a link.
 */
export function InviteDialog({ inviting, onClose, social, act, now }: InviteDialogProps) {
  const { notify } = useApp();
  const [servers, setServers] = useState<HostedView[] | null>(null);
  const [sending, setSending] = useState<string | null>(null);
  /** Asked to a group since this opened, `group-friend` (servers keep who was invited themselves). */
  const [asked, setAsked] = useState<string[]>([]);
  const [find, setFind] = useState("");
  // It keeps what it showed while it closes.
  const [shown, setShown] = useState(inviting);
  if (inviting && inviting !== shown) setShown(inviting);

  const open = inviting !== null;
  const wantsServers = open && inviting.kind !== "party";
  useEffect(() => {
    if (!open) return;
    setAsked([]);
    setFind("");
  }, [open]);
  useEffect(() => {
    if (!wantsServers) return;
    let active = true;
    getHostedServers().then(
      (found) => active && setServers(found),
      () => active && setServers([]),
    );
    return () => {
      active = false;
    };
  }, [wantsServers]);

  if (!shown) return null;
  const on = social?.enabled ?? false;
  const groups = social?.groups ?? [];
  const party = shown.kind === "party" ? (groups.find((group) => group.id === shown.id) ?? null) : null;
  const friend = shown.kind === "friend" ? (social?.friends.find((candidate) => candidate.code === shown.code) ?? null) : null;
  const server = shown.kind === "server" ? (servers?.find((candidate) => candidate.id === shown.id) ?? null) : null;

  const toGroup = async (id: string, code: string) => {
    setSending(`${id}-${code}`);
    if (await act(`invite-${code}`, () => inviteToParty(code, id), "Couldn't invite them")) setAsked((before) => [...before, `${id}-${code}`]);
    setSending(null);
  };
  const newGroup = async (one: Friend) => {
    setSending("new");
    let made: string | null = null;
    const name = (social?.profile.name ? `${social.profile.name} and ${one.name}` : `${one.name}'s group`).slice(0, 32).trim();
    const done = await act(
      "group",
      async () => {
        const next = await createParty(name);
        made = newestOwn(next)?.id ?? null;
        return next;
      },
      "Couldn't make the group",
    );
    if (done && made) await toGroup(made, one.code);
    setSending(null);
  };
  const toServer = async (id: string, code: string) => {
    setSending(`${id}-${code}`);
    try {
      const next = await inviteToServer(id, code);
      setServers((before) => before?.map((one) => (one.id === id ? next : one)) ?? null);
    } catch (failure: unknown) {
      notify({ tone: "info", title: "Couldn't send the invite", body: failureText(failure) });
    } finally {
      setSending(null);
    }
  };

  const leaderOf = (group: PartyView) => group.membersShown.find((member) => member.leader)?.name ?? "its leader";
  /** Why nobody can be invited to a group from here, if so. */
  const closed = (group: PartyView) => (!group.leading && !group.open ? `Only ${leaderOf(group)} can invite to it` : group.members.length >= group.limit ? `Full, with ${group.limit} people in it` : null);
  const people = filterFriends(social?.friends ?? [], "all", find, now);

  const pickFriends = (row: (one: Friend) => { line?: string; button: string; again?: boolean; done?: boolean; key: string; press: () => void }) =>
    !on ? (
      <Said>Friends is off. Turn it on, on the Friends page, to invite friends here.</Said>
    ) : social?.friends.length === 0 ? (
      <Said>Nobody on your friends list yet. The link below works for anyone.</Said>
    ) : (
      <>
        {(social?.friends.length ?? 0) > MANY && (
          <label className="ui-field mb-3 flex h-11 items-center gap-2.5 rounded-xl border border-cream/12 bg-ink-900/60 px-3.5 focus-within:border-cream/35">
            <Search size={15} className="shrink-0 text-mute" aria-hidden="true" />
            <input autoFocus value={find} onChange={(event) => setFind(event.target.value)} placeholder="Find a friend" aria-label="Find a friend" className="min-w-0 flex-1 bg-transparent text-sm text-cream outline-none placeholder:text-mute-2" />
          </label>
        )}
        <ul aria-label="Friends" className="flex max-h-[min(340px,42vh)] flex-col gap-1 overflow-y-auto">
          {people.map((one) => {
            const presence = presenceOf(one, now);
            const { line, button, again, done, key, press } = row(one);
            return (
              <Row key={one.code} icon={<FriendAvatar face={one.profile.face} name={one.name} tone={presence.tone} />} title={one.name} line={line ?? presence.line}>
                {done ? null : (
                  <Button variant={again ? "secondary" : "primary"} className="h-9 px-4 text-xs [--tail:18px]" disabled={sending !== null} onClick={press} aria-label={`${button} ${one.name}`}>
                    {sending === key ? "Sending…" : button}
                  </Button>
                )}
              </Row>
            );
          })}
          {people.length === 0 && <Said>No friend by that name.</Said>}
        </ul>
      </>
    );

  const yourLink = social?.friendCode && on && (
    <ShareLink title="Not on your list yet?" line="Send them your link. It adds you as a friend, then you can invite them." code={social.friendCode} />
  );

  let title = "Invite friends";
  let description = "";
  let body: ReactNode;
  if (shown.kind === "friend") {
    title = friend ? `Invite ${friend.name}` : title;
    description = "They get it in your chat, with a button to join.";
    body = friend && (
      <ul className="flex flex-col gap-1">
        <Row icon={<Tile icon={<MessageCirclePlus size={18} aria-hidden="true" />} />} title="A new group" line="One chat for a few of you">
          <Send busy={sending === "new"} disabled={sending !== null} onClick={() => void newGroup(friend)}>
            Make and invite
          </Send>
        </Row>
        {groups.map((group) => {
          const inside = group.members.includes(friend.code);
          const why = closed(group);
          const key = `${group.id}-${friend.code}`;
          const invited = asked.includes(key);
          return (
            <Row key={group.id} icon={<GroupFace picture={group.picture} members={group.membersShown} faceOf={(code) => social?.friends.find((one) => one.code === code)?.profile.face ?? null} />} title={group.name} line={inside ? "They're in it" : (why ?? (invited ? "Invited" : group.members.length === 1 ? "Group, just you so far" : `Group, ${group.members.length} people`))}>
              {!inside && !why && (
                <Send busy={sending === key} disabled={sending !== null} again={invited} onClick={() => void toGroup(group.id, friend.code)}>
                  {invited ? "Invite again" : "Invite"}
                </Send>
              )}
            </Row>
          );
        })}
        {servers?.map((one) => {
          const invited = one.invited.includes(friend.code);
          return (
            <Row
              key={one.id}
              icon={<Tile icon={<Server size={18} aria-hidden="true" />} />}
              title={one.name}
              line={one.friendsIn.includes(friend.code) ? "They're on it" : `${invited ? "Invited, " : ""}${one.state === "running" ? (invited ? "running now" : "Running now") : invited ? "they can join once it runs" : "Not running right now"}`}
            >
              {!one.friendsIn.includes(friend.code) && (
                <Send busy={sending === `${one.id}-${friend.code}`} disabled={sending !== null} again={invited} onClick={() => void toServer(one.id, friend.code)}>
                  {invited ? "Invite again" : "Invite"}
                </Send>
              )}
            </Row>
          );
        })}
        {servers?.length === 0 && <Said>Servers you create on the Servers page show up here too.</Said>}
      </ul>
    );
  } else if (shown.kind === "party") {
    title = party ? `Invite to ${party.name}` : title;
    if (party && closed(party)) {
      body = <Said>{!party.leading && !party.open ? `Only ${leaderOf(party)} can invite people here. Ask them to bring your friend in.` : `${closed(party)}.`}</Said>;
    } else {
      description = "They get it in your chat with them.";
      body = party && (
        <>
          {pickFriends((one) => {
            const inside = party.members.includes(one.code);
            const invited = asked.includes(`${party.id}-${one.code}`);
            return { line: inside ? "In the group" : invited ? "Invited" : undefined, done: inside, again: invited, button: invited ? "Invite again" : "Invite", key: `${party.id}-${one.code}`, press: () => void toGroup(party.id, one.code) };
          })}
          {yourLink}
        </>
      );
    }
  } else {
    title = server ? `Invite to ${server.name}` : title;
    description = "They get it in your chat, with a button to join.";
    body = server && (
      <>
        {pickFriends((one) => {
          const inside = server.friendsIn.includes(one.code);
          const invited = server.invited.includes(one.code);
          return { line: inside ? "On it now" : invited ? "Invited" : undefined, done: inside, again: invited, button: invited ? "Invite again" : "Invite", key: `${server.id}-${one.code}`, press: () => void toServer(server.id, one.code) };
        })}
        {server.code && <ShareLink title="Anyone else" line="Whoever has this link can join, so send it to people you trust." code={server.code} />}
      </>
    );
  }

  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={title}
      description={description || undefined}
      footer={
        <Button variant="secondary" onClick={onClose}>
          Done
        </Button>
      }
    >
      {body}
    </Dialog>
  );
}

function Row({ icon, title, line, children }: { icon: ReactNode; title: string; line: string; children?: ReactNode }) {
  return (
    <li className="ui-row flex min-h-[60px] items-center gap-3 rounded-2xl px-2 py-2">
      {icon}
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm font-bold">{title}</p>
        <p className="truncate text-xs text-mute">{line}</p>
      </div>
      {children}
    </li>
  );
}

const Tile = ({ icon }: { icon: ReactNode }) => <span className="grid size-10 shrink-0 place-items-center rounded-[14px] bg-ember/15 text-ember-soft">{icon}</span>;

function Send({ busy, disabled, again = false, onClick, children }: { busy: boolean; disabled: boolean; again?: boolean; onClick: () => void; children: string }) {
  return (
    <Button variant={again ? "secondary" : "primary"} className="h-9 px-4 text-xs [--tail:18px]" disabled={disabled} onClick={onClick}>
      {busy ? "Sending…" : children}
    </Button>
  );
}

const Said = ({ children }: { children: string }) => <p className="px-2 py-2.5 text-sm leading-relaxed text-mute">{children}</p>;

/** A link to send to someone who isn't on the list. */
function ShareLink({ title, line, code }: { title: string; line: string; code: string }) {
  return (
    <div className="ui-well mt-4 flex items-center gap-3 rounded-2xl bg-ink-900/50 p-3.5">
      <div className="min-w-0 flex-1">
        <p className="text-sm font-bold">{title}</p>
        <p className="text-xs leading-relaxed text-mute">{line}</p>
      </div>
      <CopyButton value={inviteLink(code)} label="Copy link" icon={Link2} />
    </div>
  );
}

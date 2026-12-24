import { Link2, PartyPopper, Search, Server, UserPlus } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { createParty, getHostedServers, inviteToParty, inviteToServer } from "../../data/api";
import type { Friend, HostedView, SocialView } from "../../data/types";
import { cn } from "../../lib/cn";
import { filterFriends, presenceOf } from "../../lib/friends";
import { inviteLink } from "../../lib/links";
import { useApp } from "../../state/AppContext";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { CopyButton } from "./CopyButton";
import { FriendAvatar } from "./FriendAvatar";
import { failureText, type Act } from "./useSocial";

/** Who's invited where: one friend to any of your places, or any friend to one of them. */
export type Inviting = { kind: "friend"; code: string } | { kind: "party" } | { kind: "server"; id: string };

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
 * Inviting, from the chat you're in: a friend to your party or a server of yours, or friends to the
 * party or the server whose chat it is. Who isn't on your list yet gets a link.
 */
export function InviteDialog({ inviting, onClose, social, act, now }: InviteDialogProps) {
  const { notify } = useApp();
  const [servers, setServers] = useState<HostedView[] | null>(null);
  const [sending, setSending] = useState<string | null>(null);
  /** Asked to the party since this opened (servers keep who was invited themselves). */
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
  const party = social?.party ?? null;
  const friend = shown.kind === "friend" ? (social?.friends.find((candidate) => candidate.code === shown.code) ?? null) : null;
  const server = shown.kind === "server" ? (servers?.find((candidate) => candidate.id === shown.id) ?? null) : null;

  const toParty = async (code: string) => {
    setSending(`party-${code}`);
    if (await act(`invite-${code}`, () => inviteToParty(code), "Couldn't invite them")) setAsked((before) => [...before, code]);
    setSending(null);
  };
  const newParty = async (code: string) => {
    setSending(`party-${code}`);
    const name = `${social?.profile.name || "My"}${social?.profile.name ? "'s" : ""} party`.slice(0, 32);
    if (await act("party", () => createParty(name), "Couldn't start a party")) await toParty(code);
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

  const leader = party?.membersShown.find((member) => member.leader)?.name ?? "its leader";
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
    const key = `party-${shown.code}`;
    body = friend && (
      <ul className="flex flex-col gap-1">
        {!party ? (
          <Row icon={<Tile icon={<PartyPopper size={18} aria-hidden="true" />} />} title="A new party" line="One chat for a few of you">
            <Send busy={sending === key} disabled={sending !== null} onClick={() => void newParty(friend.code)}>
              Start and invite
            </Send>
          </Row>
        ) : (
          <Row
            icon={<Tile icon={<PartyPopper size={18} aria-hidden="true" />} />}
            title={party.name}
            line={party.members.includes(friend.code) ? "They're in it" : !party.leading ? `Only ${leader} can invite to it` : asked.includes(friend.code) ? "Invited" : `Party, ${party.members.length} in it`}
          >
            {party.leading && !party.members.includes(friend.code) && (
              <Send busy={sending === key} disabled={sending !== null} again={asked.includes(friend.code)} onClick={() => void toParty(friend.code)}>
                {asked.includes(friend.code) ? "Invite again" : "Invite"}
              </Send>
            )}
          </Row>
        )}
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
    if (party && !party.leading) {
      body = <Said>{`Only ${leader} can invite people here, because they started the party. Ask them to bring your friend in.`}</Said>;
    } else {
      description = "They get it in your chat with them.";
      body = party && (
        <>
          {pickFriends((one) => {
            const inside = party.members.includes(one.code);
            const invited = asked.includes(one.code);
            return { line: inside ? "In the party" : invited ? "Invited" : undefined, done: inside, again: invited, button: invited ? "Invite again" : "Invite", key: `party-${one.code}`, press: () => void toParty(one.code) };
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

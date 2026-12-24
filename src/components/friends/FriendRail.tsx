import { Ban, Check, ChevronDown, Copy, Flag, Link2, LogIn, MessageCircle, MessageCirclePlus, Search, Star, UserMinus, UserPlus, Volume2, VolumeX, X } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { blockFriend, removeFriend, setAvailability, setFriendFavorite, setFriendMuted, setStatusText, unblockFriend } from "../../data/api";
import type { Availability, Friend, PartyView, ServerCard, ServerChatSummary, SocialView } from "../../data/types";
import { cn } from "../../lib/cn";
import { AVAILABILITY, filterFriends, firstServers, joinableServer, listServers, presenceOf, sectionFriends, type FriendTab, type PresenceTone } from "../../lib/friends";
import { inviteLink } from "../../lib/links";
import { timeAgo } from "../../lib/format";
import { useLatest } from "../../lib/hooks";
import { report } from "../../state/legal";
import { Button } from "../ui/Button";
import { ContextMenu, type MenuAt, type MenuItem } from "../ui/ContextMenu";
import { Dialog } from "../ui/Dialog";
import { Popover } from "../ui/Popover";
import { FriendAvatar, PresenceDot } from "./FriendAvatar";
import { GroupFace } from "./GroupFace";
import { RailRow } from "./RailRow";
import { openServer, sameSelection, stepThrough, type Selection } from "./selection";
import { ServerList, type ServerDoes } from "./ServerList";
import type { Act } from "./useSocial";

const TONE_OF: Record<Availability, PresenceTone> = { online: "online", away: "away", busy: "busy", invisible: "offline" };

interface FriendRailProps {
  social: SocialView;
  /** The servers you're in, and what can be done with them. */
  servers?: ServerChatSummary[];
  serverDoes?: ServerDoes;
  selected: Selection;
  onSelect: (selection: Selection) => void;
  onAddFriend: () => void;
  onNewGroup: () => void;
  busy: string | null;
  act: Act;
  now: number;
  onJoin: (code: string, server: ServerCard) => void;
  /** A join is under way: no second one. */
  joining: boolean;
}

/** ⌘ on a Mac, Ctrl elsewhere, for shortcut hints. */
const MOD = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform) ? "⌘" : "Ctrl+";

/** Whether a key press landed in something being typed in. */
const typing = (target: EventTarget | null) => target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));

const NO_SERVERS: ServerChatSummary[] = [];

/**
 * The left of the Friends page: you, then everyone, as a chat app lists them. Group chats come
 * first (your groups, then the servers you're in: that's where friends are), then friends by who's
 * around.
 */
export function FriendRail({ social, servers = NO_SERVERS, serverDoes, selected, onSelect, onAddFriend, onNewGroup, busy, act, now, onJoin, joining }: FriendRailProps) {
  const [tab, setTab] = useState<FriendTab>("online");
  const [query, setQuery] = useState("");
  const [menu, setMenu] = useState<{ at: MenuAt; friend: Friend } | null>(null);
  const [confirm, setConfirm] = useState<{ kind: "remove" | "block"; friend: Friend } | null>(null);
  const search = useRef<HTMLInputElement>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  const pending = social.incoming.length + social.outgoing.length;
  const shown = filterFriends(social.friends, tab === "online" ? "online" : "all", query, now);
  const wanted = query.trim().toLowerCase();
  const groups = social.groups.filter((group) => !wanted || group.name.toLowerCase().includes(wanted));
  const [allServers, setAllServers] = useState(false);
  const open = openServer(selected);
  const matching = listServers(servers, tab, query, open);
  const listed = allServers || query.trim() ? matching : firstServers(matching, open);
  const online = social.friends.filter((friend) => presenceOf(friend, now).tone !== "offline").length;
  const tabs: { id: FriendTab; label: string; count?: number }[] = [
    { id: "online", label: "Online", count: online },
    { id: "all", label: "All", count: social.friends.length },
    { id: "pending", label: "Requests", count: pending },
    { id: "blocked", label: "Blocked", count: social.blocked.length },
  ];

  const tabList = useRef<HTMLDivElement>(null);
  const [pill, setPill] = useState<{ left: number; width: number } | null>(null);
  useLayoutEffect(() => {
    const list = tabList.current;
    if (!list) return;
    const place = () => {
      const chosen = list.querySelector<HTMLElement>("[role=tab][aria-selected=true]");
      if (chosen) setPill((current) => (current && current.left === chosen.offsetLeft && current.width === chosen.offsetWidth ? current : { left: chosen.offsetLeft, width: chosen.offsetWidth }));
    };
    place();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(place);
    list.querySelectorAll("[role=tab]").forEach((element) => observer.observe(element));
    return () => observer.disconnect();
  }, [tab]);

  // The order chats show in, for stepping through them from the keyboard.
  const order: Selection[] =
    tab === "online" || tab === "all"
      ? [
          ...groups.map((group): Selection => ({ kind: "party", id: group.id })),
          ...listed.map((server): Selection => ({ kind: "server", conversation: server.conversation })),
          ...sectionFriends(shown, now).flatMap((section) => section.friends.map((friend): Selection => ({ kind: "friend", code: friend.code }))),
        ]
      : [];
  const inOrder = useLatest(order);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (document.querySelector("[role=dialog], [role=menu]")) return;
      const mod = event.metaKey || event.ctrlKey;
      if ((mod && event.key.toLowerCase() === "f") || (event.key === "/" && !typing(event.target))) {
        event.preventDefault();
        search.current?.focus();
        search.current?.select();
      } else if (mod && event.shiftKey && event.key.toLowerCase() === "a") {
        event.preventDefault();
        onAddFriend();
      } else if (event.altKey && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
        const next = stepThrough(inOrder.current, selected, event.key === "ArrowDown" ? 1 : -1);
        if (!next) return;
        event.preventDefault();
        onSelect(next);
      } else if (event.key === "Escape" && !typing(event.target) && selected.kind !== "home") {
        onSelect({ kind: "home" });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [inOrder, selected, onSelect, onAddFriend]);

  const searches = servers.length > 0 ? "Search friends and servers" : "Search friends";

  const menuItems = (friend: Friend): MenuItem[] => {
    const server = joinableServer(friend);
    return [
      { label: "Message", icon: MessageCircle, onSelect: () => onSelect({ kind: "friend", code: friend.code }) },
      ...(server ? [{ label: `Join ${server.name}`, icon: LogIn, disabled: joining, onSelect: () => onJoin(friend.code, server) }] : []),
      { kind: "separator" },
      { label: friend.favorite ? "Remove from favourites" : "Add to favourites", icon: Star, onSelect: () => void act(`favorite-${friend.code}`, () => setFriendFavorite(friend.code, !friend.favorite), "Couldn't change it") },
      { label: friend.muted ? "Unmute alerts" : "Mute alerts", icon: friend.muted ? Volume2 : VolumeX, onSelect: () => void act(`mute-${friend.code}`, () => setFriendMuted(friend.code, !friend.muted), "Couldn't change it") },
      { label: "Copy friend code", icon: Copy, disabled: !friend.friendCode, onSelect: () => void navigator.clipboard?.writeText(friend.friendCode ?? "") },
      { kind: "separator" },
      { label: "Remove friend", icon: UserMinus, danger: true, onSelect: () => setConfirm({ kind: "remove", friend }) },
      { label: "Block", icon: Ban, danger: true, onSelect: () => setConfirm({ kind: "block", friend }) },
      { label: "Report", icon: Flag, danger: true, onSelect: () => report({ name: friend.name, key: friend.code, friendCode: friend.friendCode, canBlock: true }) },
    ];
  };

  return (
    <aside aria-label="Friends" className="flex h-full min-h-0 w-[min(300px,32%)] min-w-[264px] shrink-0 flex-col border-r border-cream/[0.05] bg-ink-950/25">
      <ContextMenu at={menu?.at ?? null} items={menu ? menuItems(menu.friend) : []} label={menu ? `${menu.friend.name}` : "Friend"} onClose={closeMenu} />
      <Dialog
        open={confirm !== null}
        onClose={() => setConfirm(null)}
        title={confirm ? (confirm.kind === "remove" ? `Remove ${confirm.friend.name}?` : `Block ${confirm.friend.name}?`) : ""}
        description={confirm?.kind === "remove" ? "You'll stop seeing each other online and your chat goes. You can add each other again later." : "They can't send you requests or messages, and they're taken off your friends. Unblock them any time under Blocked."}
        footer={
          <>
            <Button variant="secondary" onClick={() => setConfirm(null)}>
              Cancel
            </Button>
            <Button
              onClick={() => {
                if (!confirm) return;
                const { kind, friend } = confirm;
                setConfirm(null);
                void act(`${kind}-${friend.code}`, () => (kind === "remove" ? removeFriend(friend.code) : blockFriend(friend.code)), kind === "remove" ? "Couldn't remove them" : "Couldn't block them");
              }}
            >
              {confirm?.kind === "block" ? "Block" : "Remove"}
            </Button>
          </>
        }
      >
        {null}
      </Dialog>
      <You social={social} act={act} busy={busy} onHome={() => onSelect({ kind: "home" })} homeSelected={selected.kind === "home"} />

      <div className="flex flex-col gap-2.5 px-4 pb-3">
        <div className="grid grid-cols-2 gap-2">
          <button
            type="button"
            onClick={onAddFriend}
            title={`Add a friend (${MOD}Shift+A)`}
            className="tail wag flex h-10 items-center justify-center gap-1.5 whitespace-nowrap rounded-full bg-cream text-[13px] font-bold text-ink-900 transition-transform [--tail:20px] active:scale-[0.98]"
          >
            <UserPlus size={15} aria-hidden="true" />
            Add friend
          </button>
          <button
            type="button"
            onClick={onNewGroup}
            className="ui-btn-secondary flex h-10 items-center justify-center gap-1.5 whitespace-nowrap rounded-full border border-cream/15 text-[13px] font-bold text-cream-300 transition-[color,border-color,transform] hover:border-cream/35 hover:text-cream active:scale-[0.98]"
          >
            <MessageCirclePlus size={15} aria-hidden="true" />
            New group
          </button>
        </div>
        <label className="ui-field flex h-9 items-center gap-2 rounded-xl border border-cream/8 bg-ink-900/60 px-3 focus-within:border-cream/25">
          <Search size={14} className="shrink-0 text-mute" aria-hidden="true" />
          <span className="sr-only">{searches}</span>
          <input
            ref={search}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape") {
                setQuery("");
                event.currentTarget.blur();
              } else if (event.key === "Enter" && order[0]) {
                onSelect(order[0]);
              }
            }}
            placeholder={searches}
            className="min-w-0 flex-1 bg-transparent text-[13px] text-cream outline-none placeholder:text-mute-2"
          />
          {!query && <kbd className="rounded-md border border-cream/10 px-1.5 font-sans text-[10px] font-semibold text-mute-2">/</kbd>}
          {query && (
            <button type="button" onClick={() => setQuery("")} aria-label="Clear the search" className="text-mute hover:text-cream">
              <X size={13} aria-hidden="true" />
            </button>
          )}
        </label>
        <div ref={tabList} role="tablist" aria-label="Show" className="relative flex gap-0.5 rounded-xl bg-ink-900/60 p-0.5">
          {/* One pill that glides to the chosen tab (tabs differ in width, so it measures them). */}
          {pill && <span aria-hidden="true" className="absolute inset-y-0.5 left-0 rounded-[10px] bg-cream/12 transition-[transform,width] duration-300" style={{ width: pill.width, transform: `translateX(${pill.left}px)` }} />}
          {tabs.map((option) => (
            <button
              key={option.id}
              type="button"
              role="tab"
              aria-selected={tab === option.id}
              onClick={() => setTab(option.id)}
              className={cn("relative flex h-7 flex-1 items-center justify-center gap-1 rounded-[10px] text-[12px] font-bold transition-colors", tab === option.id ? "text-cream" : "text-mute hover:text-cream")}
            >
              {option.label}
              {option.id === "pending" && social.incoming.length > 0 ? (
                <span className="ui-count grid min-w-4 place-items-center rounded-full bg-ember px-1 text-[10px] text-ink-900">{social.incoming.length}</span>
              ) : null}
            </button>
          ))}
        </div>
      </div>

      <div key={tab} className="swap-in min-h-0 flex-1 overflow-y-auto px-2 pb-4">
        {tab === "pending" ? (
          <Pending social={social} now={now} onOpen={() => onSelect({ kind: "home" })} />
        ) : tab === "blocked" ? (
          <BlockedList social={social} act={act} busy={busy} now={now} />
        ) : (
          <>
            {groups.length > 0 && (
              <section aria-label="Groups" className="mt-2">
                <h3 className="px-3 pb-1 pt-2 text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">
                  Groups <span className="tabular-nums">· {groups.length}</span>
                </h3>
                <ul>
                  {groups.map((group) => (
                    <li key={group.id}>
                      <GroupRow group={group} faceOf={(code) => social.friends.find((friend) => friend.code === code)?.profile.face ?? null} selected={sameSelection(selected, { kind: "party", id: group.id })} onClick={() => onSelect({ kind: "party", id: group.id })} />
                    </li>
                  ))}
                </ul>
              </section>
            )}
            {serverDoes && <ServerList servers={listed} count={matching.length} expanded={allServers} onExpand={setAllServers} selected={selected} onSelect={onSelect} does={serverDoes} />}
            {shown.length === 0 ? (
              // With a server or a group found, there's no need to say that no friend was.
              query && matching.length + groups.length > 0 ? null : (
                <p className="px-3 py-6 text-center text-[13px] leading-relaxed text-mute">
                  {query ? (servers.length > 0 ? `Nothing matches "${query}".` : `No friends match "${query}".`) : social.friends.length === 0 ? "No friends yet. Add one with their friend code." : matching.length > 0 ? "No friends are on right now." : "Nobody's on right now."}
                </p>
              )
            ) : (
              sectionFriends(shown, now).map((section) => (
                <section key={section.key} aria-label={section.title} className="mt-2">
                  <h3 className="px-3 pb-1 pt-2 text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">
                    {section.title} <span className="tabular-nums">· {section.friends.length}</span>
                  </h3>
                  <ul>
                    {section.friends.map((friend) => (
                      <li key={friend.code}>
                        <FriendRow
                          friend={friend}
                          now={now}
                          selected={sameSelection(selected, { kind: "friend", code: friend.code })}
                          onClick={() => onSelect({ kind: "friend", code: friend.code })}
                          onMenu={(at) => setMenu({ at, friend })}
                          onJoin={joining ? null : (server) => onJoin(friend.code, server)}
                        />
                      </li>
                    ))}
                  </ul>
                </section>
              ))
            )}
          </>
        )}
      </div>
    </aside>
  );
}

function GroupRow({ group, faceOf, selected, onClick }: { group: PartyView; faceOf: (code: string) => string | null; selected: boolean; onClick: () => void }) {
  const { last, unread } = group.chat;
  const who = last && last.kind?.type !== "notice" ? group.membersShown.find((member) => member.code === last.from) : undefined;
  return (
    <RailRow selected={selected} onClick={onClick} unread={selected ? 0 : unread}>
      <GroupFace picture={group.picture} members={group.membersShown} faceOf={faceOf} />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-sm font-bold">{group.name}</span>
        <span className="block truncate text-xs text-mute">{last ? `${who ? `${who.me ? "You" : who.name}: ` : ""}${last.text}` : group.members.length === 1 ? "Just you so far" : `${group.members.length} people`}</span>
      </span>
    </RailRow>
  );
}

function FriendRow({ friend, now, selected, onClick, onMenu, onJoin }: { friend: Friend; now: number; selected: boolean; onClick: () => void; onMenu: (at: MenuAt) => void; onJoin: ((server: ServerCard) => void) | null }) {
  const presence = presenceOf(friend, now);
  const offline = presence.tone === "offline";
  const server = joinableServer(friend);
  return (
    <div className="relative">
    <RailRow selected={selected} onClick={onClick} onMenu={onMenu} unread={friend.unread} className={server ? "pr-[68px]" : undefined}>
      <FriendAvatar face={friend.profile.face} name={friend.name} tone={presence.tone} ring={selected ? "border-ink-750" : "border-ink-900"} className={cn(offline && "opacity-60")} />
      <span className="min-w-0 flex-1">
        <span className={cn("flex items-center gap-1.5 truncate text-sm font-bold", offline && "text-cream-400")}>
          <span className="truncate">{friend.name}</span>
          {friend.favorite && <Star size={11} className="shrink-0 fill-amber text-amber" aria-label="Favourite" />}
          {friend.muted && <VolumeX size={11} className="shrink-0 text-mute" aria-label="Muted" />}
        </span>
        <span className={cn("block truncate text-xs", presence.tone === "hosting" ? "font-semibold text-ember-soft" : presence.tone === "playing" ? "font-semibold text-moss-soft" : "text-mute")}>{friend.note && !offline ? friend.note : presence.line}</span>
      </span>
    </RailRow>
      {server && (
        <button
          type="button"
          disabled={!onJoin}
          onClick={() => onJoin?.(server)}
          aria-label={`Join ${server.name}`}
          title={`Join ${server.name}`}
          className="absolute right-2 top-1/2 flex h-7 -translate-y-1/2 items-center gap-1 rounded-full bg-cream px-2.5 text-[11px] font-bold text-ink-900 transition-transform active:scale-95 disabled:opacity-40"
        >
          <LogIn size={12} aria-hidden="true" />
          Join
        </button>
      )}
    </div>
  );
}

function Pending({ social, now, onOpen }: { social: SocialView; now: number; onOpen: () => void }) {
  if (social.incoming.length + social.outgoing.length === 0) return <p className="px-3 py-6 text-center text-[13px] text-mute">No requests waiting.</p>;
  return (
    <ul className="flex flex-col gap-0.5 pt-1">
      {social.incoming.map((request) => (
        <li key={request.code}>
          <RailRow selected={false} onClick={onOpen}>
            <FriendAvatar face={request.profile.face} name={request.profile.name} />
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm font-bold">{request.profile.name}</span>
              <span className="block truncate text-xs font-semibold text-ember-soft">Wants to be friends · {timeAgo(request.at, now)}</span>
            </span>
          </RailRow>
        </li>
      ))}
      {social.outgoing.map((request) => (
        <li key={request.code}>
          <RailRow selected={false} onClick={onOpen}>
            <FriendAvatar face={request.profile.face} name={request.profile.name || "?"} className="opacity-60" />
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm font-bold text-cream-400">{request.profile.name || "Waiting for them"}</span>
              <span className="block truncate text-xs text-mute">You asked · {timeAgo(request.at, now)}</span>
            </span>
          </RailRow>
        </li>
      ))}
    </ul>
  );
}

function BlockedList({ social, act, busy, now }: { social: SocialView; act: Act; busy: string | null; now: number }) {
  if (social.blocked.length === 0) return <p className="px-3 py-6 text-center text-[13px] leading-relaxed text-mute">Nobody's blocked. Blocking someone stops their requests and messages.</p>;
  return (
    <ul className="flex flex-col gap-0.5 pt-1">
      {social.blocked.map((person) => (
        <li key={person.code} className="flex items-center gap-3 rounded-2xl px-2.5 py-2">
          <FriendAvatar face={null} name={person.name} className="opacity-50" />
          <span className="min-w-0 flex-1">
            <span className="block truncate text-sm font-bold text-cream-400">{person.name}</span>
            <span className="block truncate text-xs text-mute">Blocked {timeAgo(person.at, now)}</span>
          </span>
          <button
            type="button"
            disabled={busy === `unblock-${person.code}`}
            onClick={() => void act(`unblock-${person.code}`, () => unblockFriend(person.code), "Couldn't unblock them")}
            className="h-8 rounded-full border border-cream/15 px-3 text-xs font-bold text-cream-300 transition-colors hover:border-cream/35 hover:text-cream"
          >
            Unblock
          </button>
        </li>
      ))}
    </ul>
  );
}

/** You: your face, how you come across (a menu), your words, and your code to share. */
function You({ social, act, busy, onHome, homeSelected }: { social: SocialView; act: Act; busy: string | null; onHome: () => void; homeSelected: boolean }) {
  const anchor = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState<"code" | "link" | null>(null);
  const tone = TONE_OF[social.availability];
  const copy = async (what: "code" | "link") => {
    await navigator.clipboard?.writeText(what === "code" ? social.friendCode : inviteLink(social.friendCode));
    setCopied(what);
    window.setTimeout(() => setCopied(null), 1600);
  };
  return (
    <div className="p-4">
      <div className={cn("ui-card rounded-[20px] p-3 transition-colors", homeSelected ? "bg-cream/[0.07]" : "bg-ink-850")}>
        <div className="flex items-center gap-3">
          <button type="button" onClick={onHome} aria-label="Friends home" className="rounded-[14px] transition-transform active:scale-95">
            <FriendAvatar face={social.profile.face} name={social.profile.name} tone={tone} ring="border-ink-850" />
          </button>
          <div className="min-w-0 flex-1">
            <p className="truncate font-display text-[15px] font-bold">{social.profile.name || "You"}</p>
            <button ref={anchor} type="button" aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen((value) => !value)} className="flex max-w-full items-center gap-1.5 text-xs font-semibold text-mute hover:text-cream">
              <PresenceDot tone={tone} />
              <span className="truncate">{social.statusText ?? AVAILABILITY[social.availability].label}</span>
              <ChevronDown size={12} className="shrink-0" aria-hidden="true" />
            </button>
          </div>
        </div>
        <div className="ui-row mt-3 flex items-center gap-1.5 rounded-xl bg-ink-900/70 py-2 pl-3 pr-2">
          <button type="button" onClick={() => void copy("code")} title="Copy your friend code" className="group/code min-w-0 flex-1 text-left">
            <span className="block text-[10px] font-bold uppercase tracking-[0.14em] text-mute-2" aria-live="polite">
              {copied === "code" ? "Code copied" : copied === "link" ? "Link copied" : "Your friend code"}
            </span>
            <span className="block whitespace-nowrap font-mono text-[15px] font-bold tracking-[0.04em] text-cream transition-colors group-hover/code:text-cream-200">{social.friendCode}</span>
          </button>
          <button type="button" onClick={() => void copy("link")} aria-label="Copy your invite link" title="Copy your invite link: whoever opens it can add you" className="grid size-8 shrink-0 place-items-center rounded-lg bg-cream/8 text-cream-300 transition-colors hover:bg-cream hover:text-ink-900">
            {copied === "link" ? <Check size={14} aria-hidden="true" /> : <Link2 size={14} aria-hidden="true" />}
          </button>
        </div>
      </div>
      <Popover open={open} anchorRef={anchor} placement="bottom-start" onClose={() => setOpen(false)} label="Your status" className="w-[280px]">
        <PresencePicker social={social} act={act} busy={busy} onDone={() => setOpen(false)} />
      </Popover>
    </div>
  );
}

function PresencePicker({ social, act, busy, onDone }: { social: SocialView; act: Act; busy: string | null; onDone: () => void }) {
  const [text, setText] = useState(social.statusText ?? "");
  const saveText = () => {
    if (text.trim() === (social.statusText ?? "")) return;
    void act("status-text", () => setStatusText(text), "Couldn't change your status");
  };
  return (
    <div className="flex flex-col gap-1 p-2">
      <label className="mb-1 flex h-10 items-center gap-2 rounded-xl border border-cream/10 bg-ink-900/70 px-3 focus-within:border-cream/30">
        <span className="sr-only">What you're up to</span>
        <input
          value={text}
          maxLength={80}
          onChange={(event) => setText(event.target.value)}
          onBlur={saveText}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              saveText();
              onDone();
            }
          }}
          placeholder="What are you up to?"
          className="min-w-0 flex-1 bg-transparent text-[13px] text-cream outline-none placeholder:text-mute-2"
        />
        {text && (
          <button type="button" onClick={() => (setText(""), void act("status-text", () => setStatusText(""), "Couldn't clear your status"))} aria-label="Clear your status" className="text-mute hover:text-cream">
            <X size={13} aria-hidden="true" />
          </button>
        )}
      </label>
      {(Object.keys(AVAILABILITY) as Availability[]).map((option) => (
        <button
          key={option}
          type="button"
          role="menuitemradio"
          aria-checked={social.availability === option}
          disabled={busy === "availability"}
          onClick={() => {
            void act("availability", () => setAvailability(option), "Couldn't change that");
            onDone();
          }}
          className={cn("flex items-start gap-3 rounded-xl px-3 py-2 text-left transition-colors", social.availability === option ? "bg-cream/8" : "hover:bg-cream/[0.05]")}
        >
          <PresenceDot tone={TONE_OF[option]} className="mt-1" />
          <span className="min-w-0 flex-1">
            <span className="block text-[13px] font-bold">{AVAILABILITY[option].label}</span>
            <span className="block text-xs leading-snug text-mute">{AVAILABILITY[option].hint}</span>
          </span>
          {social.availability === option && <Check size={14} className="mt-0.5 text-cream" aria-hidden="true" />}
        </button>
      ))}
    </div>
  );
}

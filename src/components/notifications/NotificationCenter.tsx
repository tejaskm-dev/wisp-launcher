import { Bell, BellOff, CheckCheck, MessageCircle, PartyPopper, Server, Settings2, ShieldAlert, Trash2, UserPlus, Users, X, Zap, type LucideIcon } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useState } from "react";
import { acceptFriend, declineFriend, joinParty } from "../../data/api";
import type { NotificationAction, NotificationCategory, NotificationList, WispNotification } from "../../data/types";
import { cn } from "../../lib/cn";
import { useModern } from "../../lib/look";
import { CATEGORY_LABELS, notificationTitle, sectionNotifications } from "../../lib/friends";
import { timeAgo } from "../../lib/format";
import { Ghost } from "../brand/Ghost";
import { PixelIcon } from "../modern/PixelIcon";

const ICONS: Record<NotificationCategory, { icon: LucideIcon; tone: string }> = {
  "friend-requests": { icon: UserPlus, tone: "bg-cream/[0.06] text-ember-soft" },
  messages: { icon: MessageCircle, tone: "bg-cream/[0.06] text-sky" },
  invites: { icon: PartyPopper, tone: "bg-cream/[0.06] text-moss-soft" },
  "friend-activity": { icon: Users, tone: "bg-cream/[0.06] text-cream-300" },
  servers: { icon: Server, tone: "bg-cream/[0.06] text-amber-soft" },
  joining: { icon: Zap, tone: "bg-cream/[0.06] text-cream-300" },
  system: { icon: ShieldAlert, tone: "bg-cream/[0.06] text-cream-300" },
};

const ACTION_LABELS: Record<NotificationAction["kind"], string> = {
  "accept-friend": "Accept",
  "decline-friend": "Decline",
  "join-party": "Join group",
  "join-server": "Join",
  "open-chat": "Reply",
  "get-setup": "Get it",
};

interface NotificationCenterProps {
  list: NotificationList;
  now: number;
  onOpen: (item: WispNotification) => void;
  onRead: (id: string) => void;
  onReadAll: () => void;
  onDismiss: (id: string) => void;
  onClear: () => void;
  /** An action button: accept, join… Resolves when it's done (the item goes once it is). */
  onAction: (item: WispNotification, action: NotificationAction) => Promise<void>;
  onSettings: () => void;
}

/**
 * The bell's panel: what happened while you were elsewhere. Unread first under New, the rest under
 * Earlier; requests and invites answer from right here; a click goes to where it happened.
 */
export function NotificationCenter({ list, now, onOpen, onRead, onReadAll, onDismiss, onClear, onAction, onSettings }: NotificationCenterProps) {
  const [filter, setFilter] = useState<"all" | "unread">("all");
  const sections = sectionNotifications(list.items, filter === "unread");

  return (
    <div className="flex max-h-[min(620px,calc(100dvh-120px))] w-[380px] flex-col">
      <header className="flex items-center gap-2 border-b border-cream/7 px-4 pb-3 pt-4">
        <h2 className="font-display text-[17px] font-bold">Notifications</h2>
        {list.unread > 0 && <span className="ui-count rounded-full bg-ember px-2 py-0.5 text-[11px] font-bold text-ink-900">{list.unread} new</span>}
        <div className="ml-auto flex items-center gap-0.5">
          <HeaderButton label="Mark all as read" onClick={onReadAll} disabled={list.unread === 0}>
            <CheckCheck size={16} aria-hidden="true" />
          </HeaderButton>
          <HeaderButton label="Clear all" onClick={onClear} disabled={list.items.length === 0}>
            <Trash2 size={15} aria-hidden="true" />
          </HeaderButton>
          <HeaderButton label="Notification settings" onClick={onSettings}>
            <Settings2 size={16} aria-hidden="true" />
          </HeaderButton>
        </div>
      </header>
      <div role="tablist" aria-label="Show" className="flex gap-1 px-4 pt-3">
        {(["all", "unread"] as const).map((option) => (
          <button
            key={option}
            type="button"
            role="tab"
            aria-selected={filter === option}
            onClick={() => setFilter(option)}
            className={cn("h-7 rounded-full px-3 text-xs font-bold transition-colors", filter === option ? "bg-cream text-ink-900" : "text-mute hover:bg-cream/8 hover:text-cream")}
          >
            {option === "all" ? "All" : "Unread"}
          </button>
        ))}
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-2 pt-1">
        {sections.length === 0 ? (
          <div className="flex flex-col items-center gap-1.5 px-5 pb-8 pt-7 text-center">
            {filter === "unread" && list.items.length > 0 ? <BellOff size={30} className="mb-2 text-mute" aria-hidden="true" /> : <Ghost size={46} sleeping floating className="mb-2" />}
            <p className="font-display text-[17px] font-bold">{filter === "unread" && list.items.length > 0 ? "All caught up" : "All quiet"}</p>
            <p className="text-[13px] leading-relaxed text-mute">Friend requests, messages, invites and your servers' news show up here.</p>
          </div>
        ) : (
          sections.map((section) => (
            <section key={section.key} aria-label={section.title}>
              <h3 className="px-3 pb-1 pt-3 text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">{section.title}</h3>
              <ul>
                <AnimatePresence initial={false}>
                  {section.items.map((item) => (
                    <Item key={item.id} item={item} now={now} onOpen={onOpen} onRead={onRead} onDismiss={onDismiss} onAction={onAction} />
                  ))}
                </AnimatePresence>
              </ul>
            </section>
          ))
        )}
      </div>
    </div>
  );
}

function Item({ item, now, onOpen, onRead, onDismiss, onAction }: { item: WispNotification; now: number; onOpen: (item: WispNotification) => void; onRead: (id: string) => void; onDismiss: (id: string) => void; onAction: NotificationCenterProps["onAction"] }) {
  const [busy, setBusy] = useState<string | null>(null);
  const { icon: Icon, tone } = ICONS[item.category];
  const run = async (action: NotificationAction) => {
    setBusy(action.kind);
    try {
      await onAction(item, action);
    } finally {
      setBusy(null);
    }
  };
  return (
    <m.li layout initial={{ opacity: 0, y: -4 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, height: 0 }} className="group/item relative">
      <div
        role="button"
        tabIndex={0}
        onClick={() => onOpen(item)}
        onKeyDown={(event) => {
          if (event.key === "Enter" || event.key === " ") {
            event.preventDefault();
            onOpen(item);
          }
        }}
        className={cn("flex cursor-pointer gap-3 rounded-2xl px-3 py-2.5 text-left outline-none transition-colors hover:bg-cream/[0.05] focus-visible:bg-cream/[0.07]", !item.read && "bg-cream/[0.035]")}
      >
        <span className={cn("grid size-9 shrink-0 place-items-center rounded-xl", tone)}>
          <Icon size={16} aria-hidden="true" />
        </span>
        <span className="min-w-0 flex-1">
          <span className="flex items-baseline gap-2">
            <span className={cn("min-w-0 flex-1 truncate text-[13px]", item.read ? "font-semibold text-cream-300" : "font-bold text-cream")}>{notificationTitle(item)}</span>
            <span className="shrink-0 text-[11px] text-mute-2">{timeAgo(item.at, now)}</span>
          </span>
          {item.body && <span className="mt-0.5 line-clamp-2 block text-xs leading-snug text-mute">{item.body}</span>}
          <span className="sr-only">{CATEGORY_LABELS[item.category]}</span>
          {item.actions.length > 0 && (
            <span className="mt-2 flex gap-1.5">
              {item.actions.map((action, index) => (
                <button
                  key={action.kind}
                  type="button"
                  disabled={busy !== null}
                  onClick={(event) => {
                    event.stopPropagation();
                    void run(action);
                  }}
                  className={cn(
                    "h-7 rounded-full px-3 text-xs font-bold transition-colors disabled:opacity-50",
                    index === 0 && action.kind !== "decline-friend" ? "bg-cream text-ink-900" : "text-cream-300 ring-1 ring-cream/15 hover:bg-cream/8 hover:text-cream",
                  )}
                >
                  {busy === action.kind ? "…" : ACTION_LABELS[action.kind]}
                </button>
              ))}
            </span>
          )}
        </span>
        {!item.read && <span aria-label="Unread" className="mt-1.5 size-2 shrink-0 rounded-full bg-ember" />}
      </div>
      <span className="absolute right-2 top-2 hidden gap-0.5 rounded-lg bg-ink-750 p-0.5 group-focus-within/item:flex group-hover/item:flex">
        {!item.read && (
          <HeaderButton label="Mark as read" small onClick={() => onRead(item.id)}>
            <CheckCheck size={13} aria-hidden="true" />
          </HeaderButton>
        )}
        <HeaderButton label="Dismiss" small onClick={() => onDismiss(item.id)}>
          <X size={13} aria-hidden="true" />
        </HeaderButton>
      </span>
    </m.li>
  );
}

function HeaderButton({ label, onClick, disabled = false, small = false, children }: { label: string; onClick: () => void; disabled?: boolean; small?: boolean; children: React.ReactNode }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={(event) => {
        event.stopPropagation();
        onClick();
      }}
      className={cn("grid place-items-center rounded-lg text-mute transition-colors hover:bg-cream/8 hover:text-cream disabled:pointer-events-none disabled:opacity-35", small ? "size-6" : "size-8")}
    >
      {children}
    </button>
  );
}

/** The bell itself, with how many are new. */
export function BellIcon({ unread }: { unread: number }) {
  const modern = useModern();
  const ring = cn(unread > 0 && "origin-top animate-[bell-ring_0.9s_ease-in-out_1]");
  return (
    <span className="relative">
      {modern ? (
        // Wisp: a wind chime, rung the same way.
        <span key={unread} className={cn("block", ring)}>
          <PixelIcon name="chime" size={22} />
        </span>
      ) : (
        <Bell size={20} aria-hidden="true" className={ring} key={unread} />
      )}
      {unread > 0 && (
        <span aria-hidden="true" className="ui-count absolute -right-2 -top-1.5 grid h-[18px] min-w-[18px] place-items-center rounded-full border-2 border-ink-900 bg-ember px-1 text-[10px] font-bold leading-none text-ink-900">
          {unread > 9 ? "9+" : unread}
        </span>
      )}
    </span>
  );
}

/** The things an action button does that need no page: accept, decline, join a group. Joins and chats go through the Friends page. */
export async function runSocialAction(action: NotificationAction): Promise<"done" | "open-friends"> {
  switch (action.kind) {
    case "accept-friend":
      await acceptFriend(action.code);
      return "done";
    case "decline-friend":
      await declineFriend(action.code);
      return "done";
    case "join-party":
      await joinParty(action.partyId);
      return "open-friends";
    default:
      return "open-friends";
  }
}

import { AlertCircle, ArrowDown, Check, CheckCheck, Clock3, Copy, CornerUpLeft, Flag, LogIn, MessageCircleOff, PartyPopper, RotateCcw, SendHorizontal, Server, Trash2, X } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ChangeEvent, type KeyboardEvent, type ReactNode } from "react";
import { deleteChatMessage, getChat, onChat, onTyping, retryChat, sendChat, sendTyping, setOpenConversation } from "../../data/api";
import type { ChatMessage, Conversation, ServerCard } from "../../data/types";
import { cn } from "../../lib/cn";
import { CHAT_LIMIT, SERVER_CHAT_LIMIT, TICK_LABELS, cameBack, clockTime, firstUnreadOf, keepSame, layoutChat, quoteOf, serverLine, ticksOf, typingLine, type ChatRow, type Ticks } from "../../lib/friends";
import { useLatest } from "../../lib/hooks";
import { Ghost } from "../brand/Ghost";
import { coalesce } from "./coalesce";
import { ChatText } from "./ChatText";
import { FriendAvatar } from "./FriendAvatar";
import { failureText } from "./useSocial";

interface ChatViewProps {
  conversation: Conversation;
  /** Your own key. */
  me: string;
  nameOf: (code: string) => string;
  faceOf: (code: string) => string | null;
  /** A party: names over their messages, "Read by 2". */
  group?: boolean;
  /** A Minecraft server's chat: one line at a time, with no replies, typing or ticks (the game's has none). */
  server?: boolean;
  /** Why you can't write here, when you can't: a full sentence, shown where you'd write. */
  closed?: string | null;
  /** What to do about it, beside it. */
  closedAction?: ReactNode;
  /** Something worth knowing about what's shown, above it. */
  notice?: string | null;
  /** What it says before anyone has said anything. */
  emptyLine?: string;
  /** Your server: stops the player who wrote a message from writing from Wisp. */
  onSilence?: (from: string) => void;
  /** Tells Wisp's developers about a message somebody else wrote. */
  onReport: (message: ChatMessage) => void;
  /** What goes above the messages: who it's with, and the buttons. */
  header: ReactNode;
  /** Placeholder for the composer. */
  placeholder: string;
  now: number;
  onJoinServer: (code: string, server: ServerCard) => void;
  onJoinParty: (partyId: string) => void;
  onFailed: (title: string, message: string) => void;
  /** How many were unread as it opened: "New" goes above the first of them. */
  unreadAtOpen?: number;
}

/** How long a "typing" lasts without another. */
const TYPING_FOR_MS = 6000;
/** A busy server says several things a second: its lines are fetched at most this often. */
const LOAD_GAP_MS = 250;
/** How many messages are drawn as a chat opens. The ones before come in as you scroll up to them. */
const DRAWN_AT_FIRST = 100;
/** How many more pile up at the bottom before the oldest go again (each time costs a glide). */
const DRAWN_SPARE = 60;
/** Messages closer together than this jump into view: gliding to each would never catch up. */
const GLIDE_GAP_MS = 700;
const NO_MESSAGES: ChatMessage[] = [];

/**
 * One conversation, the way a chat app shows it: a line for each day, runs of messages grouped
 * under one face with the ghost's tail on the last, invites as cards, your messages' ticks
 * (sending, sent, delivered, read), and a way to send again what didn't go.
 */
export function ChatView({ conversation, me, nameOf, faceOf, group = false, server = false, closed = null, closedAction, notice = null, emptyLine = "Say hi. Messages are end-to-end encrypted and wait on the relays until they're online.", onSilence, onReport, header, placeholder, now, onJoinServer, onJoinParty, onFailed, unreadAtOpen = 0 }: ChatViewProps) {
  // Kept from the moment it opened: reading it zeroes the count, the line stays.
  const [unreadOnOpen] = useState(unreadAtOpen);
  const [messages, setMessages] = useState<ChatMessage[] | null>(null);
  const [replyTo, setReplyTo] = useState<ChatMessage | null>(null);
  const [typing, setTyping] = useState<Record<string, { name: string; until: number }>>({});
  const [atBottom, setAtBottom] = useState(true);
  const [unseen, setUnseen] = useState(0);
  const scroller = useRef<HTMLDivElement>(null);
  const composer = useRef<HTMLTextAreaElement>(null);
  /** The messages on screen, and every one that isn't news: there as it opened, or seen since. */
  const current = useRef<ChatMessage[] | null>(null);
  const known = useRef(new Set<string>());
  const lastIds = useRef(new Set<string>());
  /** Goes up with each change of ours: a list asked for before it is out of date. */
  const changes = useRef(0);

  const show = useCallback(
    (next: ChatMessage[]) => {
      const before = current.current;
      if (before) for (const id of cameBack(before, next, me)) known.current.add(id);
      else for (const message of next) known.current.add(message.id);
      current.current = before ? keepSame(before, next) : next;
      setMessages(current.current);
    },
    [me],
  );
  /** Shows what a change of ours answered with. */
  const showChanged = useCallback(
    (next: ChatMessage[]) => {
      changes.current += 1;
      show(next);
    },
    [show],
  );

  // On screen: its messages count as read as they come, and don't pop up.
  useEffect(() => {
    let active = true;
    current.current = null;
    known.current = new Set();
    lastIds.current = new Set();
    setMessages(null);
    setReplyTo(null);
    setTyping({});
    const loading = coalesce(async () => {
      const asked = changes.current;
      const found = await getChat(conversation).catch(() => null);
      if (!active) return;
      if (asked !== changes.current) loading.run();
      else if (found) show(found);
      else if (!current.current) show([]);
    }, LOAD_GAP_MS);
    loading.run();
    void setOpenConversation(conversation).catch(() => {});
    const stopChat = onChat((changed) => changed === conversation && loading.run());
    const stopTyping = onTyping((event) => {
      if (event.conversation !== conversation) return;
      setTyping((current) => ({ ...current, [event.from]: { name: event.name, until: Date.now() + TYPING_FOR_MS } }));
    });
    // Coming back to the window reads what arrived meanwhile.
    const onFocus = () => void setOpenConversation(conversation).catch(() => {});
    window.addEventListener("focus", onFocus);
    return () => {
      active = false;
      loading.stop();
      stopChat();
      stopTyping();
      window.removeEventListener("focus", onFocus);
      void setOpenConversation(null).catch(() => {});
    };
  }, [conversation, show]);

  // A message from someone ends their "typing"; old ones run out on their own.
  useEffect(() => {
    if (!messages) return;
    setTyping((current) => {
      const spoke = messages.slice(-5).filter((message) => message.from in current);
      if (spoke.length === 0) return current;
      const next = { ...current };
      for (const message of spoke) delete next[message.from];
      return next;
    });
  }, [messages]);
  useEffect(() => {
    const live = Object.values(typing);
    if (live.length === 0) return;
    const soonest = Math.min(...live.map((entry) => entry.until));
    const timer = window.setTimeout(() => setTyping((current) => Object.fromEntries(Object.entries(current).filter(([, entry]) => entry.until > Date.now()))), Math.max(200, soonest - Date.now()));
    return () => window.clearTimeout(timer);
  }, [typing]);

  // Only the latest are drawn, until you scroll up to the rest: a chat of hundreds opens as fast
  // as a short one, and new lines stay cheap. This is the first one drawn.
  const [from, setFrom] = useState<string | null>(null);
  const start = useMemo(() => (messages ? Math.max(0, from === null ? messages.length - DRAWN_AT_FIRST : messages.findIndex((message) => message.id === from)) : 0), [messages, from]);
  const lastTop = useRef(0);
  const lastArrival = useRef(0);
  /** A row on screen while you read further up, and where it is: it stays there whatever comes and goes above. */
  const reading = useRef<{ row: HTMLElement; top: number } | null>(null);
  const holdPlace = () => {
    const element = scroller.current;
    if (element && reading.current?.row.isConnected) element.scrollTop += reading.current.row.offsetTop - reading.current.top;
    markPlace();
  };
  const markPlace = () => {
    const element = scroller.current;
    const rows = element?.querySelector("ol")?.children;
    if (!element || !rows) return;
    lastTop.current = element.scrollTop;
    // The last row that starts on screen: the first ones can be laid out anew when older ones join them.
    const end = element.scrollTop + element.clientHeight - 24;
    let low = 0;
    let high = rows.length - 1;
    while (low < high) {
      const middle = (low + high + 1) >> 1;
      if ((rows[middle] as HTMLElement).offsetTop <= end) low = middle;
      else high = middle - 1;
    }
    const row = rows[low] as HTMLElement | undefined;
    reading.current = row ? { row, top: row.offsetTop } : null;
  };

  // New messages: follow them down if you were at the bottom; otherwise say how many are below.
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!messages || !element) return;
    const first = lastIds.current.size === 0;
    const added = messages.filter((message) => !lastIds.current.has(message.id) && !known.current.has(message.id));
    lastIds.current = new Set(messages.map((message) => message.id));
    const mineLast = added.length > 0 && added[added.length - 1].from === me;
    if (first || atBottom || mineLast) {
      // Jump on opening; after that, glide down to what arrived (unless it arrives in a stream).
      const stream = performance.now() - lastArrival.current < GLIDE_GAP_MS;
      if (first || stream) element.scrollTop = element.scrollHeight;
      else element.scrollTo({ top: element.scrollHeight, behavior: "smooth" });
      setAtBottom(true);
      setUnseen(0);
      // As it opens, everything unread and a little before it; then, down at the latest, the older ones go again.
      const drawn = first ? Math.max(DRAWN_AT_FIRST, unreadOnOpen + 20) : DRAWN_AT_FIRST;
      if (first || messages.length - start > drawn + DRAWN_SPARE) setFrom(messages[Math.max(0, messages.length - drawn)]?.id ?? null);
    } else {
      holdPlace();
      if (added.length > 0) setUnseen((count) => count + added.length);
    }
    if (added.length > 0) lastArrival.current = performance.now();
    // Only when the messages change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [messages]);

  // Older messages came in above, or went: what's on screen stays where it is.
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element || from === null) return;
    if (atBottom) element.scrollTop = element.scrollHeight;
    else holdPlace();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [from]);

  // The room for messages changing (a longer line being written, the details opening) keeps the latest in view.
  const following = useLatest(atBottom);
  useEffect(() => {
    const element = scroller.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => {
      if (following.current) element.scrollTop = element.scrollHeight;
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [following]);

  const onScroll = () => {
    const element = scroller.current;
    if (!element) return;
    const bottom = element.scrollHeight - element.scrollTop - element.clientHeight < 48;
    if (bottom) {
      setAtBottom(true);
      setUnseen(0);
    } else if (element.scrollTop < lastTop.current - 1) {
      // Only going up leaves the bottom: on the way down to a new message you're still following.
      setAtBottom(false);
    }
    markPlace();
    if (messages && start > 0 && !bottom && element.scrollTop < element.clientHeight) {
      // None of them is news by now.
      for (const message of messages) known.current.add(message.id);
      setAtBottom(false);
      setFrom(messages[0].id);
    }
  };
  const toBottom = () => scroller.current?.scrollTo({ top: scroller.current.scrollHeight, behavior: "smooth" });

  // What wasn't there as it opened rises in.
  const fresh = useCallback((id: string) => !known.current.has(id), []);
  const [firstUnread, setFirstUnread] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    if (messages && firstUnread === undefined) setFirstUnread(firstUnreadOf(messages, me, unreadOnOpen));
  }, [messages, me, unreadOnOpen, firstUnread]);
  const rows = useMemo(() => (messages ? layoutChat(start > 0 ? messages.slice(start) : messages, me, now, firstUnread ?? null) : []), [messages, start, me, now, firstUnread]);
  const typingNames = Object.values(typing).map((entry) => entry.name);

  const send = async (text: string) => {
    const reply = replyTo?.id ?? null;
    setReplyTo(null);
    try {
      showChanged(await sendChat(conversation, text, reply));
      return true;
    } catch (failure: unknown) {
      onFailed("Couldn't send it", failureText(failure));
      return false;
    }
  };
  const retry = async (message: ChatMessage) => {
    try {
      showChanged(await retryChat(conversation, message.id));
    } catch (failure: unknown) {
      onFailed("Couldn't send it again", failureText(failure));
    }
  };
  const remove = async (message: ChatMessage) => {
    try {
      showChanged(await deleteChatMessage(conversation, message.id));
    } catch (failure: unknown) {
      onFailed("Couldn't delete it", failureText(failure));
    }
  };
  const reply = (message: ChatMessage) => {
    setReplyTo(message);
    composer.current?.focus();
  };

  // The same functions throughout, so a row is drawn again only when it changed.
  const latest = useLatest({ reply, retry, remove, onJoinServer, onJoinParty, onSilence, onReport });
  const [does] = useState<RowActions>(() => ({
    onReply: (message) => latest.current.reply(message),
    onRetry: (message) => void latest.current.retry(message),
    onDelete: (message) => void latest.current.remove(message),
    onJoinServer: (code, card) => latest.current.onJoinServer(code, card),
    onJoinParty: (partyId) => latest.current.onJoinParty(partyId),
    onSilence: (from) => latest.current.onSilence?.(from),
    onReport: (message) => latest.current.onReport(message),
  }));

  return (
    <section aria-label="Conversation" className="flex h-full min-h-0 flex-col">
      {header}
      {notice && (
        <p role="status" className="shrink-0 border-b border-amber/20 bg-amber/10 px-6 py-2 text-xs font-semibold leading-relaxed text-amber-soft">
          {notice}
        </p>
      )}
      <div className="relative min-h-0 flex-1">
        <div ref={scroller} onScroll={onScroll} className="absolute inset-0 overflow-y-auto px-6 pb-4 pt-2 [overflow-anchor:none]" role="log" aria-live={atBottom ? "polite" : "off"} aria-relevant="additions">
          {messages === null ? (
            <ChatSkeleton />
          ) : messages.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
              <Ghost size={48} floating />
              <p className="font-display text-lg font-bold">No messages yet</p>
              <p className="max-w-[280px] text-sm text-mute">{emptyLine}</p>
            </div>
          ) : (
            <ol className="flex flex-col gap-1">
              {rows.map((row) => (
                <Row
                  key={row.key}
                  row={row}
                  me={me}
                  group={group}
                  server={server}
                  canSend={closed === null}
                  canSilence={onSilence !== undefined}
                  messages={row.kind === "group" && row.messages.some((message) => message.replyTo) ? messages : NO_MESSAGES}
                  fresh={fresh}
                  nameOf={nameOf}
                  faceOf={faceOf}
                  does={does}
                />
              ))}
            </ol>
          )}
        </div>
        <AnimatePresence>
          {unseen > 0 && (
            <m.button
              type="button"
              onClick={toBottom}
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: 8 }}
              className="absolute bottom-3 left-1/2 flex h-8 -translate-x-1/2 items-center gap-1.5 rounded-full bg-cream px-3.5 text-xs font-bold text-ink-900 shadow-lg"
            >
              <ArrowDown size={13} aria-hidden="true" />
              {unseen === 1 ? "1 new message" : `${unseen} new messages`}
            </m.button>
          )}
        </AnimatePresence>
      </div>
      {server ? (
        <div className="h-2 shrink-0" />
      ) : (
        <div className="h-6 px-7 text-xs font-semibold text-mute" aria-live="polite">
          {typingLine(typingNames) && (
            <span className="flex items-center gap-2">
              <span className="typing-dots flex gap-0.5" aria-hidden="true">
                <span className="size-1.5 rounded-full bg-cream-300" />
                <span className="size-1.5 rounded-full bg-cream-300" />
                <span className="size-1.5 rounded-full bg-cream-300" />
              </span>
              {typingLine(typingNames)}
            </span>
          )}
        </div>
      )}
      <Composer ref={composer} conversation={conversation} placeholder={placeholder} server={server} closed={closed} closedAction={closedAction} replyTo={replyTo} replyName={replyTo ? (replyTo.from === me ? "yourself" : nameOf(replyTo.from)) : ""} onCancelReply={() => setReplyTo(null)} onSend={send} />
    </section>
  );
}

function ChatSkeleton() {
  return (
    <div className="flex flex-col gap-3 pt-4" aria-label="Loading messages">
      {[48, 64, 36, 56].map((width, index) => (
        <div key={index} className={cn("skeleton h-9 rounded-2xl", index % 2 ? "self-end" : "self-start")} style={{ width: `${width}%` }} />
      ))}
    </div>
  );
}

interface RowActions {
  onReply: (message: ChatMessage) => void;
  onRetry: (message: ChatMessage) => void;
  onDelete: (message: ChatMessage) => void;
  onJoinServer: (code: string, server: ServerCard) => void;
  onJoinParty: (partyId: string) => void;
  onSilence: (from: string) => void;
  onReport: (message: ChatMessage) => void;
}

interface RowProps {
  row: ChatRow;
  me: string;
  group: boolean;
  server: boolean;
  /** Something can be sent here right now (so what didn't go can go again). */
  canSend: boolean;
  canSilence: boolean;
  /** Where a reply's quote is looked up (none for a row without replies). */
  messages: ChatMessage[];
  /** Arrived (or was sent) after the chat opened: it rises in. */
  fresh: (id: string) => boolean;
  nameOf: (code: string) => string;
  faceOf: (code: string) => string | null;
  does: RowActions;
}

/** Whether two rows show the same: the messages in them are kept as the same objects while they don't change. */
function sameRow(a: ChatRow, b: ChatRow): boolean {
  if (a.kind !== b.kind || a.key !== b.key) return false;
  if (a.kind === "group" && b.kind === "group") return a.messages.length === b.messages.length && a.messages.every((message, index) => message === b.messages[index]);
  if (a.kind === "day" && b.kind === "day") return a.label === b.label;
  return a.kind === "unread" || ("message" in a && "message" in b && a.message === b.message);
}

const Row = memo(DrawnRow, (before, after) => {
  const { row: rowBefore, ...restBefore } = before;
  const { row: rowAfter, ...restAfter } = after;
  return sameRow(rowBefore, rowAfter) && (Object.keys(restAfter) as (keyof typeof restAfter)[]).every((prop) => restBefore[prop] === restAfter[prop]);
});

function DrawnRow({ row, me, group, server, canSend, canSilence, messages, fresh, nameOf, faceOf, does }: RowProps) {
  if (row.kind === "unread") {
    return (
      <li className="my-2 flex items-center gap-3 text-[11px] font-bold uppercase tracking-[0.13em] text-ember-soft" aria-label="New messages">
        <span className="h-px flex-1 bg-ember/40" />
        New
      </li>
    );
  }
  if (row.kind === "day") {
    return (
      <li className="my-3 flex items-center gap-3 text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">
        <span className="h-px flex-1 bg-cream/7" />
        {row.label}
        <span className="h-px flex-1 bg-cream/7" />
      </li>
    );
  }
  if (row.kind === "notice") {
    return (
      <li className="my-2 flex items-center justify-center gap-2 text-center text-xs font-semibold text-mute">
        <Ghost size={16} />
        {row.message.text}
        <span className="text-mute-2">· {clockTime(row.message.at)}</span>
      </li>
    );
  }
  if (row.kind === "card") return <InviteCard fresh={fresh(row.message.id)} message={row.message} mine={row.mine} from={nameOf(row.message.from)} onJoinServer={does.onJoinServer} onJoinParty={does.onJoinParty} />;
  if (row.kind === "action") {
    const { message, mine } = row;
    return (
      <li className={cn("my-1.5 flex flex-col gap-1", mine ? "items-end" : "items-start", fresh(message.id) && "bubble-in")}>
        <span className={cn("flex max-w-full items-center gap-2.5 text-[14px] leading-snug text-cream-300", message.delivery === "sending" && "opacity-70")}>
          {!mine && <FriendAvatar face={faceOf(message.from)} name={nameOf(message.from)} size="sm" />}
          <span className="min-w-0 break-words italic">
            <span className="font-bold not-italic text-cream">{nameOf(message.from)}</span> <bdi>{message.text}</bdi>
          </span>
          <Stamp message={message} />
        </span>
        {message.delivery === "failed" && <NotSent message={message} canSend={canSend} does={does} />}
      </li>
    );
  }

  const last = row.messages[row.messages.length - 1];
  return (
    <li className={cn("my-1.5 flex items-end gap-2.5", row.mine && "flex-row-reverse")}>
      {!row.mine && <FriendAvatar face={faceOf(row.from)} name={nameOf(row.from)} size="sm" className="mb-1" />}
      <div className={cn("flex min-w-0 max-w-[min(560px,78%)] flex-col gap-1", row.mine ? "items-end" : "items-start")}>
        {group && !row.mine && (
          <span className="flex max-w-full items-baseline gap-2 px-1 text-xs font-bold text-cream-300">
            <span className="truncate">{nameOf(row.from)}</span>
            {/* A server's chat can be quick: the time beside the name saves a line on every message. */}
            {server && <Stamp message={row.messages[0]} />}
          </span>
        )}
        {row.messages.map((message, index) => (
          <Bubble
            key={message.id}
            fresh={fresh(message.id)}
            message={message}
            mine={row.mine}
            tailed={index === row.messages.length - 1}
            quote={quoteOf(messages, message.replyTo)}
            quoteName={(code) => (code === me ? "You" : nameOf(code))}
            server={server}
            canSend={canSend}
            silences={canSilence && message.viaWisp === true && !row.mine ? nameOf(row.from) : null}
            does={does}
          />
        ))}
        {server ? (
          row.mine && last.delivery !== "failed" && <Stamp message={last} />
        ) : (
          <span className="flex items-center gap-1.5 px-1 text-[11px] text-mute-2">
            {clockTime(last.at)}
            {row.mine && last.delivery !== "failed" && <TicksIcon ticks={ticksOf(last)} group={group} readers={last.readBy?.length ?? 0} />}
          </span>
        )}
      </div>
    </li>
  );
}

/** When something was said on a server, and whether it came from Wisp. Once it's in there's nothing more to say about it. */
function Stamp({ message }: { message: ChatMessage }) {
  return (
    <span className="flex shrink-0 items-center gap-1.5 px-1 text-[11px] font-normal not-italic text-mute-2">
      {message.delivery === "sending" ? (
        <TicksIcon ticks="sending" group={false} readers={0} />
      ) : (
        <>
          {clockTime(message.at)}
          {message.viaWisp && <span>from Wisp</span>}
        </>
      )}
    </span>
  );
}

/** A server's message that didn't go: why, and what to do about it. */
function NotSent({ message, canSend, does }: { message: ChatMessage; canSend: boolean; does: RowActions }) {
  return (
    <span className="flex max-w-[min(100%,460px)] flex-wrap items-center justify-end gap-x-1.5 gap-y-0.5 text-xs text-coral">
      <span className="min-w-0 text-balance break-words text-right">
        <AlertCircle size={13} className="mr-1.5 inline align-[-2px]" aria-hidden="true" />
        <span className="font-bold">Not sent.</span> {message.problem}
      </span>
      <span className="flex shrink-0 items-center font-bold">
        {canSend && (
          <button type="button" onClick={() => does.onRetry(message)} className="flex items-center gap-1 rounded-full px-1.5 py-0.5 text-cream-300 hover:bg-cream/8 hover:text-cream">
            <RotateCcw size={11} aria-hidden="true" />
            Send again
          </button>
        )}
        <button type="button" onClick={() => does.onDelete(message)} aria-label="Delete it" title="Delete it" className="rounded-full p-1 text-mute hover:bg-cream/8 hover:text-cream">
          <Trash2 size={11} aria-hidden="true" />
        </button>
      </span>
    </span>
  );
}

function Bubble({
  fresh,
  message,
  mine,
  tailed,
  quote,
  quoteName,
  server,
  canSend,
  silences,
  does,
}: {
  fresh: boolean;
  message: ChatMessage;
  mine: boolean;
  tailed: boolean;
  quote: ChatMessage | null;
  quoteName: (code: string) => string;
  server: boolean;
  canSend: boolean;
  /** Your server: the player you can stop from writing from Wisp here. */
  silences: string | null;
  does: RowActions;
}) {
  const failed = message.delivery === "failed";
  const sending = message.delivery === "sending";
  const bubble = (
    <div className={cn("group/bubble relative flex items-center gap-1.5", mine && "flex-row-reverse", fresh && "bubble-in", fresh && (mine ? "origin-bottom-right" : "origin-bottom-left"))}>
      <div
        className={cn(
          "relative min-w-0 whitespace-pre-wrap break-words rounded-[18px] px-3.5 py-2 text-[14px] leading-snug [--tail:18px]",
          failed ? "bg-coral/15 text-cream ring-1 ring-coral/50" : mine ? "bg-cream text-ink-900" : "bg-ink-700 text-cream",
          tailed && (mine ? "tail" : "tail-left"),
          sending && "opacity-70",
        )}
      >
        {quote && (
          <span className={cn("mb-1.5 block border-l-2 pl-2 text-xs", mine && !failed ? "border-ink-900/30 text-ink-900/70" : "border-cream/25 text-mute")}>
            <span className="font-bold">{quoteName(quote.from)}</span> <span className="line-clamp-1">{quote.text}</span>
          </span>
        )}
        {/* On a server it's strangers' text: its direction stays its own. */}
        {server ? (
          <bdi>
            <ChatText text={message.text} stranger={!mine} />
          </bdi>
        ) : (
          <ChatText text={message.text} />
        )}
      </div>
      {failed && server ? null : failed ? (
        <span className="flex shrink-0 items-center gap-1 text-[11px] font-bold text-coral">
          <AlertCircle size={13} aria-hidden="true" />
          Not sent
          <button type="button" onClick={() => does.onRetry(message)} className="flex items-center gap-1 rounded-full px-1.5 py-0.5 text-cream-300 hover:bg-cream/8 hover:text-cream">
            <RotateCcw size={11} aria-hidden="true" />
            Retry
          </button>
          <button type="button" onClick={() => does.onDelete(message)} aria-label="Delete it" className="rounded-full p-1 text-mute hover:bg-cream/8 hover:text-cream">
            <Trash2 size={11} aria-hidden="true" />
          </button>
        </span>
      ) : (
        <span className="flex shrink-0 items-center opacity-0 transition-opacity group-hover/bubble:opacity-100 focus-within:opacity-100">
          {!server && <BubbleButton label="Reply" onClick={() => does.onReply(message)} icon={<CornerUpLeft size={13} aria-hidden="true" />} />}
          <BubbleButton label="Copy" onClick={() => void navigator.clipboard?.writeText(message.text)} icon={<Copy size={13} aria-hidden="true" />} />
          {mine && !(server && sending) && <BubbleButton label="Delete here" onClick={() => does.onDelete(message)} icon={<Trash2 size={13} aria-hidden="true" />} />}
          {silences && <BubbleButton label={`Stop ${silences} writing from Wisp`} onClick={() => does.onSilence(message.from)} icon={<MessageCircleOff size={13} aria-hidden="true" />} />}
          {!mine && <BubbleButton label="Report" onClick={() => does.onReport(message)} icon={<Flag size={13} aria-hidden="true" />} />}
        </span>
      )}
    </div>
  );
  if (!failed || !server) return bubble;
  return (
    <>
      {bubble}
      <NotSent message={message} canSend={canSend} does={does} />
    </>
  );
}

function BubbleButton({ label, onClick, icon }: { label: string; onClick: () => void; icon: ReactNode }) {
  return (
    <button type="button" onClick={onClick} aria-label={label} title={label} className="grid size-7 place-items-center rounded-full text-mute transition-colors hover:bg-cream/8 hover:text-cream">
      {icon}
    </button>
  );
}

function TicksIcon({ ticks, group, readers }: { ticks: Ticks; group: boolean; readers: number }) {
  const label = ticks === "read" && group && readers > 0 ? `Read by ${readers}` : TICK_LABELS[ticks];
  const icon =
    ticks === "sending" ? <Clock3 size={12} aria-hidden="true" /> : ticks === "sent" ? <Check size={13} aria-hidden="true" /> : <CheckCheck size={13} className={ticks === "read" ? "text-moss" : undefined} aria-hidden="true" />;
  return (
    <span className="flex items-center gap-1" title={label}>
      {icon}
      <span className={cn(ticks === "read" && "text-moss-soft")}>{label}</span>
    </span>
  );
}

function InviteCard({ fresh, message, mine, from, onJoinServer, onJoinParty }: { fresh: boolean; message: ChatMessage; mine: boolean; from: string; onJoinServer: (code: string, server: ServerCard) => void; onJoinParty: (partyId: string) => void }) {
  const kind = message.kind;
  if (!kind || kind.type === "notice") return null;
  const server = kind.type === "server-invite" ? kind.server : null;
  return (
    <li className={cn("my-2 flex", mine ? "justify-end" : "justify-start pl-10", fresh && "bubble-in")}>
      <div className="wisp-card flex w-[min(300px,100%)] flex-col gap-3 p-4 [--tail:26px]">
        <div className="flex items-center gap-3">
          <span className="grid size-11 shrink-0 place-items-center rounded-2xl bg-ember/15 text-ember-soft">{server ? <Server size={20} aria-hidden="true" /> : <PartyPopper size={20} aria-hidden="true" />}</span>
          <div className="min-w-0 flex-1">
            <p className="text-[11px] font-bold uppercase tracking-[0.12em] text-mute-2">{mine ? "You invited them" : `${from} invited you`}</p>
            <p className="truncate font-display text-base font-bold">{server ? server.name : kind.type === "party-invite" ? kind.partyName : ""}</p>
            {server && <p className="truncate text-xs text-mute">{serverLine(server)}</p>}
          </div>
        </div>
        {!mine && (
          <button
            type="button"
            onClick={() => (server ? onJoinServer(message.from, server) : kind.type === "party-invite" && onJoinParty(kind.partyId))}
            className="flex h-9 items-center justify-center gap-1.5 rounded-full bg-cream text-[13px] font-bold text-ink-900 transition-transform active:scale-[0.98]"
          >
            <LogIn size={14} aria-hidden="true" />
            {server ? "Join server" : "Join party"}
          </button>
        )}
        <span className="text-[11px] text-mute-2">{clockTime(message.at)}</span>
      </div>
    </li>
  );
}

interface ComposerProps {
  conversation: Conversation;
  placeholder: string;
  server: boolean;
  closed: string | null;
  closedAction: ReactNode;
  replyTo: ChatMessage | null;
  replyName: string;
  onCancelReply: () => void;
  onSend: (text: string) => Promise<boolean>;
  ref: React.Ref<HTMLTextAreaElement>;
}

/**
 * Where you write: Enter sends, Shift+Enter starts a new line, Esc drops the reply. On a server
 * everything stays on one line, as in the game. When you can't write, it says why instead (and
 * keeps what you had started).
 */
function Composer({ conversation, placeholder, server, closed, closedAction, replyTo, replyName, onCancelReply, onSend, ref }: ComposerProps) {
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const area = useRef<HTMLTextAreaElement | null>(null);
  const setRefs = (element: HTMLTextAreaElement | null) => {
    area.current = element;
    if (typeof ref === "function") ref(element);
    else if (ref) (ref as React.RefObject<HTMLTextAreaElement | null>).current = element;
  };
  // Each conversation keeps its own draft while the page is open.
  const drafts = useRef(new Map<string, string>());
  useEffect(() => {
    setText(drafts.current.get(conversation) ?? "");
  }, [conversation]);
  useEffect(() => {
    drafts.current.set(conversation, text);
    const element = area.current;
    if (element) {
      element.style.height = "0px";
      element.style.height = `${Math.min(160, element.scrollHeight)}px`;
    }
  }, [text, conversation, closed]);

  const limit = server ? SERVER_CHAT_LIMIT : CHAT_LIMIT;
  const trimmed = text.trim();
  const over = text.length > limit;
  const submit = async () => {
    if (!trimmed || over || sending || closed) return;
    setSending(true);
    const sent = await onSend(trimmed);
    setSending(false);
    if (sent) setText("");
    area.current?.focus();
  };
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      void submit();
    } else if (event.key === "Escape" && replyTo) {
      event.preventDefault();
      onCancelReply();
    }
  };

  const onChange = (event: ChangeEvent<HTMLTextAreaElement>) => {
    const element = event.target;
    if (server && element.value.includes("\n")) {
      // Line breaks (pasted ones) become spaces, with the caret left where it was.
      const caret = element.selectionStart;
      element.value = element.value.replace(/\n/g, " ");
      element.setSelectionRange(caret, caret);
    }
    setText(element.value);
    if (!server && element.value.trim()) void sendTyping(conversation).catch(() => {});
  };

  if (closed !== null) {
    return (
      <div className="px-5 pb-5">
        <div role="status" className="ui-well flex min-h-[52px] items-center gap-3.5 rounded-[22px] bg-ink-900/70 px-4 py-2.5">
          <Ghost size={26} sleeping />
          <p className="min-w-0 flex-1 text-[13px] leading-snug text-cream-300">{closed}</p>
          {closedAction}
        </div>
      </div>
    );
  }

  return (
    <div className="px-5 pb-5">
      {replyTo && (
        <div className="mb-2 flex items-center gap-2 rounded-xl bg-cream/[0.05] px-3 py-2 text-xs">
          <CornerUpLeft size={13} className="shrink-0 text-mute" aria-hidden="true" />
          <span className="min-w-0 flex-1 truncate text-mute">
            Replying to <span className="font-bold text-cream-300">{replyName}</span>: {replyTo.text}
          </span>
          <button type="button" onClick={onCancelReply} aria-label="Don't reply" className="rounded-full p-1 text-mute hover:bg-cream/8 hover:text-cream">
            <X size={13} aria-hidden="true" />
          </button>
        </div>
      )}
      <div className={cn("flex items-end gap-2 rounded-[22px] border bg-ink-900/70 p-1.5 pl-4 transition-colors focus-within:border-cream/30", over ? "border-coral/60" : "border-cream/10")}>
        <label className="sr-only" htmlFor={`composer-${conversation}`}>
          Message
        </label>
        <textarea
          id={`composer-${conversation}`}
          ref={setRefs}
          rows={1}
          value={text}
          placeholder={placeholder}
          onChange={onChange}
          onKeyDown={onKeyDown}
          className="max-h-40 min-h-[38px] flex-1 resize-none bg-transparent py-2 text-[14px] leading-snug text-cream outline-none placeholder:text-mute-2"
        />
        {text.length > limit - 120 && <span className={cn("mb-2.5 text-[11px] font-bold tabular-nums", over ? "text-coral" : "text-mute")}>{limit - text.length}</span>}
        <button
          type="button"
          onClick={() => void submit()}
          disabled={!trimmed || over || sending}
          aria-label="Send"
          className="tail grid size-[38px] shrink-0 place-items-center rounded-full bg-cream text-ink-900 transition-[transform,opacity] [--tail:16px] active:scale-95 disabled:opacity-35"
        >
          <SendHorizontal size={16} aria-hidden="true" />
        </button>
      </div>
    </div>
  );
}

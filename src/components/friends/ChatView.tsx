import { AlertCircle, ArrowDown, Check, CheckCheck, Clock3, Copy, CornerUpLeft, LogIn, PartyPopper, RotateCcw, SendHorizontal, Server, Trash2, X } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { Fragment, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { deleteChatMessage, getChat, onChat, onTyping, retryChat, sendChat, sendTyping, setOpenConversation } from "../../data/api";
import type { ChatMessage, Conversation, ServerCard } from "../../data/types";
import { cn } from "../../lib/cn";
import { CHAT_LIMIT, TICK_LABELS, clockTime, firstUnreadOf, layoutChat, quoteOf, serverLine, ticksOf, typingLine, type ChatRow, type Ticks } from "../../lib/friends";
import { Ghost } from "../brand/Ghost";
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
  /** Why you can't write here, when you can't (Friends turned off). */
  closed?: string | null;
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

/**
 * One conversation, the way a chat app shows it: a line for each day, runs of messages grouped
 * under one face with the ghost's tail on the last, invites as cards, your messages' ticks
 * (sending, sent, delivered, read), and a way to send again what didn't go.
 */
export function ChatView({ conversation, me, nameOf, faceOf, group = false, closed = null, header, placeholder, now, onJoinServer, onJoinParty, onFailed, unreadAtOpen = 0 }: ChatViewProps) {
  // Kept from the moment it opened: reading it zeroes the count, the line stays.
  const [unreadOnOpen] = useState(unreadAtOpen);
  const [messages, setMessages] = useState<ChatMessage[] | null>(null);
  const [replyTo, setReplyTo] = useState<ChatMessage | null>(null);
  const [typing, setTyping] = useState<Record<string, { name: string; until: number }>>({});
  const [atBottom, setAtBottom] = useState(true);
  const [unseen, setUnseen] = useState(0);
  const scroller = useRef<HTMLDivElement>(null);
  const composer = useRef<HTMLTextAreaElement>(null);
  const lastCount = useRef(0);

  const load = useCallback(() => {
    getChat(conversation).then(setMessages, () => setMessages((current) => current ?? []));
  }, [conversation]);

  // On screen: its messages count as read as they come, and don't pop up.
  useEffect(() => {
    setMessages(null);
    setReplyTo(null);
    setTyping({});
    lastCount.current = 0;
    load();
    void setOpenConversation(conversation).catch(() => {});
    const stopChat = onChat((changed) => changed === conversation && load());
    const stopTyping = onTyping((event) => {
      if (event.conversation !== conversation) return;
      setTyping((current) => ({ ...current, [event.from]: { name: event.name, until: Date.now() + TYPING_FOR_MS } }));
    });
    // Coming back to the window reads what arrived meanwhile.
    const onFocus = () => void setOpenConversation(conversation).catch(() => {});
    window.addEventListener("focus", onFocus);
    return () => {
      stopChat();
      stopTyping();
      window.removeEventListener("focus", onFocus);
      void setOpenConversation(null).catch(() => {});
    };
  }, [conversation, load]);

  // A message from someone ends their "typing"; old ones run out on their own.
  useEffect(() => {
    if (!messages) return;
    setTyping((current) => {
      const next = { ...current };
      for (const message of messages.slice(-5)) delete next[message.from];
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

  // New messages: follow them down if you were at the bottom; otherwise say how many are below.
  useLayoutEffect(() => {
    if (!messages || !scroller.current) return;
    const added = messages.length - lastCount.current;
    const first = lastCount.current === 0;
    lastCount.current = messages.length;
    const mineLast = messages[messages.length - 1]?.from === me;
    if (first || atBottom || mineLast) {
      // Jump on opening; after that, glide down to what arrived.
      if (first) scroller.current.scrollTop = scroller.current.scrollHeight;
      else scroller.current.scrollTo({ top: scroller.current.scrollHeight, behavior: "smooth" });
      setUnseen(0);
    } else if (added > 0) {
      setUnseen((count) => count + added);
    }
    // Only when the messages change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [messages]);

  const onScroll = () => {
    const element = scroller.current;
    if (!element) return;
    const bottom = element.scrollHeight - element.scrollTop - element.clientHeight < 48;
    setAtBottom(bottom);
    if (bottom) setUnseen(0);
  };
  const toBottom = () => scroller.current?.scrollTo({ top: scroller.current.scrollHeight, behavior: "smooth" });

  // What was there as it opened: anything after it rises in.
  const openedWith = useRef<Set<string> | null>(null);
  if (messages && openedWith.current === null) openedWith.current = new Set(messages.map((message) => message.id));
  const [firstUnread, setFirstUnread] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    if (messages && firstUnread === undefined) setFirstUnread(firstUnreadOf(messages, me, unreadOnOpen));
  }, [messages, me, unreadOnOpen, firstUnread]);
  const rows = useMemo(() => (messages ? layoutChat(messages, me, now, firstUnread ?? null) : []), [messages, me, now, firstUnread]);
  const typingNames = Object.values(typing).map((entry) => entry.name);

  const send = async (text: string) => {
    const reply = replyTo?.id ?? null;
    setReplyTo(null);
    try {
      setMessages(await sendChat(conversation, text, reply));
      return true;
    } catch (failure: unknown) {
      onFailed("Couldn't send it", failureText(failure));
      return false;
    }
  };
  const retry = async (message: ChatMessage) => {
    try {
      setMessages(await retryChat(conversation, message.id));
    } catch (failure: unknown) {
      onFailed("Couldn't send it again", failureText(failure));
    }
  };
  const remove = async (message: ChatMessage) => {
    try {
      setMessages(await deleteChatMessage(conversation, message.id));
    } catch (failure: unknown) {
      onFailed("Couldn't delete it", failureText(failure));
    }
  };
  const reply = (message: ChatMessage) => {
    setReplyTo(message);
    composer.current?.focus();
  };

  return (
    <section aria-label="Conversation" className="flex h-full min-h-0 flex-col">
      {header}
      <div className="relative min-h-0 flex-1">
        <div ref={scroller} onScroll={onScroll} className="absolute inset-0 overflow-y-auto px-6 pb-4 pt-2" role="log" aria-live="polite" aria-relevant="additions">
          {messages === null ? (
            <ChatSkeleton />
          ) : messages.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
              <Ghost size={48} floating />
              <p className="font-display text-lg font-bold">No messages yet</p>
              <p className="max-w-[260px] text-sm text-mute">Say hi. Messages are end-to-end encrypted and wait on the relays until they're online.</p>
            </div>
          ) : (
            <ol className="flex flex-col gap-1">
              {rows.map((row) => (
                <Fragment key={row.key}>
                  <Row row={row} me={me} group={group} messages={messages} fresh={(id) => openedWith.current !== null && !openedWith.current.has(id)} nameOf={nameOf} faceOf={faceOf} onReply={reply} onRetry={retry} onDelete={remove} onJoinServer={onJoinServer} onJoinParty={onJoinParty} />
                </Fragment>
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
      <Composer ref={composer} conversation={conversation} placeholder={placeholder} closed={closed} replyTo={replyTo} replyName={replyTo ? (replyTo.from === me ? "yourself" : nameOf(replyTo.from)) : ""} onCancelReply={() => setReplyTo(null)} onSend={send} />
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

interface RowProps {
  row: ChatRow;
  me: string;
  group: boolean;
  messages: ChatMessage[];
  /** Arrived (or was sent) after the chat opened: it rises in. */
  fresh: (id: string) => boolean;
  nameOf: (code: string) => string;
  faceOf: (code: string) => string | null;
  onReply: (message: ChatMessage) => void;
  onRetry: (message: ChatMessage) => void;
  onDelete: (message: ChatMessage) => void;
  onJoinServer: (code: string, server: ServerCard) => void;
  onJoinParty: (partyId: string) => void;
}

function Row({ row, me, group, messages, fresh, nameOf, faceOf, onReply, onRetry, onDelete, onJoinServer, onJoinParty }: RowProps) {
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
  if (row.kind === "card") return <InviteCard fresh={fresh(row.message.id)} message={row.message} mine={row.mine} from={nameOf(row.message.from)} onJoinServer={onJoinServer} onJoinParty={onJoinParty} />;

  const last = row.messages[row.messages.length - 1];
  return (
    <li className={cn("my-1.5 flex items-end gap-2.5", row.mine && "flex-row-reverse")}>
      {!row.mine && <FriendAvatar face={faceOf(row.from)} name={nameOf(row.from)} size="sm" className="mb-1" />}
      <div className={cn("flex min-w-0 max-w-[min(560px,78%)] flex-col gap-1", row.mine ? "items-end" : "items-start")}>
        {group && !row.mine && <span className="px-1 text-xs font-bold text-cream-300">{nameOf(row.from)}</span>}
        {row.messages.map((message, index) => (
          <Bubble
            key={message.id}
            fresh={fresh(message.id)}
            message={message}
            mine={row.mine}
            tailed={index === row.messages.length - 1}
            quote={quoteOf(messages, message.replyTo)}
            quoteName={(code) => (code === me ? "You" : nameOf(code))}
            onReply={() => onReply(message)}
            onRetry={() => onRetry(message)}
            onDelete={() => onDelete(message)}
          />
        ))}
        <span className="flex items-center gap-1.5 px-1 text-[11px] text-mute-2">
          {clockTime(last.at)}
          {row.mine && last.delivery !== "failed" && <TicksIcon ticks={ticksOf(last)} group={group} readers={last.readBy?.length ?? 0} />}
        </span>
      </div>
    </li>
  );
}

function Bubble({
  fresh,
  message,
  mine,
  tailed,
  quote,
  quoteName,
  onReply,
  onRetry,
  onDelete,
}: {
  fresh: boolean;
  message: ChatMessage;
  mine: boolean;
  tailed: boolean;
  quote: ChatMessage | null;
  quoteName: (code: string) => string;
  onReply: () => void;
  onRetry: () => void;
  onDelete: () => void;
}) {
  const failed = message.delivery === "failed";
  const sending = message.delivery === "sending";
  return (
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
        {message.text}
      </div>
      {failed ? (
        <span className="flex shrink-0 items-center gap-1 text-[11px] font-bold text-coral">
          <AlertCircle size={13} aria-hidden="true" />
          Not sent
          <button type="button" onClick={onRetry} className="flex items-center gap-1 rounded-full px-1.5 py-0.5 text-cream-300 hover:bg-cream/8 hover:text-cream">
            <RotateCcw size={11} aria-hidden="true" />
            Retry
          </button>
          <button type="button" onClick={onDelete} aria-label="Delete it" className="rounded-full p-1 text-mute hover:bg-cream/8 hover:text-cream">
            <Trash2 size={11} aria-hidden="true" />
          </button>
        </span>
      ) : (
        <span className="flex shrink-0 items-center opacity-0 transition-opacity group-hover/bubble:opacity-100 focus-within:opacity-100">
          <BubbleButton label="Reply" onClick={onReply} icon={<CornerUpLeft size={13} aria-hidden="true" />} />
          <BubbleButton label="Copy" onClick={() => void navigator.clipboard?.writeText(message.text)} icon={<Copy size={13} aria-hidden="true" />} />
          {mine && <BubbleButton label="Delete here" onClick={onDelete} icon={<Trash2 size={13} aria-hidden="true" />} />}
        </span>
      )}
    </div>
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
  closed: string | null;
  replyTo: ChatMessage | null;
  replyName: string;
  onCancelReply: () => void;
  onSend: (text: string) => Promise<boolean>;
  ref: React.Ref<HTMLTextAreaElement>;
}

/** Where you write: Enter sends, Shift+Enter starts a new line, Esc drops the reply. */
function Composer({ conversation, placeholder, closed, replyTo, replyName, onCancelReply, onSend, ref }: ComposerProps) {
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
  }, [text, conversation]);

  const trimmed = text.trim();
  const over = text.length > CHAT_LIMIT;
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
          disabled={closed !== null}
          placeholder={closed ?? placeholder}
          onChange={(event) => {
            setText(event.target.value);
            if (event.target.value.trim()) void sendTyping(conversation).catch(() => {});
          }}
          onKeyDown={onKeyDown}
          className="max-h-40 min-h-[38px] flex-1 resize-none bg-transparent py-2 text-[14px] leading-snug text-cream outline-none placeholder:text-mute-2 disabled:cursor-not-allowed"
        />
        {text.length > CHAT_LIMIT - 120 && <span className={cn("mb-2.5 text-[11px] font-bold tabular-nums", over ? "text-coral" : "text-mute")}>{CHAT_LIMIT - text.length}</span>}
        <button
          type="button"
          onClick={() => void submit()}
          disabled={!trimmed || over || sending || closed !== null}
          aria-label="Send"
          className="tail grid size-[38px] shrink-0 place-items-center rounded-full bg-cream text-ink-900 transition-[transform,opacity] [--tail:16px] active:scale-95 disabled:opacity-35"
        >
          <SendHorizontal size={16} aria-hidden="true" />
        </button>
      </div>
    </div>
  );
}

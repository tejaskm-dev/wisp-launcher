import { Bell, BellOff, LogIn, MessageCircle, MessageCircleOff, PanelRightClose, PanelRightOpen, Settings2, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import type { ServerChatSummary } from "../../data/types";
import { cn } from "../../lib/cn";
import { serverHeadline } from "../../lib/friends";
import { Toggle } from "../ui/Toggle";
import { FriendAvatar } from "./FriendAvatar";
import { InviteButton } from "./InviteDialog";
import { PaneButton } from "./ProfilePane";
import { FORGET_WORDS, type ServerDoes } from "./ServerList";
import { ServerTile } from "./ServerTile";

const same = (a: string, b: string | null) => a.toLowerCase() === b?.toLowerCase();

/** How a server's chat gets to this Wisp, and who sees it. */
function howItComes(server: ServerChatSummary): string {
  if (server.kind === "own") return "The server runs on this computer, and Wisp shows what players say on it.";
  if (server.kind === "friend") return `${server.hostName}'s Wisp passes the chat on to yours, end-to-end encrypted, while they have it open.`;
  return "Wisp shows what your game shows you, so there's nothing here from when you weren't playing. Only this computer keeps it.";
}

interface ServerPaneProps {
  server: ServerChatSummary;
  does: ServerDoes;
  /** Friends is on: friends could follow a server of yours. */
  friendsOn: boolean;
  faceOf: (from: string) => string | null;
  onShared: (shared: boolean) => void;
  onSilenced: (name: string, silenced: boolean) => void;
}

/** The right of the Friends page with a server's chat open: who's on, how its chat gets here, and what you can do. */
export function ServerPane({ server, does, friendsOn, faceOf, onShared, onSilenced }: ServerPaneProps) {
  const [confirm, setConfirm] = useState(false);
  useEffect(() => setConfirm(false), [server.conversation]);
  const own = server.kind === "own";
  const join = does.joinOf(server);
  const silenced = (name: string) => server.silenced.some((player) => same(player, name));
  const elsewhere = server.silenced.filter((name) => !server.players.some((player) => same(player, name)));

  return (
    <aside aria-label={`About ${server.name}`} className="flex h-full min-h-0 w-[300px] shrink-0 flex-col overflow-y-auto border-l border-cream/7 p-5">
      <div className="flex flex-col items-center text-center">
        <ServerTile server={server} size="xl" ring="border-ink-900" />
        <p className="mt-4 max-w-full break-words font-display text-xl font-bold leading-tight">{server.name}</p>
        <p className={cn("mt-1 text-[13px] font-semibold", server.playing ? "text-moss-soft" : "text-mute")}>{serverHeadline(server, false)}</p>
      </div>

      {join && (
        <button type="button" onClick={join} className="mt-5 flex h-9 shrink-0 items-center justify-center gap-1.5 rounded-full bg-cream text-xs font-bold text-ink-900 transition-transform active:scale-[0.98]">
          <LogIn size={13} aria-hidden="true" />
          Join {server.name}
        </button>
      )}

      {server.players.length > 0 && (
        <PlayerList title={`On now · ${server.players.length}`} names={server.players} server={server} faceOf={faceOf} silenced={silenced} onSilenced={own ? onSilenced : undefined} />
      )}
      {elsewhere.length > 0 && <PlayerList title="Can't write from Wisp" names={elsewhere} server={server} faceOf={faceOf} silenced={silenced} onSilenced={onSilenced} />}

      <p className="ui-well mt-6 rounded-2xl bg-ink-850 px-3.5 py-3 text-xs leading-relaxed text-cream-400">
        {howItComes(server)}
        {server.canSend && server.player && (
          <>
            {" "}
            You write as <span className="font-bold text-cream-300">{server.player}</span>.
          </>
        )}
      </p>

      {own && friendsOn && server.shared !== null && (
        <div className="mt-5">
          <Toggle checked={server.shared} onChange={onShared} label="Friends can follow this chat" description={server.shared ? "Friends who've joined it can read and write from their Wisp." : "Only you see it here. With plugins it starts off, as staff channels can look like public chat."} />
        </div>
      )}

      <section className="mt-5 flex flex-col gap-1">
        {own && (
          <PaneButton icon={<Settings2 size={15} aria-hidden="true" />} onClick={() => does.openPage(server)}>
            Open its page
          </PaneButton>
        )}
        <PaneButton icon={server.muted ? <BellOff size={15} aria-hidden="true" /> : <Bell size={15} aria-hidden="true" />} onClick={() => does.setMuted(server, !server.muted)}>
          {server.muted ? "Muted: messages don't alert" : "Mute alerts from it"}
        </PaneButton>
      </section>

      {!own && (
        <section className="mt-auto flex flex-col gap-1 pt-6">
          {confirm ? (
            <div className="rounded-2xl bg-coral/10 p-3.5">
              <p className="break-words text-[13px] font-bold">Remove {server.name}?</p>
              <p className="mt-1 text-xs leading-relaxed text-mute">{FORGET_WORDS}</p>
              <div className="mt-3 flex gap-2">
                <button type="button" onClick={() => does.forget(server)} className="h-8 rounded-full bg-coral px-3.5 text-xs font-bold text-ink-900">
                  Remove
                </button>
                <button type="button" autoFocus onClick={() => setConfirm(false)} className="h-8 rounded-full px-3 text-xs font-bold text-cream-300 hover:bg-cream/8">
                  Keep
                </button>
              </div>
            </div>
          ) : (
            <PaneButton danger icon={<Trash2 size={15} aria-hidden="true" />} onClick={() => setConfirm(true)}>
              Remove from the list
            </PaneButton>
          )}
        </section>
      )}
    </aside>
  );
}

function PlayerList({ title, names, server, faceOf, silenced, onSilenced }: { title: string; names: string[]; server: ServerChatSummary; faceOf: (from: string) => string | null; silenced: (name: string) => boolean; onSilenced?: (name: string, silenced: boolean) => void }) {
  return (
    <section aria-label={title} className="mt-6">
      <h3 className="mb-2 text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">{title}</h3>
      <ul className="flex flex-col gap-1.5">
        {names.map((name) => {
          const me = same(name, server.player);
          const quiet = silenced(name);
          const label = quiet ? `Let ${name} write from Wisp` : `Stop ${name} writing from Wisp`;
          return (
            <li key={name} className="group/player flex min-h-9 items-center gap-2.5">
              <FriendAvatar face={faceOf(me ? "me" : `mc:${name}`)} name={name} size="sm" />
              <span className="min-w-0 flex-1 truncate text-sm font-semibold">
                {name}
                {me && <span className="font-normal text-mute"> (you)</span>}
              </span>
              {onSilenced && !me && (
                <button
                  type="button"
                  onClick={() => onSilenced(name, !quiet)}
                  aria-label={label}
                  title={label}
                  className={cn("grid size-8 shrink-0 place-items-center rounded-lg transition-[opacity,color,background-color] hover:bg-cream/8 hover:text-cream focus-visible:opacity-100 group-hover/player:opacity-100", quiet ? "text-coral" : "text-mute opacity-0")}
                >
                  {quiet ? <MessageCircleOff size={14} aria-hidden="true" /> : <MessageCircle size={14} aria-hidden="true" />}
                </button>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

const HEADER_BUTTON = "grid size-9 shrink-0 place-items-center rounded-xl text-mute transition-colors hover:bg-cream/8 hover:text-cream";

/** Shows or hides the details on the right. */
export function PaneToggle({ open, onToggle }: { open: boolean; onToggle: () => void }) {
  return (
    <button type="button" onClick={onToggle} aria-label={open ? "Hide details" : "Show details"} aria-pressed={open} className={cn("ml-auto", HEADER_BUTTON)}>
      {open ? <PanelRightClose size={17} aria-hidden="true" /> : <PanelRightOpen size={17} aria-hidden="true" />}
    </button>
  );
}

/** Above a server's chat: which one, who's on, and its alerts and page a click away. */
export function ServerHeader({ server, does, paneOpen, onTogglePane, onInvite }: { server: ServerChatSummary; does: ServerDoes; paneOpen: boolean; onTogglePane: () => void; /** For a server of yours. */ onInvite?: () => void }) {
  const mute = server.muted ? "Unmute alerts" : "Mute alerts";
  return (
    <header className="flex h-16 shrink-0 items-center gap-3 border-b border-cream/7 px-6">
      <ServerTile server={server} size="sm" />
      <div className="min-w-0 flex-1">
        <h2 className="truncate font-display text-base font-bold leading-tight">{server.name}</h2>
        <p className={cn("truncate text-xs", server.playing ? "text-moss-soft" : "text-mute")}>{serverHeadline(server)}</p>
      </div>
      <div className="flex shrink-0 items-center gap-0.5">
        {onInvite && <InviteButton onClick={onInvite} className="mr-1.5" />}
        {server.kind === "own" && (
          <button type="button" onClick={() => does.openPage(server)} aria-label="Open its page" title="Open its page" className={HEADER_BUTTON}>
            <Settings2 size={17} aria-hidden="true" />
          </button>
        )}
        <button type="button" onClick={() => does.setMuted(server, !server.muted)} aria-label={mute} title={mute} className={HEADER_BUTTON}>
          {server.muted ? <BellOff size={17} aria-hidden="true" /> : <Bell size={17} aria-hidden="true" />}
        </button>
        <PaneToggle open={paneOpen} onToggle={onTogglePane} />
      </div>
    </header>
  );
}

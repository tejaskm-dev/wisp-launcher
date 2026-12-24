import { AtSign, Copy, KeyRound, Link2, LoaderCircle, Send, UserPlus } from "lucide-react";
import { useEffect, useState } from "react";
import { addFriend, findFriendsByName, lookUpFriend } from "../../data/api";
import type { FriendLookup, SocialView } from "../../data/types";
import { formatFriendCode, readMinecraftName, readTypedCode } from "../../lib/friends";
import { inviteIn, inviteLink, invitesTo } from "../../lib/links";
import { openInvite } from "../../state/invites";
import { timeAgo } from "../../lib/format";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { Segmented } from "../ui/Segmented";
import { CopyButton } from "./CopyButton";
import { FriendAvatar } from "./FriendAvatar";
import { failureText } from "./useSocial";

type Found = { state: "idle" } | { state: "looking" } | { state: "found"; lookup: FriendLookup } | { state: "error"; message: string };

const ALREADY: Record<NonNullable<FriendLookup["already"]>, string> = {
  me: "That's your own code.",
  friend: "You're already friends.",
  asked: "You've asked them already: it's waiting for them.",
  asking: "They asked you first. Sending accepts it.",
  blocked: "You blocked them. Unblock them first (Friends, Blocked).",
};

/**
 * Adding a friend: their short code (or full key), tidied as you type; who it belongs to, looked
 * up before anything is sent; a note so they know it's you. Your own code to share, beside it.
 */
type Mode = "name" | "code";

export function AddFriendDialog({ open, onClose, social, onAdded, code }: { open: boolean; onClose: () => void; social: SocialView; onAdded: (next: SocialView, name: string) => void; /** Theirs, from an invite link. */ code?: string }) {
  const [mode, setMode] = useState<Mode>(code ? "code" : "name");
  const [typed, setTyped] = useState(code ?? "");
  const [note, setNote] = useState("");
  const [found, setFound] = useState<Found>({ state: "idle" });
  const [sending, setSending] = useState(false);
  const kind = readTypedCode(typed);

  useEffect(() => {
    if (!open && !code) {
      setMode("name");
      setTyped("");
      setNote("");
      setFound({ state: "idle" });
    }
  }, [open, code]);

  // A whole code: who is it?
  useEffect(() => {
    if (mode !== "code") return;
    if (kind !== "short" && kind !== "key") {
      setFound(kind === "server-code" ? { state: "error", message: "That's a server's join code. Join it from Servers, Join with a code." } : { state: "idle" });
      return;
    }
    let active = true;
    setFound({ state: "looking" });
    const timer = window.setTimeout(() => {
      lookUpFriend(typed.trim()).then(
        (lookup) => active && setFound({ state: "found", lookup }),
        (failure: unknown) => active && setFound({ state: "error", message: failureText(failure) }),
      );
    }, 350);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [typed, kind, mode]);

  const lookup = found.state === "found" ? found.lookup : null;
  const blocked = lookup?.already === "me" || lookup?.already === "friend" || lookup?.already === "asked" || lookup?.already === "blocked";
  const ready = lookup !== null && !blocked && !sending;

  const send = async () => {
    if (!lookup || !ready) return;
    setSending(true);
    try {
      const next = await addFriend(lookup.key, note.trim() || null);
      onAdded(next, lookup.name ?? lookup.friendCode);
      onClose();
    } catch (failure: unknown) {
      setFound({ state: "error", message: failureText(failure) });
    } finally {
      setSending(false);
    }
  };

  const yours = (
    <div className="ui-well flex items-center gap-3 rounded-2xl bg-ink-900/50 p-3.5">
      <div className="min-w-0 flex-1">
        <p className="text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">Yours, to share</p>
        <p className="font-mono text-lg font-bold tracking-[0.1em]">{social.friendCode}</p>
        <p className="mt-0.5 text-xs text-mute">{social.findableByName && social.minecraftName ? <>Friends can also find you as <span className="font-semibold text-cream-300">{social.minecraftName}</span>.</> : "Finding you by Minecraft name is off (Settings, Notifications)."}</p>
      </div>
      <div className="flex shrink-0 flex-col gap-1.5">
        <CopyButton value={inviteLink(social.friendCode)} label="Copy link" icon={Link2} />
        <CopyButton value={social.friendCode} label="Copy code" icon={Copy} />
      </div>
    </div>
  );

  /** A pasted invite link: a friend's fills in their code, a server's opens its own window. */
  const pasted = (text: string): boolean => {
    const invite = inviteIn(text);
    if (!invite) return false;
    if (invitesTo(invite) === "friend") switchTo("code", invite);
    else {
      onClose();
      openInvite(invite);
    }
    return true;
  };

  // Typing a code into the name box: the code box takes it.
  const switchTo = (next: Mode, text = "") => {
    setMode(next);
    setTyped(next === "code" ? formatFriendCode(text) : text);
    setFound({ state: "idle" });
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      title="Add a friend"
      description={code ? "This link is from the player below. Send a request, and once they accept you can chat and join each other's servers." : mode === "name" ? "Search for their Minecraft name, or use their friend code." : "Type their friend code. You'll see who it is before anything is sent."}
      footer={
        mode === "code" ? (
          <>
            <Button variant="secondary" onClick={onClose}>
              Cancel
            </Button>
            <Button icon={sending ? undefined : Send} disabled={!ready} onClick={() => void send()}>
              {sending ? "Sending…" : lookup?.already === "asking" ? "Accept their request" : "Send request"}
            </Button>
          </>
        ) : (
          <Button variant="secondary" onClick={onClose}>
            Done
          </Button>
        )
      }
    >
      {!code && <Segmented<Mode>
        label="Find them by"
        value={mode}
        options={[
          { value: "name", label: "Minecraft name" },
          { value: "code", label: "Friend code" },
        ]}
        onChange={(next) => switchTo(next)}
        className="mb-4"
      />}
      {mode === "name" ? (
        <NameSearch
          note={note}
          onNote={setNote}
          onPasted={pasted}
          onCode={(text) => switchTo("code", text)}
          onAdded={(next, name) => {
            onAdded(next, name);
            onClose();
          }}
          footer={yours}
        />
      ) : (
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void send();
        }}
        className="flex flex-col gap-4"
      >
        <label className="ui-field flex h-14 items-center gap-3 rounded-2xl border border-cream/12 bg-ink-900/70 px-4 focus-within:border-cream/35">
          <KeyRound size={18} className="shrink-0 text-mute" aria-hidden="true" />
          <input
            aria-label="Their friend code"
            autoFocus
            value={typed}
            onChange={(event) => pasted(event.target.value) || setTyped(formatFriendCode(event.target.value))}
            placeholder="K7M2-9QXA-4F2P"
            spellCheck={false}
            autoCapitalize="characters"
            autoComplete="off"
            className="min-w-0 flex-1 bg-transparent font-mono text-xl font-bold tracking-[0.12em] text-cream outline-none placeholder:text-mute-2/60"
          />
          {found.state === "looking" && <LoaderCircle size={18} className="shrink-0 animate-spin text-mute" aria-label="Looking them up" />}
        </label>

        <div aria-live="polite" className="min-h-[76px]">
          {lookup ? (
            <div className="wisp-card flex items-center gap-3.5 p-3.5 [--tail:24px]">
              <FriendAvatar face={lookup.face} name={lookup.name ?? "?"} size="lg" />
              <div className="min-w-0 flex-1">
                <p className="truncate font-display text-lg font-bold">{lookup.name ?? "Someone on Wisp"}</p>
                <p className="truncate font-mono text-xs text-mute">{lookup.friendCode}</p>
                {lookup.already && <p className={blocked ? "mt-1 text-xs font-semibold text-amber-soft" : "mt-1 text-xs font-semibold text-moss-soft"}>{ALREADY[lookup.already]}</p>}
              </div>
            </div>
          ) : found.state === "error" ? (
            <p className="rounded-2xl bg-coral/10 px-4 py-3 text-sm leading-relaxed text-cream-300">{found.message}</p>
          ) : kind === "partial" ? (
            <p className="px-1 text-sm text-mute">{12 - typed.replace(/-/g, "").length} more to go.</p>
          ) : (
            <p className="px-1 text-sm leading-relaxed text-mute">Friend codes are twelve letters and numbers. A full key (npub…) works too.</p>
          )}
        </div>

        {lookup && !blocked && (
          <label className="flex h-11 items-center ui-field rounded-xl border border-cream/12 bg-ink-900/60 px-3.5 focus-within:border-cream/35">
            <span className="sr-only">A note (optional)</span>
            <input value={note} maxLength={200} onChange={(event) => setNote(event.target.value)} placeholder="A note, so they know it's you (optional)" className="min-w-0 flex-1 bg-transparent text-sm text-cream outline-none placeholder:text-mute-2" />
          </label>
        )}

        {!code && yours}
      </form>
      )}
    </Dialog>
  );
}

type Search = { state: "idle" } | { state: "looking"; name: string } | { state: "found"; name: string; people: FriendLookup[] } | { state: "error"; message: string };

/**
 * Finding someone by the name they play as. A name isn't proof (offline accounts choose any), so
 * every match shows its friend code, and two players under one name are called out.
 */
function NameSearch({ note, onNote, onPasted, onCode, onAdded, footer }: { note: string; onNote: (note: string) => void; onPasted: (text: string) => boolean; onCode: (text: string) => void; onAdded: (next: SocialView, name: string) => void; footer: React.ReactNode }) {
  const [typed, setTyped] = useState("");
  const [search, setSearch] = useState<Search>({ state: "idle" });
  const [sending, setSending] = useState<string | null>(null);
  const name = readMinecraftName(typed);

  useEffect(() => {
    if (!name) {
      setSearch(typed.trim() ? { state: "error", message: "Minecraft names are letters, numbers, spaces and underscores, up to 20." } : { state: "idle" });
      return;
    }
    let active = true;
    setSearch({ state: "looking", name });
    const timer = window.setTimeout(() => {
      findFriendsByName(name).then(
        (people) => active && setSearch({ state: "found", name, people }),
        (failure: unknown) => active && setSearch({ state: "error", message: failureText(failure) }),
      );
    }, 450);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [name, typed]);

  const add = async (person: FriendLookup) => {
    setSending(person.key);
    try {
      onAdded(await addFriend(person.key, note.trim() || null), person.name ?? person.minecraft ?? person.friendCode);
    } catch (failure: unknown) {
      setSearch({ state: "error", message: failureText(failure) });
    } finally {
      setSending(null);
    }
  };

  const people = search.state === "found" ? search.people : [];
  const now = Date.now();
  return (
    <div className="flex flex-col gap-4">
      <label className="ui-field flex h-14 items-center gap-3 rounded-2xl border border-cream/12 bg-ink-900/70 px-4 focus-within:border-cream/35">
        <AtSign size={18} className="shrink-0 text-mute" aria-hidden="true" />
        <input
          aria-label="Their Minecraft name"
          autoFocus
          value={typed}
          onChange={(event) => {
            const text = event.target.value;
            if (onPasted(text)) return;
            const kind = readTypedCode(text);
            if (kind === "short" || kind === "key" || /^[0-9A-Za-z]{4}-/.test(text.trim())) onCode(text);
            else setTyped(text.replace(/\s/g, ""));
          }}
          placeholder="Their Minecraft name"
          spellCheck={false}
          autoComplete="off"
          maxLength={120}
          className="min-w-0 flex-1 bg-transparent text-xl font-bold text-cream outline-none placeholder:font-semibold placeholder:text-mute-2/60"
        />
        {search.state === "looking" && <LoaderCircle size={18} className="shrink-0 animate-spin text-mute" aria-label="Searching" />}
      </label>

      <div aria-live="polite" className="flex min-h-[76px] flex-col gap-2">
        {search.state === "error" ? (
          <p className="rounded-2xl bg-coral/10 px-4 py-3 text-sm leading-relaxed text-cream-300">{search.message}</p>
        ) : search.state === "found" && people.length === 0 ? (
          <p className="px-1 text-sm leading-relaxed text-mute">
            Nobody on Wisp goes by <span className="font-semibold text-cream-300">{search.name}</span> yet, or they've turned off being found by name. Ask them for their friend code.
          </p>
        ) : search.state === "found" ? (
          <>
            {people.length > 1 && (
              <p className="rounded-xl bg-amber/10 px-3.5 py-2.5 text-xs leading-relaxed text-amber-soft">
                {people.length} players go by {search.name} on Wisp. Check the friend code with your friend before you add one.
              </p>
            )}
            <ul className="flex flex-col gap-2" aria-label="Players with that name">
              {people.map((person) => {
                const blocked = person.already === "me" || person.already === "friend" || person.already === "asked" || person.already === "blocked";
                return (
                  <li key={person.key} className="wisp-card flex items-center gap-3.5 p-3 [--tail:22px]">
                    <FriendAvatar face={person.face} name={person.name ?? "?"} />
                    <div className="min-w-0 flex-1">
                      <p className="truncate font-display text-base font-bold">
                        {person.name}
                        {person.minecraft && person.minecraft !== person.name && <span className="ml-1.5 text-xs font-semibold text-mute">@{person.minecraft}</span>}
                      </p>
                      <p className="truncate text-xs text-mute">
                        <span className="font-mono">{person.friendCode}</span>
                        {person.seen ? ` · on Wisp ${timeAgo(person.seen, now)}` : ""}
                      </p>
                      {person.already && <p className={blocked ? "mt-0.5 text-xs font-semibold text-amber-soft" : "mt-0.5 text-xs font-semibold text-moss-soft"}>{ALREADY[person.already]}</p>}
                    </div>
                    {!blocked && (
                      <Button size="md" icon={sending === person.key ? undefined : UserPlus} disabled={sending !== null} onClick={() => void add(person)}>
                        {sending === person.key ? "Sending…" : person.already === "asking" ? "Accept" : "Add"}
                      </Button>
                    )}
                  </li>
                );
              })}
            </ul>
          </>
        ) : (
          <p className="px-1 text-sm leading-relaxed text-mute">The name they play Minecraft as. Wisp finds everyone who goes by it and lets themselves be found.</p>
        )}
      </div>

      {people.some((person) => !person.already || person.already === "asking") && (
        <label className="flex h-11 items-center ui-field rounded-xl border border-cream/12 bg-ink-900/60 px-3.5 focus-within:border-cream/35">
          <span className="sr-only">A note (optional)</span>
          <input value={note} maxLength={200} onChange={(event) => onNote(event.target.value)} placeholder="A note, so they know it's you (optional)" className="min-w-0 flex-1 bg-transparent text-sm text-cream outline-none placeholder:text-mute-2" />
        </label>
      )}
      {footer}
    </div>
  );
}

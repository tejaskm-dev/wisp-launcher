import { Check, LoaderCircle, Users } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { bringSetup, getSetups, getSocial, leaveSetup, onSetupsChange, onSocialChange, shareSetup } from "../../data/api";
import type { Friend, Instance, SetupsView, SharedWith } from "../../data/types";
import { cn } from "../../lib/cn";
import { useApp } from "../../state/AppContext";
import { FriendAvatar } from "../friends/FriendAvatar";
import { Button } from "../ui/Button";
import { Popover } from "../ui/Popover";
import { Heading, QuickButton, Text } from "./QuickSettings";
import { Reveal, listNames, message } from "./shared";

// Playing with the same setup as a friend: the button on an instance that shares it, and the
// line on one that follows a friend's.

/** What's shared with friends and followed from them, kept current. */
export function useSetups(): [SetupsView | null, (next: SetupsView) => void] {
  const [setups, setSetups] = useState<SetupsView | null>(null);
  useEffect(() => {
    let live = true;
    const load = () => void getSetups().then((found) => live && setSetups(found), () => {});
    load();
    const stop = onSetupsChange(load);
    return () => {
      live = false;
      stop();
    };
  }, []);
  return [setups, setSetups];
}

function useFriends(): Friend[] | null {
  const [friends, setFriends] = useState<Friend[] | null>(null);
  useEffect(() => {
    let live = true;
    const load = () => void getSocial().then((social) => live && setFriends(social.enabled ? social.friends : []), () => {});
    load();
    const stop = onSocialChange(load);
    return () => {
      live = false;
      stop();
    };
  }, []);
  return friends;
}

function standing(shared: SharedWith | undefined): string {
  if (!shared) return "";
  if (shared.following === false) return "Said no";
  if (shared.following === null) return shared.upToDate ? "Hasn't answered yet" : "Waiting for them to come online";
  return shared.upToDate ? "Has it, up to date" : "Gets your changes when they're online";
}

/** Shares an instance's mods with friends. Only there once there's a friend to share with. */
export function ShareButton({ instance }: { instance: Instance }) {
  const { notify } = useApp();
  const anchor = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [setups, setSetups] = useSetups();
  const friends = useFriends();
  const shared = setups?.shared.find((one) => one.instanceId === instance.id)?.with ?? [];
  const nameOf = (code: string) => friends?.find((friend) => friend.code === code)?.name ?? "A friend";

  const flip = useCallback(
    async (code: string, on: boolean) => {
      setBusy(code);
      try {
        const codes = shared.filter((one) => one.following !== false).map((one) => one.code);
        setSetups(await shareSetup(instance.id, on ? [...codes, code] : codes.filter((one) => one !== code)));
      } catch (failure) {
        notify({ tone: "info", title: on ? "Couldn't share it" : "Couldn't stop sharing it", body: message(failure) });
      } finally {
        setBusy(null);
      }
    },
    [shared, instance.id, setSetups, notify],
  );

  if (!setups || !friends || friends.length === 0 || instance.loader === "vanilla" || setups.following.some((one) => one.instanceId === instance.id)) return null;
  const active = shared.filter((one) => one.following !== false);
  const label = active.length === 0 ? "Share with a friend" : active.length === 1 ? `Shared with ${nameOf(active[0].code)}` : `Shared with ${active.length} friends`;
  return (
    <>
      <QuickButton anchor={anchor} icon={<Users size={15} aria-hidden="true" />} label={label} open={open} onClick={() => setOpen((value) => !value)} />
      <Popover open={open} anchorRef={anchor} placement="bottom-start" onClose={() => setOpen(false)} label="Share with a friend" className="w-[360px]">
        <div className="p-4">
          <Heading>Play with the same setup</Heading>
          <Text>They get their own copy with your mods and packs, on the same Minecraft version. When you change something, theirs follows the next time they press Play. Your worlds, screenshots and settings stay here.</Text>
          <ul className="-mx-2 mt-3 flex max-h-[280px] flex-col overflow-y-auto">
            {friends.map((friend) => {
              const one = shared.find((candidate) => candidate.code === friend.code);
              const on = one !== undefined && one.following !== false;
              const state = standing(one);
              return (
                <li key={friend.code}>
                  <button
                    type="button"
                    role="checkbox"
                    aria-checked={on}
                    disabled={busy !== null}
                    onClick={() => void flip(friend.code, !on)}
                    className="flex w-full items-center gap-3 rounded-2xl px-2 py-2 text-left transition-colors hover:bg-cream/6 disabled:cursor-default"
                  >
                    <FriendAvatar face={friend.profile.face} name={friend.name} size="sm" />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-sm font-bold">{friend.name}</span>
                      {state && <span className="block truncate text-xs text-mute">{state}</span>}
                    </span>
                    <span className={cn("grid size-6 shrink-0 place-items-center rounded-lg border transition-colors", on ? "border-cream bg-cream text-ink-900" : "border-cream/25 text-transparent")}>
                      {busy === friend.code ? <LoaderCircle size={13} className={cn("animate-spin", on ? "text-ink-900" : "text-cream")} aria-hidden="true" /> : <Check size={14} strokeWidth={3} aria-hidden="true" />}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
          <p className="mt-3 text-xs leading-relaxed text-mute-2">Mods come from Modrinth, not from you: ones that aren't there are named to them instead. They need the newest Wisp too.</p>
        </div>
      </Popover>
    </>
  );
}

/** On an instance that follows a friend's: whether it's up to date, and what couldn't come along. */
export function FollowNote({ instance, locked, onChanged }: { instance: Instance; locked: boolean; onChanged: () => void }) {
  const { notify, refreshHome } = useApp();
  const [setups, setSetups] = useSetups();
  const friends = useFriends();
  const [busy, setBusy] = useState<"bring" | "leave" | null>(null);
  const [asking, setAsking] = useState(false);
  const one = setups?.following.find((candidate) => candidate.instanceId === instance.id);
  if (!one) return null;
  const friend = friends?.find((candidate) => candidate.code === one.from);
  const name = friend?.name ?? "your friend";

  const run = async (what: "bring" | "leave", work: () => Promise<SetupsView>, failTitle: string) => {
    setBusy(what);
    try {
      const next = await work();
      await refreshHome();
      setSetups(next);
      onChanged();
    } catch (failure) {
      notify({ tone: "info", title: failTitle, body: message(failure) });
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="rounded-[20px] border border-cream/10 bg-cream/[0.03] px-4 py-3">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <FriendAvatar face={friend?.profile.face ?? null} name={name} size="sm" />
        <p className="min-w-[200px] flex-1 text-[13px] leading-snug">
          <span className="font-bold">Same setup as {name}</span>
          <span className="text-mute">
            {" · "}
            {!one.behind ? "up to date" : one.changes === 0 ? `they moved to ${one.label}; it comes in when you press Play` : `${one.changes === 1 ? "1 change comes" : `${one.changes} changes come`} in when you press Play`}
          </span>
        </p>
        {one.behind && (
          <Button variant="secondary" disabled={locked || busy !== null} onClick={() => void run("bring", () => bringSetup(instance.id), "Couldn't bring the changes in")} className="h-9 px-3.5 text-[13px]">
            {busy === "bring" ? "Bringing them in…" : "Bring in now"}
          </Button>
        )}
        <button type="button" disabled={busy !== null} aria-expanded={asking} onClick={() => setAsking(!asking)} className="rounded-full px-2 py-1 text-[13px] font-bold text-mute transition-colors hover:text-cream">
          Stop following
        </button>
      </div>
      {one.own.length > 0 && (
        <p className="mt-2 text-xs leading-relaxed text-mute">
          <span className="font-bold text-cream-300">{name} also has, but Modrinth doesn't:</span> {listNames(one.own, 5)}. Ask them for {one.own.length === 1 ? "it" : "those"}.
        </p>
      )}
      <Reveal open={asking}>
        <div className="flex flex-wrap items-center gap-3 pt-3">
          <p className="min-w-[220px] flex-1 text-xs leading-relaxed text-mute">It keeps everything it has now, and {name}'s changes stop coming.</p>
          <Button variant="secondary" disabled={busy !== null} onClick={() => void run("leave", () => leaveSetup(one.from, one.id), "Couldn't stop following")} className="h-9 px-3.5 text-[13px]">
            {busy === "leave" ? "Stopping…" : "Make it all mine"}
          </Button>
        </div>
      </Reveal>
    </div>
  );
}

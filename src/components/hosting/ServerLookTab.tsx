import { Check, LoaderCircle, RotateCcw } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useCallback, useEffect, useRef, useState } from "react";
import { getServerLook, restartHostedServer, setServerLook } from "../../data/api";
import type { HostedView, ServerLook } from "../../data/types";
import { cn } from "../../lib/cn";
import { loadGameFont, type GameFont } from "../../lib/gameFont";
import { easeIn, easeOutExpo } from "../../lib/motion";
import { readMessage, writeMessage } from "../../lib/motd";
import { useApp } from "../../state/AppContext";
import { Button } from "../ui/Button";
import { Skeleton } from "../ui/Skeleton";
import { LookEditor, type Look } from "./LookEditor";

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));
/** Changes are saved once they've settled for this long. */
const SETTLE_MS = 500;
const swap = {
  initial: { opacity: 0, y: 6 },
  animate: { opacity: 1, y: 0, transition: { duration: 0.3, ease: easeOutExpo } },
  exit: { opacity: 0, y: -4, transition: { duration: 0.14, ease: easeIn } },
} as const;

/**
 * How the server looks in every player's server list. Changes save by themselves; a running server
 * shows them once it restarts, which this offers to do.
 */
export function ServerLookTab({ server, onChange, dropped }: { server: HostedView; onChange: (server: HostedView) => void; dropped: string | null }) {
  const { notify } = useApp();
  const [look, setLook] = useState<Look | null>(null);
  const [waiting, setWaiting] = useState(false);
  const [saving, setSaving] = useState<"idle" | "saving" | "saved">("idle");
  const [restarting, setRestarting] = useState(false);
  const font = useRef<GameFont | null>(null);
  const pending = useRef<ServerLook | null>(null);
  const timer = useRef(0);
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const here = useRef(true);

  // One save after another, so an older one never lands on top.
  const flush = useCallback(() => {
    window.clearTimeout(timer.current);
    const next = pending.current;
    if (!next) return;
    pending.current = null;
    queue.current = queue.current
      .then(() => setServerLook(server.id, next))
      .then(
        (saved) => {
          if (!here.current) return;
          setWaiting(saved.waiting);
          if (!pending.current) setSaving("saved");
        },
        (failure: unknown) => {
          if (here.current) setSaving("idle");
          notify({ tone: "info", title: "Couldn't save the look", body: message(failure) });
        },
      );
  }, [server.id, notify]);

  useEffect(() => {
    here.current = true;
    let active = true;
    void Promise.all([getServerLook(server.id), loadGameFont(server.gameVersion)]).then(
      ([saved, letters]) => {
        if (!active) return;
        font.current = letters;
        setLook({ message: readMessage(saved.motd, letters.measure), icon: saved.icon });
        setWaiting(saved.waiting);
      },
      (failure: unknown) => active && notify({ tone: "info", title: "Couldn't read the server's look", body: message(failure) }),
    );
    return () => {
      active = false;
      here.current = false;
      // Left before it settled: saved all the same.
      flush();
    };
  }, [server.id, server.gameVersion, flush, notify]);

  // A restart puts what was waiting on show.
  useEffect(() => {
    let active = true;
    void getServerLook(server.id).then((saved) => active && !pending.current && setWaiting(saved.waiting), () => undefined);
    return () => {
      active = false;
    };
  }, [server.id, server.state, server.startedAt]);

  const change = useCallback(
    (next: Look) => {
      setLook(next);
      if (!font.current) return;
      pending.current = { motd: writeMessage(next.message, font.current.measure), icon: next.icon };
      setSaving("saving");
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(flush, SETTLE_MS);
    },
    [flush],
  );

  // A picture dropped on the page is the new icon.
  const taken = useRef<string | null>(null);
  useEffect(() => {
    if (!dropped || !look || taken.current === dropped) return;
    taken.current = dropped;
    change({ ...look, icon: dropped });
  }, [dropped, look, change]);

  const restart = async () => {
    setRestarting(true);
    flush();
    try {
      await queue.current;
      onChange(await restartHostedServer(server.id));
    } catch (failure: unknown) {
      notify({ tone: "info", title: "Couldn't restart it", body: message(failure) });
    } finally {
      if (here.current) setRestarting(false);
    }
  };

  if (!look) return <Skeleton className="h-[320px] w-full rounded-[24px]" />;
  const playing = server.players.length;
  const asks = waiting && server.state === "running";
  return (
    <LookEditor
      name={server.name}
      version={server.gameVersion}
      players={playing}
      maxPlayers={server.maxPlayers}
      value={look}
      onChange={change}
      // Always as tall, whichever it says: nothing below may move under the pointer.
      under={
        <div className={cn("grid items-center", server.state === "running" && "min-h-[60px]")}>
          <AnimatePresence mode="popLayout" initial={false}>
            {asks ? (
              <m.div key="restart" {...swap} className="ui-note flex flex-wrap items-center gap-3 rounded-2xl border border-amber/25 bg-amber/8 px-4 py-2.5">
                <p className="min-w-[220px] flex-1 text-sm leading-relaxed text-cream-200">
                  Saved. Players see it once the server restarts{playing > 0 ? `, and ${playing === 1 ? `${server.players[0]} is` : `${playing} players are`} on it right now` : ""}.
                </p>
                <Button icon={RotateCcw} className="h-10 px-4 text-[13px]" disabled={restarting} onClick={() => void restart()}>
                  {restarting ? "Restarting…" : "Restart now"}
                </Button>
              </m.div>
            ) : (
              <m.p key="who" {...swap} className="text-[13px] leading-relaxed text-mute">
                Everyone sees this while the server runs, with or without Wisp. Only the name on top is up to each player: it's {server.name} for those who join through Wisp.
              </m.p>
            )}
          </AnimatePresence>
        </div>
      }
      aside={
        <span className="flex h-8 items-center gap-1.5 text-xs text-mute" aria-live="polite">
          {saving === "saving" && <LoaderCircle size={13} className="animate-spin" aria-hidden="true" />}
          {saving === "saved" && <Check size={13} className="text-moss-soft" aria-hidden="true" />}
          {saving === "saving" ? "Saving…" : saving === "saved" ? "Saved" : ""}
        </span>
      }
    />
  );
}

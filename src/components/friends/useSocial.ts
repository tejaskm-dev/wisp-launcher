import { useCallback, useEffect, useRef, useState } from "react";
import { getSocial, onChat, onSocialChange } from "../../data/api";
import type { SocialView } from "../../data/types";
import { isServerChat } from "../../lib/friends";
import { useApp } from "../../state/AppContext";

export const failureText = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));

/** Runs a change that answers with the new friends state: with a spinner, and a toast if it fails. */
export type Act = (label: string, work: () => Promise<SocialView>, failTitle: string) => Promise<boolean>;

/**
 * The friends state the Friends page shows, kept current: it reloads when friends change, when a
 * message arrives (unread counts), and every half minute (a friend quietly closing Wisp).
 */
export function useSocial() {
  const { notify } = useApp();
  const [social, setSocial] = useState<SocialView | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const alive = useRef(true);

  const reload = useCallback(() => {
    getSocial().then(
      (found) => {
        if (!alive.current) return;
        setSocial(found);
        setFailed(null);
      },
      (failure: unknown) => alive.current && setFailed(failureText(failure)),
    );
  }, []);

  useEffect(() => {
    alive.current = true;
    reload();
    const stopSocial = onSocialChange(reload);
    // Servers' chat has its own list (useServerChats), and can be busy.
    const stopChat = onChat((conversation) => !isServerChat(conversation) && reload());
    const timer = window.setInterval(reload, 30_000);
    return () => {
      alive.current = false;
      stopSocial();
      stopChat();
      window.clearInterval(timer);
    };
  }, [reload]);

  const act: Act = useCallback(
    async (label, work, failTitle) => {
      setBusy(label);
      try {
        const next = await work();
        if (alive.current) setSocial(next);
        return true;
      } catch (failure: unknown) {
        notify({ tone: "info", title: failTitle, body: failureText(failure) });
        return false;
      } finally {
        if (alive.current) setBusy(null);
      }
    },
    [notify],
  );

  return { social, failed, busy, act, reload, setSocial };
}

import { useCallback, useEffect, useRef, useState } from "react";
import { getServerChats, onServerChats } from "../../data/api";
import type { ServerChatSummary } from "../../data/types";
import { useApp } from "../../state/AppContext";
import { coalesce } from "./coalesce";
import { failureText } from "./useSocial";

/** Runs a change that answers with the new list of servers, with a toast if it fails. */
export type ActOnServers = (work: () => Promise<ServerChatSummary[]>, failTitle: string) => Promise<boolean>;

/** The list changes with every line said anywhere: often enough to feel live, no more. */
const RELOAD_GAP_MS = 400;

/**
 * The servers you're in, each with its chat, kept current. Null while the list is loading. It
 * doesn't need Friends to be on.
 */
export function useServerChats() {
  const { notify } = useApp();
  const [servers, setServers] = useState<ServerChatSummary[] | null>(null);
  const alive = useRef(true);

  /** Fetches the list again, and gives it back. */
  const reload = useCallback(async () => {
    const found = await getServerChats().catch(() => null);
    // One that fails keeps what's shown; without any, there's nothing to list.
    if (alive.current) setServers((current) => found ?? current ?? []);
    return found;
  }, []);

  useEffect(() => {
    alive.current = true;
    const loading = coalesce(reload, RELOAD_GAP_MS);
    loading.run();
    const stop = onServerChats(loading.run);
    return () => {
      alive.current = false;
      loading.stop();
      stop();
    };
  }, [reload]);

  const act: ActOnServers = useCallback(
    async (work, failTitle) => {
      try {
        const next = await work();
        if (alive.current) setServers(next);
        return true;
      } catch (failure: unknown) {
        notify({ tone: "info", title: failTitle, body: failureText(failure) });
        return false;
      }
    },
    [notify],
  );

  return { servers, reload, act };
}

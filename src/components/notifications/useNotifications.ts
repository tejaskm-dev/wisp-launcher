import { useCallback, useEffect, useState } from "react";
import { clearNotifications, dismissNotification, getNotifications, getSetups, markAllNotificationsRead, markNotificationRead, onNotification } from "../../data/api";
import type { NotificationAction, NotificationList, PageId, WispNotification } from "../../data/types";
import { notificationTitle } from "../../lib/friends";
import { useApp } from "../../state/AppContext";
import { requestFriendsView } from "../../state/friendsNav";
import { requestSettingsSection } from "../../state/settingsSection";
import { runSocialAction } from "./NotificationCenter";

const EMPTY: NotificationList = { items: [], unread: 0 };

/**
 * The bell's list, kept current from the Rust side, and what its clicks do: go where it happened,
 * accept a request, join a party or server. A new one that should show in the app (its alert rule
 * says "in-app") pops up as a toast too.
 */
export function useNotifications() {
  const { navigate, openHosted, openInstance, notify, getSetup } = useApp();
  const [list, setList] = useState<NotificationList>(EMPTY);

  const reload = useCallback(() => {
    getNotifications().then(setList, () => {});
  }, []);

  /** Goes where a notification points. */
  const go = useCallback(
    (item: WispNotification) => {
      const target = item.target;
      if (!target) return;
      switch (target.to) {
        case "friends":
          navigate("friends");
          break;
        case "requests":
          requestFriendsView({ requests: true });
          navigate("friends");
          break;
        case "conversation":
          requestFriendsView({ conversation: target.conversation });
          navigate("friends");
          break;
        case "hosted-server":
          openHosted(target.serverId);
          break;
        case "instance":
          openInstance(target.instanceId);
          break;
        case "page":
          navigate(target.page as PageId);
          break;
      }
    },
    [navigate, openHosted, openInstance],
  );

  const settle = useCallback((next: Promise<NotificationList>) => next.then(setList, () => {}), []);
  const read = useCallback((id: string) => void settle(markNotificationRead(id)), [settle]);
  const open = useCallback(
    (item: WispNotification) => {
      if (!item.read) read(item.id);
      go(item);
    },
    [go, read],
  );

  const act = useCallback(
    async (item: WispNotification, action: NotificationAction) => {
      try {
        if (action.kind === "join-server") {
          requestFriendsView({ join: { code: action.code, serverId: action.serverId } });
          navigate("friends");
        } else if (action.kind === "get-setup") {
          const setup = (await getSetups()).following.find((one) => one.from === action.code && one.id === action.setupId);
          if (!setup) throw new Error("They don't share that any more.");
          getSetup(setup.from, setup.id, setup.name);
        } else if (action.kind === "open-chat") {
          requestFriendsView({ conversation: action.conversation });
          navigate("friends");
        } else {
          const next = await runSocialAction(action);
          if (action.kind === "join-party") {
            requestFriendsView({ conversation: `party:${action.partyId}` });
            navigate("friends");
          } else if (next === "open-friends") {
            navigate("friends");
          }
        }
        await settle(dismissNotification(item.id));
      } catch (failure: unknown) {
        notify({ tone: "info", title: "Couldn't do that", body: failure instanceof Error ? failure.message : String(failure) });
      }
    },
    [navigate, notify, settle, getSetup],
  );

  useEffect(() => {
    reload();
    return onNotification((event) => {
      setList((current) => (event.notification ? { items: [event.notification, ...current.items.filter((item) => item.id !== event.notification?.id)], unread: event.unread } : { ...current, unread: event.unread }));
      // A change that isn't a new one (read, cleared): the whole list, fresh.
      if (!event.notification) reload();
      const item = event.notification;
      if (item && event.alert === "in-app" && item.category !== "joining") {
        const action = item.actions.find((candidate) => candidate.kind !== "decline-friend");
        notify({
          tone: item.category === "servers" ? "info" : "success",
          title: notificationTitle(item),
          body: item.body ?? undefined,
          action: action ? { label: ACTION_WORDS[action.kind], run: () => void act(item, action) } : item.target ? { label: "Open", run: () => open(item) } : undefined,
        });
      }
    });
  }, [reload, notify, act, open]);

  return {
    list,
    open,
    read,
    readAll: () => void settle(markAllNotificationsRead()),
    dismiss: (id: string) => void settle(dismissNotification(id)),
    clear: () => void settle(clearNotifications()),
    act,
    openSettings: () => {
      requestSettingsSection("notifications");
      navigate("settings");
    },
  };
}

const ACTION_WORDS: Record<NotificationAction["kind"], string> = {
  "accept-friend": "Accept",
  "decline-friend": "Decline",
  "join-party": "Join",
  "join-server": "Join",
  "open-chat": "Reply",
  "get-setup": "Get it",
};

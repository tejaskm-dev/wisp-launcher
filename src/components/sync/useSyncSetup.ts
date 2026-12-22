import { useCallback, useEffect, useRef, useState } from "react";
import { getSyncFolders, getSyncSignIns, pickSyncFolder, planSync, signInSync } from "../../data/api";
import type { CloudFolder, SyncPlan, SyncSignIn } from "../../data/types";
import { turnOnSync, useSyncLive, type SyncTarget } from "../../state/sync";
import { useApp } from "../../state/AppContext";
import { describeSync } from "./describe";

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));

export type PlanView = { state: "looking" } | { state: "ready"; plan: SyncPlan } | { state: "failed"; message: string };

/**
 * Everything it takes to turn sync on, for Home's panel and the sync page: the cloud folders on
 * this computer, the likeliest one chosen, what using it would do, and the one call that does it.
 */
export function useSyncSetup(off: boolean) {
  const { notify, refreshHome } = useApp();
  const [folders, setFolders] = useState<CloudFolder[] | null>(null);
  const [picked, setPicked] = useState<CloudFolder | null>(null);
  const [chosen, setChosen] = useState<string | null>(null);
  const [plans, setPlans] = useState<{ path: string; view: PlanView } | null>(null);
  const [signIns, setSignIns] = useState<SyncSignIn[]>([]);
  /** Goes up to look again. */
  const [look, setLook] = useState(0);
  const failure = useSyncLive((live) => live.startFailure);

  const shown = useRef(true);
  useEffect(() => {
    shown.current = true;
    return () => {
      shown.current = false;
    };
  }, []);

  const all = folders && picked && !folders.some((folder) => folder.path === picked.path) ? [...folders, picked] : folders;
  // The one another computer already syncs through, else the one this computer most likely uses.
  const folder = all?.find((candidate) => candidate.path === chosen) ?? all?.find((candidate) => candidate.existing) ?? all?.[0] ?? null;
  const path = folder?.path ?? null;
  const plan: PlanView = plans && plans.path === path ? plans.view : { state: "looking" };

  useEffect(() => {
    if (!off) return;
    let active = true;
    getSyncFolders().then((found) => active && setFolders(found), () => active && setFolders((current) => current ?? []));
    getSyncSignIns().then((found) => active && setSignIns(found), () => {});
    return () => {
      active = false;
    };
  }, [off, look]);

  useEffect(() => {
    if (!off || path === null) return;
    let active = true;
    const answer = (view: PlanView) => active && setPlans({ path, view });
    planSync(path).then((ready) => answer({ state: "ready", plan: ready }), (reason: unknown) => answer({ state: "failed", message: message(reason) }));
    return () => {
      active = false;
    };
  }, [off, path, look]);

  // A cloud app installed meanwhile, or room made in a full one, shows when you come back to the window.
  const unsettled = folders?.length === 0 || plan.state === "failed" || (plan.state === "ready" && plan.plan.problem !== null);
  useEffect(() => {
    if (!off || !unsettled) return;
    const again = () => setLook((count) => count + 1);
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, [off, unsettled]);

  const start = useCallback(
    async (target: SyncTarget, work?: Parameters<typeof turnOnSync>[1]) => {
      try {
        const overview = await turnOnSync(target, work);
        // Said out loud only when nobody's looking at it here.
        if (!shown.current) notify({ tone: "success", title: `Sync is on with ${target.label}`, body: describeSync(overview, null).line });
      } catch (reason) {
        if (!shown.current) notify({ tone: "info", title: "Couldn't turn sync on", body: message(reason) });
      }
      void refreshHome();
    },
    [notify, refreshHome],
  );

  return {
    folders: all,
    folder,
    plan,
    signIns,
    /** Why the last try with this folder didn't work. */
    failure: failure && (failure.path === "" || path === null || failure.path === path) ? failure.message : null,
    choose: setChosen,
    pick: async () => {
      const picking = await pickSyncFolder().catch(() => null);
      if (!picking) return;
      const label = picking.split(/[\\/]/).filter(Boolean).pop() ?? picking;
      setPicked({ kind: "folder", label, path: picking, existing: null });
      setChosen(picking);
    },
    lookAgain: () => setLook((count) => count + 1),
    turnOn: () => (folder ? start({ path: folder.path, label: folder.label, kind: folder.kind, plan: plan.state === "ready" ? plan.plan : null, from: folder.existing?.devices ?? [] }) : Promise.resolve()),
    signIn: (to: SyncSignIn) => start({ path: "", label: to.label, kind: to.kind, plan: null, from: [] }, () => signInSync(to.kind)),
  };
}

export type SyncSetup = ReturnType<typeof useSyncSetup>;

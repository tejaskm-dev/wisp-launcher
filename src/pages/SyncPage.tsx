import { m } from "motion/react";
import { useCallback, useState } from "react";
import { Attention } from "../components/sync/Attention";
import { isFirstSync, placeOf } from "../components/sync/describe";
import { Following } from "../components/sync/Following";
import { HistoryDialog } from "../components/sync/HistoryDialog";
import { Choices, Computers, Lately, TurnOff } from "../components/sync/Panels";
import { SURFACE } from "../components/sync/parts";
import { HowItWorks, SetupCard } from "../components/sync/Setup";
import { FirstSync, StatusCard } from "../components/sync/StatusCard";
import { useSyncSetup } from "../components/sync/useSyncSetup";
import { Button } from "../components/ui/Button";
import { Dialog } from "../components/ui/Dialog";
import { ErrorState } from "../components/ui/ErrorState";
import { Page } from "../components/ui/Page";
import { PageHeader } from "../components/ui/PageHeader";
import { Loading, Skeleton } from "../components/ui/Skeleton";
import { bringSyncItem, checkSync, openSyncFolder, pickSyncFolder, planSync, removeSyncItem, resolveSync, startSync, stopSync, syncNow } from "../data/api";
import type { SyncCheck, SyncItem, SyncOverview, SyncPrefs } from "../data/types";
import { cn } from "../lib/cn";
import { fadeUp } from "../lib/motion";
import { useApp } from "../state/AppContext";
import { readSync, showOverview, useSyncLive } from "../state/sync";

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));

/**
 * Cloud sync: turning it on, or, once it's on, whether everything is safe, what needs you, what
 * follows you and what sync did. What you choose once comes last, closed.
 */
export function SyncPage() {
  const { settings, updateSettings, notify, now, refreshHome } = useApp();
  const overview = useSyncLive((live) => live.overview);
  const starting = useSyncLive((live) => live.starting);
  const readFailure = useSyncLive((live) => live.readFailure);
  /** The action under way: "sync", "check", "off", "folder", or an item's key. */
  const [working, setWorking] = useState<string | null>(null);
  const [checked, setChecked] = useState<SyncCheck | null>(null);
  const [removing, setRemoving] = useState<SyncItem | null>(null);
  const [history, setHistory] = useState<SyncItem | null>(null);
  const [confirmOff, setConfirmOff] = useState(false);

  const on = overview !== null && overview.folder !== null;
  const setup = useSyncSetup(overview !== null && !on && starting === null);

  const act = useCallback(
    async (label: string, work: () => Promise<SyncOverview>, failureTitle: string) => {
      setWorking(label);
      setChecked(null);
      try {
        showOverview(await work());
        void refreshHome();
      } catch (failure) {
        notify({ tone: "info", title: failureTitle, body: message(failure) });
      } finally {
        setWorking(null);
      }
    },
    [notify, refreshHome],
  );

  const syncAgain = useCallback(() => void act("sync", syncNow, "Couldn't sync"), [act]);
  const bring = useCallback((item: SyncItem) => void act(item.key, () => bringSyncItem(item.key), item.state.kind === "removed" ? `Couldn't sync ${item.name} again` : `Couldn't bring ${item.name} here`), [act]);
  const openFolder = () => void openSyncFolder().catch((failure: unknown) => notify({ tone: "info", title: "Couldn't open the folder", body: message(failure) }));

  /** The folder moved: the same turning on, looked at first so it can't make things worse. */
  const pickAgain = async () => {
    const path = await pickSyncFolder().catch(() => null);
    if (!path) return;
    await act(
      "folder",
      async () => {
        const plan = await planSync(path);
        if (plan.problem) throw new Error(plan.problem);
        return startSync(path);
      },
      "Couldn't use that folder",
    );
  };

  const check = async () => {
    setWorking("check");
    setChecked(null);
    try {
      setChecked(await checkSync());
    } catch (failure) {
      notify({ tone: "info", title: "Couldn't check everything", body: message(failure) });
    } finally {
      setWorking(null);
    }
  };

  const restored = (next: SyncOverview, title: string, body: string) => {
    showOverview(next);
    void refreshHome();
    notify({ tone: "success", title, body });
  };

  const choices = <Choices settings={settings} onChange={(patch: Partial<SyncPrefs>) => updateSettings((current) => ({ sync: { ...current.sync, ...patch } }))} />;
  const setting = starting ?? (on && isFirstSync(overview) ? { label: placeOf(overview.folder), plan: null, from: [] } : null);

  return (
    <Page className="@container max-w-[1360px]">
      <PageHeader title="Cloud sync" subtitle="Play on any computer and pick up where you left off. Everything stays in your own cloud storage, never on Wisp's servers." />

      <m.div variants={fadeUp} className={cn("grid items-start gap-5", "@5xl:grid-cols-[minmax(0,1fr)_330px]")}>
        <div className="@container flex min-w-0 flex-col gap-5">
          {setting ? (
            <>
              <FirstSync label={setting.label} plan={setting.plan} from={setting.from} />
              {choices}
            </>
          ) : overview === null ? (
            readFailure ? (
              <ErrorState title="Couldn't read where sync stands" body={readFailure} onRetry={readSync} />
            ) : (
              <section className={SURFACE}>
                <Loading label="Loading sync" className="flex flex-col gap-3">
                  <Skeleton className="h-6 w-56 rounded-full" />
                  <Skeleton className="h-3.5 w-80 max-w-full rounded-full" />
                  <Skeleton className="mt-3 h-28 w-full rounded-[18px]" />
                </Loading>
              </section>
            )
          ) : on ? (
            <>
              <StatusCard overview={overview} now={now} working={working} checked={checked} onSyncNow={syncAgain} onOpenFolder={openFolder} onPickFolder={() => void pickAgain()} onCheck={() => void check()} />
              <Attention overview={overview} now={now} working={working} onResolve={(item, resolution) => void act(item.key, () => resolveSync(item.key, resolution), `Couldn't settle ${item.name}`)} onRetry={syncAgain} />
              <Following overview={overview} now={now} working={working} onHistory={setHistory} onBring={bring} onRemove={setRemoving} />
              <Lately log={overview.log ?? []} now={now} />
              {choices}
            </>
          ) : (
            <>
              <SetupCard setup={setup} />
              {choices}
            </>
          )}
        </div>

        <div className={cn("grid min-w-0 items-start gap-5", on && "@2xl:grid-cols-2 @5xl:grid-cols-1")}>
          {on ? (
            <>
              <Computers overview={overview} now={now} />
              <TurnOff disabled={working !== null || starting !== null} onAsk={() => setConfirmOff(true)} />
            </>
          ) : (
            overview !== null && <HowItWorks />
          )}
        </div>
      </m.div>

      <HistoryDialog item={history} place={placeOf(overview?.folder)} now={now} onClose={() => setHistory(null)} onRestored={restored} />

      <Dialog
        open={confirmOff}
        onClose={() => setConfirmOff(false)}
        title="Turn off sync on this computer?"
        description={`Worlds you play here will stop going to ${placeOf(overview?.folder)}. Your other computers keep syncing.`}
        footer={
          <>
            <Button variant="secondary" onClick={() => setConfirmOff(false)}>
              Keep syncing
            </Button>
            <Button
              onClick={() => {
                setConfirmOff(false);
                void act("off", stopSync, "Couldn't turn sync off");
              }}
            >
              Turn off
            </Button>
          </>
        }
      >
        <p className="text-sm leading-relaxed text-cream-300">You can turn it back on any time with the same folder. Wisp carries on where it left off.</p>
      </Dialog>

      <Dialog
        open={removing !== null}
        onClose={() => setRemoving(null)}
        title={`Take ${removing?.name ?? "this world"} out of the cloud?`}
        description="Every computer keeps the copy it has. They just stop syncing it."
        footer={
          <>
            <Button variant="secondary" onClick={() => setRemoving(null)}>
              Keep it synced
            </Button>
            <Button
              onClick={() => {
                const item = removing;
                setRemoving(null);
                if (item) void act(item.key, () => removeSyncItem(item.key), `Couldn't take ${item.name} out`);
              }}
            >
              Take it out
            </Button>
          </>
        }
      >
        <p className="text-sm leading-relaxed text-cream-300">Its older versions in the cloud are cleared out after a while. The restore points on each computer stay.</p>
      </Dialog>
    </Page>
  );
}

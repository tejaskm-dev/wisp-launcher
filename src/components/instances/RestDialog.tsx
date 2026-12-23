import { LoaderCircle, Moon } from "lucide-react";
import { useState } from "react";
import { restInstance, wakeInstance } from "../../data/api";
import type { Instance } from "../../data/types";
import { formatBytes } from "../../lib/format";
import { useApp } from "../../state/AppContext";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));

/** Asks before resting an instance, then puts its downloadable mods and packs away. */
export function RestDialog({ instance, size, onClose, onRested }: { instance: Instance | null; /** How much its mods and packs take, when known. */ size?: number; onClose: () => void; onRested?: () => void }) {
  const { notify, refreshHome } = useApp();
  const [busy, setBusy] = useState(false);
  // The name stays while the dialog closes.
  const [shown, setShown] = useState(instance);
  if (instance && instance !== shown) setShown(instance);

  const rest = async () => {
    if (!instance) return;
    setBusy(true);
    try {
      const rested = await restInstance(instance.id);
      await refreshHome();
      const kept = rested.kept.length > 0 ? ` ${rested.kept.length === 1 ? `${rested.kept[0]} stayed` : `${rested.kept.length} files stayed`}, since Modrinth doesn't have ${rested.kept.length === 1 ? "it" : "them"}.` : "";
      notify({ tone: "success", title: `${instance.name} is resting`, body: `${formatBytes(rested.freed)} freed. Press Play and its mods come back.${kept}` });
      onRested?.();
      onClose();
    } catch (failure) {
      notify({ tone: "info", title: `Couldn't rest ${instance.name}`, body: message(failure) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={instance !== null}
      onClose={onClose}
      title={`Rest ${shown?.name ?? "it"}?`}
      description="For one you're not playing right now but want to keep."
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            Not now
          </Button>
          <Button icon={busy ? LoaderCircle : Moon} disabled={busy} onClick={() => void rest()}>
            {busy ? "Putting them away…" : size ? `Free ${formatBytes(size)}` : "Rest it"}
          </Button>
        </>
      }
    >
      <ul className="flex flex-col gap-2.5 text-sm leading-relaxed text-cream-300">
        <li>
          <b className="text-cream">Makes room:</b> its mods, resource packs and shaders.
        </li>
        <li>
          <b className="text-cream">Stays:</b> its worlds, settings, configs and screenshots, and anything Modrinth doesn't have.
        </li>
        <li>
          <b className="text-cream">Comes back:</b> press Play, and the same files download again first. That needs the internet.
        </li>
      </ul>
    </Dialog>
  );
}

/** Brings a resting instance's files back without playing it. */
export function useWake() {
  const { notify, refreshHome } = useApp();
  const [waking, setWaking] = useState(false);
  const wake = async (instance: Instance) => {
    setWaking(true);
    try {
      await wakeInstance(instance.id);
      await refreshHome();
      notify({ tone: "success", title: `${instance.name} is back`, body: "Its mods and packs are where they were." });
    } catch (failure) {
      notify({ tone: "info", title: `Couldn't bring ${instance.name} back`, body: message(failure) });
    } finally {
      setWaking(false);
    }
  };
  return { waking, wake };
}

import { useCallback } from "react";
import { moveInstance } from "../../data/api";
import type { Instance, Loader } from "../../data/types";
import { instanceLabel } from "../../lib/format";
import { useApp } from "../../state/AppContext";
import { listNames, message } from "./shared";

/** Moves an instance to another Minecraft version or loader and says what became of its mods. Resolves to whether it worked. */
export function useMove(instance: Instance): (gameVersion: string, loader: Loader) => Promise<boolean> {
  const { notify, refreshHome } = useApp();
  return useCallback(
    async (gameVersion, loader) => {
      try {
        const { instance: now, moved, restorePoints } = await moveInstance(instance.id, gameVersion, loader, null);
        await refreshHome();
        notify({
          tone: moved.failed.length > 0 ? "info" : "success",
          title: `${instance.name} runs ${instanceLabel(now)} now`,
          body: [
            moved.updated.length > 0 ? `${moved.updated.length === 1 ? "1 mod" : `${moved.updated.length} mods`} moved to their builds for it.` : "",
            moved.turnedOn.length > 0 ? `Back on: ${listNames(moved.turnedOn)}.` : "",
            moved.turnedOff.length > 0 ? `Off until ${moved.turnedOff.length === 1 ? "it has" : "they have"} a build: ${listNames(moved.turnedOff)}.` : "",
            moved.failed.length > 0 ? `Couldn't move ${listNames(moved.failed.map(([name]) => name))}.` : "",
            restorePoints > 0 ? "Every world got a restore point first." : "",
          ]
            .filter(Boolean)
            .join(" "),
          lifetimeMs: 14_000,
        });
        return true;
      } catch (failure) {
        notify({ tone: "info", title: "Couldn't move it", body: message(failure) });
        return false;
      }
    },
    [instance.id, instance.name, notify, refreshHome],
  );
}

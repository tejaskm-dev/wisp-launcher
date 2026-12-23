import { useEffect, useState } from "react";
import { getFence, letFenceLink, setFence } from "../../data/api";
import type { FenceView } from "../../data/types";
import { useApp } from "../../state/AppContext";
import { Button } from "../ui/Button";
import { Toggle } from "../ui/Toggle";
import { message } from "./shared";

/** Keeps a pack's mods (or a server's mods and plugins) away from the player's files. Nothing to
 * show on computers that can't. */
export function FenceSwitch({ whose, id }: { whose: "instance" | "server"; id: string }) {
  const { notify } = useApp();
  const [fence, setSeen] = useState<FenceView | null>(null);
  const [changed, setChanged] = useState(false);
  useEffect(() => {
    let active = true;
    getFence(whose, id).then(
      (found) => active && setSeen(found),
      () => undefined,
    );
    return () => {
      active = false;
    };
  }, [whose, id]);
  if (!fence?.works) return null;

  const next = changed ? " Applies from the next start." : "";
  const change = (work: Promise<FenceView>) => void work.then(setSeen, (failure: unknown) => notify({ tone: "info", title: "Couldn't change that", body: message(failure) }));
  return (
    <div>
      <Toggle
        label={whose === "server" ? "Keep mods and plugins away from your files" : "Keep mods away from your files"}
        description={
          fence.on
            ? `They get ${whose === "server" ? "the server's" : "this instance's"} folder and the internet, not your documents, saved passwords or other apps.${whose === "server" ? "" : " A bad mod could still act as you in the game."}${next}`
            : `Every mod in it can read anything you can.${next}`
        }
        checked={fence.on}
        onChange={(on) => {
          setChanged(true);
          change(setFence(whose, id, on));
        }}
      />
      {fence.on &&
        fence.links.map((folder) => (
          <div key={folder} className="ui-well mb-3 flex items-center gap-3 rounded-xl bg-ink-900/60 p-3">
            <p className="min-w-0 flex-1 text-xs leading-relaxed text-cream-300">
              Something in its folder leads to <span className="font-mono [overflow-wrap:anywhere]">{folder}</span>, which it can't use. Let it if you put that there.
            </p>
            <Button variant="secondary" className="h-8 shrink-0 px-3.5 text-xs" onClick={() => change(letFenceLink(whose, id, folder))}>
              Let it
            </Button>
          </div>
        ))}
    </div>
  );
}

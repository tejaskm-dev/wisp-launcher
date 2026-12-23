import { ChevronDown } from "lucide-react";
import { useEffect, useState } from "react";
import { getNextVersion } from "../../data/api";
import type { Instance, Readiness } from "../../data/types";
import { cn } from "../../lib/cn";
import { loaderName } from "../../lib/format";
import { Button } from "../ui/Button";
import { VersionTag } from "../instances/VersionTag";
import { Reveal, listNames } from "./shared";
import { useMove } from "./useMove";

/**
 * How many of an instance's mods have a build for the newest Minecraft: one line that opens to
 * the ones still missing and the button that moves it. Shows nothing when it's on the newest.
 */
export function NextVersion({ instance, locked, onMoved }: { instance: Instance; locked: boolean; onMoved: () => void }) {
  const [readiness, setReadiness] = useState<Readiness | null>(null);
  const [open, setOpen] = useState(false);
  const [moving, setMoving] = useState(false);
  const move = useMove(instance);

  useEffect(() => {
    let live = true;
    getNextVersion(instance.id).then(
      (found) => live && setReadiness(found),
      () => live && setReadiness(null),
    );
    return () => {
      live = false;
    };
  }, [instance.id, instance.gameVersion, instance.loader, instance.resting]);

  if (!readiness) return null;
  const { gameVersion, loaderReady, ready, total, without, unknown } = readiness;
  const all = loaderReady && ready === total;
  const go = async () => {
    setMoving(true);
    if (await move(gameVersion, instance.loader)) onMoved();
    setMoving(false);
  };

  return (
    <div className={cn("rounded-[20px] border transition-colors", all ? "border-moss/30 bg-moss/[0.07]" : "border-cream/10 bg-cream/[0.03]")}>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex w-full items-center gap-4 rounded-[inherit] px-4 py-3 text-left">
        <span className="min-w-0 flex-1 text-[13px] font-bold sm:flex-none">
          {all ? (total === 1 ? "Your mod has" : `All ${total} mods have`) : `${ready} of ${total} mods have`} a build for <VersionTag version={gameVersion} />
        </span>
        <span aria-hidden="true" className="hidden h-1.5 min-w-0 flex-1 overflow-hidden rounded-full bg-cream/10 sm:block">
          <span className={cn("block h-full rounded-full", all ? "bg-moss" : "bg-cream/55")} style={{ width: `${(ready / total) * 100}%` }} />
        </span>
        <ChevronDown size={16} aria-hidden="true" className={cn("shrink-0 text-mute transition-transform duration-200", open && "rotate-180")} />
      </button>
      <Reveal open={open}>
        <div className="flex flex-wrap items-end gap-x-6 gap-y-3 px-4 pb-4">
          <div className="flex min-w-[240px] flex-1 flex-col gap-1.5 text-xs leading-relaxed text-mute">
            {without.length > 0 && (
              <p>
                <span className="font-bold text-cream-300">No build yet:</span> {listNames(without, 8)}.
              </p>
            )}
            {unknown.length > 0 && (
              <p>
                <span className="font-bold text-cream-300">Not on Modrinth, so check yourself:</span> {listNames(unknown, 5)}.
              </p>
            )}
            <p>
              {!loaderReady
                ? `${loaderName(instance.loader)} itself isn't out for ${gameVersion} yet. Wisp keeps looking and tells you when everything is.`
                : all
                  ? "A build doesn't promise it's free of bugs. Your worlds get a restore point before the move."
                  : "Wisp keeps looking and tells you when they all have one. If you move now, the ones without are turned off and come back on by themselves when theirs is out."}
            </p>
          </div>
          {loaderReady && (
            <Button variant={all ? "primary" : "secondary"} disabled={locked || moving} onClick={() => void go()} className="h-10 px-4 text-[13px]">
              {moving ? "Moving…" : all ? `Move to ${gameVersion}` : "Move now anyway"}
            </Button>
          )}
        </div>
      </Reveal>
    </div>
  );
}

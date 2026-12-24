import { AnimatePresence, m } from "motion/react";
import { useState } from "react";
import type { NativeView } from "../../data/types";
import { cn } from "../../lib/cn";
import { useApp } from "../../state/AppContext";
import { LANDINGS, useSceneCue } from "./sceneCues";

const FILES = import.meta.glob<string>("../../assets/native/views/*.webp", { eager: true, import: "default" });
const file = (name: string) => FILES[`../../assets/native/views/${name}.webp`];

/** Native's world pictures, in the order the picker shows them. */
export const NATIVE_VIEWS: { value: NativeView; label: string }[] = [
  { value: "river", label: "Blossom river" },
  { value: "birch", label: "Birch marsh" },
  { value: "mesa", label: "Moonlit mesa" },
  { value: "snow", label: "Frozen lake" },
  { value: "coast", label: "Coral coast" },
];
export const nativeView = (view: NativeView) => ({ full: file(view), blur: file(`${view}-blur`), thumb: file(`${view}-thumb`) });

/**
 * Native's window: a wide world picture that drifts slowly side to side behind Home, and behind every
 * other page the same view, small and blurred under a shade so the pages read. The drift is a CSS
 * animation on one image, paused while Wisp is in the background.
 */
export function NativeWorld({ onHome }: { onHome: boolean }) {
  const { settings } = useApp();
  const view = nativeView(settings?.nativeView ?? "river");
  // The welcome walks through the world, a stretch for each part; its drift carries on from the far end.
  const climb = useSceneCue((cues) => cues.climb);
  const walking = climb >= 0;
  const [walked, setWalked] = useState(false);
  if (walking && !walked) setWalked(true);
  const along = Math.min(1, Math.max(0, climb) / LANDINGS);
  return (
    <div aria-hidden="true" className="pointer-events-none absolute inset-0 overflow-hidden bg-ink-950">
      <AnimatePresence initial={false}>
        <m.img
          key={view.full}
          src={view.full}
          alt=""
          draggable={false}
          initial={{ opacity: 0 }}
          animate={{ opacity: onHome ? 1 : 0 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.7 }}
          className={cn("native-drift absolute inset-y-0 left-0 h-full w-auto max-w-none", walking && "native-walk")}
          style={walking ? { translate: `calc((100vw - 100%) * ${along}) 0` } : walked ? { animationDelay: "-80s" } : undefined}
        />
      </AnimatePresence>
      <m.img
        src={view.blur}
        alt=""
        draggable={false}
        initial={false}
        animate={{ opacity: onHome ? 0 : 1 }}
        transition={{ duration: 0.5 }}
        className="absolute inset-0 size-full scale-105 object-cover"
      />
      <div className="native-shade absolute inset-0" data-home={onHome ? "" : undefined} />
    </div>
  );
}

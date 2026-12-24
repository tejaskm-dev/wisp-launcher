import { AnimatePresence } from "motion/react";
import { useRef, type ReactNode, type RefObject } from "react";
import type { SyncStatus } from "../../data/types";
import { useLook } from "../../lib/look";
import { useLookArt } from "./art";
import { Banner } from "./Banner";
import { BlockColumn } from "./BlockColumn";
import { NativeWorld } from "./NativeWorld";
import { PaperStrip } from "./PaperStrip";
import { ModernTopBar } from "./ModernTopBar";
import { Scene, type Entrance } from "./Scene";

interface ModernFrameProps {
  entrance: Entrance;
  onHome: boolean;
  /** The welcome is on: only the scene shows, and the navigation and page arrive in it at the end. */
  welcome: boolean;
  mainRef: RefObject<HTMLElement | null>;
  sync: SyncStatus | null;
  onOpenSync: () => void;
  query: string;
  onQueryChange: (query: string) => void;
  children: ReactNode;
}

/**
 * The Modern look's window: the living scene behind Home, the hanging banner on the left, and the
 * page beside it under a light top bar. Other pages sit on plain ink, so they read as they always have.
 */
export function ModernFrame({ entrance, onHome, welcome, mainRef, sync, onOpenSync, query, onQueryChange, children }: ModernFrameProps) {
  const look = useLook();
  const art = useLookArt();
  // The scene the welcome played in stays exactly as it is when Home arrives: no entrance of its own.
  const welcomed = useRef(false);
  if (welcome) welcomed.current = true;
  const sceneEntrance = welcomed.current && !welcome ? null : entrance;
  return (
    <div className="relative h-full overflow-hidden bg-ink-900">
      {look === "native" ? (
        // Native: a world picture, drifting behind Home and blurred behind the other pages.
        <NativeWorld onHome={onHome} />
      ) : (
        <>
          {/* Behind the other pages: the scene, blurred and dimmed, so their surfaces sit in its warm light. */}
          <div aria-hidden="true" className="pointer-events-none absolute inset-0">
            <img src={art.backdrop} alt="" draggable={false} className="absolute inset-0 size-full object-cover object-[38%_30%]" />
            <div className="frame-shade absolute inset-0 bg-[linear-gradient(to_bottom,rgb(14_12_10/0.5),rgb(14_12_10/0.84)_42%,rgb(12_10_9/0.93)),radial-gradient(ellipse_at_50%_0%,transparent_40%,rgb(8_7_6/0.5))]" />
          </div>
          <AnimatePresence>{onHome && <Scene key="scene" entrance={sceneEntrance} />}</AnimatePresence>
        </>
      )}
      {!welcome && (
      <div className="relative z-10 flex h-full">
        {look === "azure" ? <PaperStrip entrance={entrance} /> : look === "native" ? <BlockColumn entrance={entrance} /> : <Banner entrance={entrance} />}
        <main ref={mainRef} className="relative min-w-0 flex-1 overflow-y-auto overflow-x-hidden">
          <ModernTopBar sync={sync} onOpenSync={onOpenSync} query={query} onQueryChange={onQueryChange} onHome={onHome} />
          {children}
        </main>
      </div>
      )}
    </div>
  );
}

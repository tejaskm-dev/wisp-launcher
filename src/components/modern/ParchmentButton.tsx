import { LoaderCircle, Play, RotateCw, type LucideIcon } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import type { CSSProperties, ReactNode } from "react";
import azurePaper from "../../assets/azure/kit/paper.webp";
import azureFlame from "../../assets/azure/kit/flame-on.webp";
import azureRibbon from "../../assets/azure/kit/ribbon.webp";
import { cn } from "../../lib/cn";
import { useLook } from "../../lib/look";
import type { LaunchView } from "../launch/describe";
import { MODERN_ART } from "./art";
import { setSceneCues } from "./sceneCues";
import "./modern.css";

interface ParchmentButtonProps {
  children: ReactNode;
  icon?: ReactNode;
  onClick: () => void;
  ariaLabel?: string;
  disabled?: boolean;
  /** 0 to 1: a thin ink line fills along the bottom of the paper. */
  progress?: number | null;
  /** The main Play: the ghost looks over when it's pointed at and hops when it's pressed. */
  cueGhost?: boolean;
  size?: "lg" | "md";
  className?: string;
}

/** The Modern look's main button: aged parchment with pixel-chipped corners and a tuft of moss. */
export function ParchmentButton({ children, icon, onClick, ariaLabel, disabled = false, progress = null, cueGhost = false, size = "lg", className }: ParchmentButtonProps) {
  // Azure tears its paper from moon-white stock, with an indigo ribbon trailing off the end.
  const azure = useLook() === "azure";
  return (
    <m.button
      type="button"
      aria-label={ariaLabel}
      aria-disabled={disabled}
      onClick={() => {
        if (disabled) return;
        if (cueGhost) setSceneCues((cues) => ({ hops: cues.hops + 1 }));
        onClick();
      }}
      onPointerEnter={cueGhost ? () => setSceneCues({ lookAtPlay: true }) : undefined}
      onPointerLeave={cueGhost ? () => setSceneCues({ lookAtPlay: false }) : undefined}
      whileHover={disabled ? undefined : { y: -2 }}
      whileTap={disabled ? undefined : { y: 1, scale: 0.975 }}
      transition={{ type: "spring", stiffness: 520, damping: 30 }}
      className={cn(
        "parchment-play group relative isolate flex items-center justify-center text-ink-900 outline-none focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-cream/70",
        size === "lg" ? "h-[clamp(74px,11vh,92px)] min-w-[clamp(280px,26vw,380px)] px-10" : "h-[62px] min-w-[220px] px-7",
        disabled && "cursor-default",
        className,
      )}
      style={{ "--parchment-play": `url(${azure ? azurePaper : MODERN_ART.play})` } as CSSProperties}
    >
      {/* Warm light that rises under the paper when you point at it. */}
      <span
        aria-hidden="true"
        className="pointer-events-none absolute -inset-x-8 -bottom-10 top-1/3 -z-10 rounded-full bg-[radial-gradient(closest-side,rgb(255_186_104/0.38),rgb(255_186_104/0))] opacity-30 transition-opacity duration-500 group-hover:opacity-100"
      />
      {azure && size === "lg" && (
        <span aria-hidden="true" className="torn-ribbon pointer-events-none absolute -right-[clamp(60px,7.4vh,86px)] top-[44%] -z-10 w-[clamp(80px,10vh,112px)]">
          <img src={azureRibbon} alt="" draggable={false} className="block w-full" />
          <img src={azureFlame} alt="" draggable={false} className="torn-flame absolute -right-[10%] -top-[70%] w-[26%]" />
        </span>
      )}
      {!azure && size === "lg" && (
        <img
          src={MODERN_ART.moss}
          alt=""
          draggable={false}
          aria-hidden="true"
          className="parchment-moss pointer-events-none absolute -right-[4px] -top-[30%] w-[clamp(54px,7.4vh,74px)]"
        />
      )}
      <span className={cn("relative flex items-center", size === "lg" ? "gap-4" : "gap-3")}>
        {icon}
        <span className={cn("font-pixel font-semibold leading-none tracking-[0.02em]", size === "lg" ? "text-[clamp(34px,min(4.9vh,3.2vw),46px)]" : "text-[27px]")}>{children}</span>
      </span>
      <AnimatePresence>
        {progress !== null && (
          <m.span
            aria-hidden="true"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="pointer-events-none absolute inset-x-[9%] bottom-[16%] h-[3px] overflow-hidden rounded-full bg-ink-900/12"
          >
            <m.span className="block h-full origin-left rounded-full bg-ink-900/70" initial={false} animate={{ scaleX: progress }} transition={{ ease: "linear", duration: 0.2 }} />
          </m.span>
        )}
      </AnimatePresence>
    </m.button>
  );
}

/** Play, as parchment: shows the launch inside the paper, then "Playing" with a way to stop. */
export function ParchmentPlay({ view, name, onPlay, onStop }: { view: LaunchView; name: string; onPlay: () => void; onStop: () => void }) {
  const busy = view.kind === "busy";
  const running = view.kind === "running";
  const iconFor: Record<LaunchView["kind"], ReactNode> = {
    idle: <Play size={30} fill="currentColor" strokeWidth={0} className="-mr-1" aria-hidden="true" />,
    busy: <LoaderCircle size={26} className="animate-spin" aria-hidden="true" />,
    running: (
      <span className="relative flex size-3" aria-hidden="true">
        <span className="absolute inset-0 animate-ping-soft rounded-full bg-moss" />
        <span className="relative size-3 rounded-full bg-moss" />
      </span>
    ),
    problem: <RotateCw size={26} aria-hidden="true" />,
  };
  return (
    <ParchmentButton
      cueGhost
      icon={iconFor[view.kind]}
      onClick={running ? onStop : onPlay}
      disabled={busy}
      progress={busy ? view.progress : null}
      ariaLabel={running ? `Stop ${name}` : busy ? `${name}: ${view.label}` : `Play ${name}`}
    >
      {view.kind === "idle" ? (
        "Play"
      ) : running ? (
        <span className="flex items-center gap-3">
          Playing
          <span className="rounded-full bg-ink-900/10 px-2.5 py-1 font-sans text-[13px] font-bold tracking-normal transition-colors group-hover:bg-ink-900 group-hover:text-cream">Stop</span>
        </span>
      ) : (
        <span className="text-[0.62em] tabular-nums">{view.label}</span>
      )}
    </ParchmentButton>
  );
}

export type ParchmentIcon = LucideIcon;

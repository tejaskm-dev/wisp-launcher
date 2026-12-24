import { AnimatePresence, m } from "motion/react";
import { Suspense, lazy, useEffect, useId, useRef, useState, type CSSProperties, type ReactNode } from "react";
import classicArt from "../../assets/art/hero-moon-shrine.jpg";
import type { Look } from "../../data/types";
import { cn } from "../../lib/cn";
import { useLook, useModern } from "../../lib/look";
import { blendLook, switchLook } from "../../lib/lookSwitch";
import { easeOutExpo } from "../../lib/motion";
import { useApp } from "../../state/AppContext";
import { AgreeLine } from "../legal/LegalText";
import { Ghost } from "../brand/Ghost";
import { WORDMARK_LETTERS } from "../brand/Logo";
import { Sparkle } from "../brand/Sparkle";
import { Embers } from "../hero/Embers";
import { useLookArt } from "../modern/art";
import { LANDINGS, setSceneCues } from "../modern/sceneCues";
import { LookPicker } from "../settings/LookPicker";
import { MaterialPicker, ViewPicker } from "../settings/NativePickers";
import { Button } from "../ui/Button";
import { StuffStep, TogetherStep } from "./steps";
import "./welcome.css";

const PlayerStep = lazy(() => import("./PlayerStep").then((module) => ({ default: module.PlayerStep })));

/** What each part is about, in order: its lantern's name. */
const PARTS = ["Your look", "Your player", "Your stuff", "Playing together"];
/** How long "You're home" stays before Home arrives. */
const HOME_MS = 2300;

export interface StepProps {
  next: () => void;
}

/**
 * The first time Wisp opens: a few steps up to the shrine, in the look's own scene, which is still
 * there when Home arrives in it. Each look makes the trip its own way. Wisp and Azure climb: a scroll
 * rolls up and down between parts, the ghost goes up a landing and lanterns light. Native walks through
 * its world, a block panel at its feet. Classic stays with its painting, which lands in Home's card.
 *
 * Nothing here is needed: every part can be skipped, and all of it is in Settings later.
 */
export function Welcome({ ready, onDone, onSkip }: { /** The startup has cleared, so the words may arrive. */ ready: boolean; onDone: () => void; onSkip: () => void }) {
  const look = useLook();
  const [step, setStep] = useState(0);
  const doneRef = useRef(onDone);
  doneRef.current = onDone;

  useEffect(() => {
    setSceneCues((cues) => ({ climb: step, hops: step > 0 ? cues.hops + 1 : cues.hops }));
  }, [step]);
  useEffect(() => () => setSceneCues({ climb: -1 }), []);

  // The end. Classic has its own (the logo, then the painting settles into Home).
  const home = step === LANDINGS;
  useEffect(() => {
    if (!home) return;
    if (look === "classic") {
      doneRef.current();
      return;
    }
    const finish = () => doneRef.current();
    const timer = window.setTimeout(finish, HOME_MS);
    window.addEventListener("keydown", finish);
    window.addEventListener("pointerdown", finish);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("keydown", finish);
      window.removeEventListener("pointerdown", finish);
    };
  }, [home, look]);

  const next = () => setStep((current) => Math.min(LANDINGS, current + 1));
  return (
    <m.main className="welcome" data-place={look} exit={{ opacity: 0, transition: { duration: 0.4 } }}>
      <div data-tauri-drag-region className="absolute inset-x-0 top-0 h-12" />
      {look === "classic" && <Painting step={step} />}
      <AnimatePresence mode="wait">
        {step === 0 ? (
          <Hello key="hello" ready={ready} onStart={next} onSkip={onSkip} />
        ) : home ? (
          look !== "classic" && <Home key="home" />
        ) : (
          <Panel key="panel" step={step} onStep={setStep}>
            {step === 1 && <LookStep next={next} />}
            {step === 2 && (
              <Suspense fallback={<div className="h-[380px]" />}>
                <PlayerStep next={next} />
              </Suspense>
            )}
            {step === 3 && <StuffStep next={next} />}
            {step === 4 && <TogetherStep next={next} />}
          </Panel>
        )}
      </AnimatePresence>
    </m.main>
  );
}

/** Classic's painting, filling the window: it comes a little closer with each part. */
function Painting({ step }: { step: number }) {
  return (
    <div aria-hidden="true" className="absolute inset-0 -z-10 overflow-hidden bg-ink-950">
      <m.img
        src={classicArt}
        alt=""
        draggable={false}
        className="absolute inset-0 size-full object-cover object-[62%_42%]"
        initial={{ scale: 1.02 }}
        animate={{ scale: 1.02 + step * 0.03 }}
        transition={{ duration: 1.8, ease: easeOutExpo }}
      />
      <div className="absolute inset-0 bg-[linear-gradient(to_right,rgb(10_9_8/0.86),rgb(10_9_8/0.4)_52%,transparent_80%),linear-gradient(to_top,rgb(10_9_8/0.7),transparent_40%)]" />
      <Embers />
    </div>
  );
}

function Wordmark({ width }: { width: number }) {
  const look = useLook();
  const art = useLookArt();
  if (look === "classic") {
    return (
      <span className="flex items-center gap-4">
        <Ghost size={92} />
        <span className="font-display text-[88px] font-extrabold leading-none tracking-[-0.03em]">{WORDMARK_LETTERS.join("")}</span>
      </span>
    );
  }
  // The startup's wordmark flies here and dissolves into this one.
  return <img data-wordmark-landing src={art.wordmark} alt="Wisp" draggable={false} style={{ width, height: width / art.wordmarkRatio }} />;
}

const line = (delay: number) => ({ initial: { opacity: 0, y: 14 }, animate: { opacity: 1, y: 0, transition: { duration: 0.7, delay, ease: easeOutExpo } } });

function Hello({ ready, onStart, onSkip }: { ready: boolean; onStart: () => void; onSkip: () => void }) {
  return (
    <m.section className="welcome-words" exit={{ opacity: 0, y: -10, transition: { duration: 0.22 } }}>
      <h1>
        <Wordmark width={320} />
      </h1>
      {ready && (
        <>
          <m.p {...line(0.05)} className="welcome-lead font-display">
            Let's make this place yours.
          </m.p>
          <m.p {...line(0.15)} className="welcome-text">
            Pick a look, dress your player and bring your worlds along. It takes a minute, and you can skip any of it.
          </m.p>
          <m.div {...line(0.28)} className="mt-2 flex flex-wrap items-center gap-3">
            <Button size="lg" autoFocus onClick={onStart}>
              Let's go
            </Button>
            <Button size="lg" variant="secondary" onClick={onSkip}>
              Look around first
            </Button>
          </m.div>
          <m.div {...line(0.4)}>
            <AgreeLine to="start" className="mt-1" />
          </m.div>
        </>
      )}
    </m.section>
  );
}

/** Through the gate. Home's own page takes the place of these words a moment later. */
function Home() {
  const { home } = useApp();
  const name = home?.account?.name;
  return (
    <m.section className="welcome-words" role="status" exit={{ opacity: 0, transition: { duration: 0.3 } }}>
      <m.p {...line(0.35)} className="welcome-lead font-display">
        {name ? `You're home, ${name}.` : "You're home."}
      </m.p>
    </m.section>
  );
}

const ROLL = { duration: 0.24, ease: [0.5, 0, 0.75, 0.4] as [number, number, number, number] };
const UNROLL = { duration: 0.6, ease: easeOutExpo };

/**
 * What a part's words and choices sit on: a hanging scroll in Wisp and Azure, a block panel in
 * Native, a card in Classic. It stays up from part to part; only what's on it changes.
 */
function Panel({ step, onStep, children }: { step: number; onStep: (step: number) => void; children: ReactNode }) {
  const look = useLook();
  const scroll = look === "modern" || look === "azure";
  const body = (
    <>
      <Lights step={step} onStep={onStep} />
      {children}
    </>
  );
  if (!scroll) {
    return (
      <m.div className="welcome-panel" initial={{ opacity: 0, y: 40 }} animate={{ opacity: 1, y: 0, transition: { duration: 0.55, ease: easeOutExpo } }} exit={{ opacity: 0, y: 30, transition: { duration: 0.25 } }}>
        <AnimatePresence mode="wait" initial={false}>
          <m.div
            key={step}
            className={cn("ui-dialog welcome-sheet", look === "classic" && "rounded-[26px] border border-cream/8 bg-ink-850/92")}
            initial={look === "native" ? { opacity: 0, y: 26 } : { opacity: 0, x: 30 }}
            animate={{ opacity: 1, x: 0, y: 0, transition: { duration: 0.42, ease: easeOutExpo } }}
            exit={look === "native" ? { opacity: 0, y: 18, transition: { duration: 0.16 } } : { opacity: 0, x: -24, transition: { duration: 0.16 } }}
          >
            {body}
          </m.div>
        </AnimatePresence>
      </m.div>
    );
  }
  return (
    <m.div className="welcome-panel" initial={{ opacity: 0, y: -14 }} animate={{ opacity: 1, y: 0, transition: { duration: 0.35, ease: easeOutExpo } }} exit={{ opacity: 0, y: -14, transition: { duration: 0.25 } }}>
      <span aria-hidden="true" className="ui-rod-top" />
      <span aria-hidden="true" className="ui-rod-pin" />
      <AnimatePresence mode="wait">
        <m.div key={step} className="relative" initial="up" animate="down" exit="up">
          <m.div
            className="ui-dialog welcome-sheet"
            variants={{ up: { clipPath: "inset(0% -3% 100% -3%)", transition: ROLL }, down: { clipPath: "inset(0% -3% 0% -3%)", transition: UNROLL } }}
          >
            {body}
          </m.div>
          <m.span aria-hidden="true" className="pointer-events-none absolute inset-0 z-[2]" variants={{ up: { y: "-100%", transition: ROLL }, down: { y: "0%", transition: UNROLL } }}>
            <span className="ui-rod-bottom" />
          </m.span>
        </m.div>
      </AnimatePresence>
    </m.div>
  );
}

/** The four parts as lights: lanterns, spirit flames, blocks or sparks. Lit once they're behind you. */
function Lights({ step, onStep }: { step: number; onStep: (step: number) => void }) {
  return (
    <nav aria-label="Welcome" className="welcome-lights">
      {PARTS.map((name, index) => {
        const part = index + 1;
        return (
          <button key={name} type="button" aria-label={name} aria-current={part === step ? "step" : undefined} title={name} onClick={() => onStep(part)} data-lit={part < step ? "" : undefined} className="welcome-light">
            <Light lit={part < step} />
          </button>
        );
      })}
    </nav>
  );
}

function Light({ lit }: { lit: boolean }) {
  const look = useLook();
  const art = useLookArt();
  if (look === "classic") return <Sparkle className={cn("size-4 transition-colors duration-700", lit ? "text-ember" : "text-cream/25")} />;
  if (look === "native") return <span className="welcome-block" style={{ "--lit": lit ? 1 : 0 } as CSSProperties} />;
  return (
    <>
      <img src={art.knobOff} alt="" draggable={false} />
      <img src={art.knobOn} alt="" draggable={false} style={{ opacity: lit ? 1 : 0 }} />
    </>
  );
}

/** One part: its title, a line about it, what it holds and the way on. */
export function Part({ title, note, done, last = false, next, children }: { title: string; note: ReactNode; /** Something here is settled, so going on is the main thing to do. */ done: boolean; last?: boolean; next: () => void; children: ReactNode }) {
  const id = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus({ preventScroll: true }), []);
  return (
    <section aria-labelledby={id} className="flex min-h-0 flex-1 flex-col">
      <header className="px-7 pb-4 pt-6">
        <h2 ref={heading} id={id} tabIndex={-1} className="ui-dialog-title pr-36 font-display text-2xl font-bold tracking-[-0.01em] outline-none">
          {title}
        </h2>
        <p className="mt-1.5 max-w-[58ch] text-sm leading-relaxed text-mute">{note}</p>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-7 pb-5 pt-1">{children}</div>
      <footer className="flex justify-end px-7 pb-6 pt-3">
        <Button variant={done || last ? "primary" : "secondary"} onClick={next}>
          {last ? "Finish" : done ? "Next" : "Skip for now"}
        </Button>
      </footer>
    </section>
  );
}

/** The look, chosen live: the whole place turns into it around you. */
function LookStep({ next }: StepProps) {
  const { settings, updateSettings } = useApp();
  const modern = useModern();
  if (!settings) return null;
  const pick = (look: Look, origin: { x: number; y: number }) => switchLook(look, () => updateSettings({ look }), origin);
  return (
    <Part title="Choose your look" note="The whole place changes as you pick, so try them all." done next={next}>
      <LookPicker compact value={settings.look} onChange={pick} />
      {modern && settings.look === "native" && (
        <div className="mt-5 flex flex-col gap-5">
          <ViewPicker value={settings.nativeView} onChange={(nativeView) => blendLook(() => updateSettings({ nativeView }))} />
          <MaterialPicker value={settings.material} onChange={(material) => blendLook(() => updateSettings({ material }))} />
        </div>
      )}
    </Part>
  );
}

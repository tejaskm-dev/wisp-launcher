import { ArrowDown, ArrowUp, Eye, LoaderCircle, Move3d, PersonStanding, RotateCcw, X } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { spectateChunks, spectateNow, spectateOpen, spectateSkin } from "../../data/api";
import type { HostedView } from "../../data/types";
import { cn } from "../../lib/cn";
import { WorldView, type Source, type Told } from "../../spectate/view";
import { Button } from "../ui/Button";

const PLACES: Record<string, string> = { "minecraft:overworld": "Overworld", "minecraft:the_nether": "The Nether", "minecraft:the_end": "The End" };

function placeName(place: string) {
  const plain = place.split(":").pop()!.replaceAll("_", " ");
  return PLACES[place] ?? plain.charAt(0).toUpperCase() + plain.slice(1);
}

/** The server's world in the whole window, as somebody floating over it would see it. */
export function Spectate({ server, onClose }: { server: HostedView; onClose: () => void }) {
  const stage = useRef<HTMLDivElement>(null);
  const labels = useRef<HTMLDivElement>(null);
  const view = useRef<WorldView | null>(null);
  const [told, setTold] = useState<Told | null>(null);
  const [trouble, setTrouble] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [hint, setHint] = useState(true);
  const [skins, setSkins] = useState<Record<string, string>>({});
  const { id } = server;

  useEffect(() => {
    if (!stage.current) return;
    setTrouble(null);
    // Its own each time: a canvas whose graphics were given back can't draw again.
    const canvas = document.createElement("canvas");
    canvas.className = "size-full touch-none cursor-move";
    stage.current.append(canvas);
    const source: Source = {
      open: (place) => spectateOpen(id, place),
      chunks: (place, wanted) => spectateChunks(id, place, wanted),
      now: () => spectateNow(id),
      skin: async (name) => {
        const skin = await spectateSkin(name);
        if (!skin) return null;
        const url = `data:image/png;base64,${skin.png}`;
        setSkins((known) => ({ ...known, [name]: url }));
        return { url, slim: skin.model === "slim" };
      },
    };
    const names = new Map<string, HTMLElement>();
    try {
      const made = new WorldView(canvas, source, {
        reach: 12,
        told: setTold,
        names: (list) => {
          for (const { name, x, y, near } of list) {
            let label = names.get(name);
            if (!label) {
              label = document.createElement("span");
              label.textContent = name;
              label.className = "absolute left-0 top-0 whitespace-nowrap rounded-md bg-ink-950/60 px-2 py-0.5 text-xs font-bold text-cream";
              labels.current?.append(label);
              names.set(name, label);
            }
            label.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px) translate(-50%, -100%)`;
            label.style.opacity = near > 150 ? "0" : "1";
          }
          for (const [name, label] of names) {
            if (list.some((one) => one.name === name)) continue;
            label.remove();
            names.delete(name);
          }
        },
      });
      view.current = made;
      return () => {
        made.end();
        canvas.remove();
        view.current = null;
        names.forEach((label) => label.remove());
      };
    } catch (failure: unknown) {
      canvas.remove();
      setTrouble(failure instanceof Error ? failure.message : String(failure));
    }
  }, [id, attempt]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      onClose();
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [onClose]);
  useEffect(() => {
    const timer = window.setTimeout(() => setHint(false), 9000);
    return () => window.clearTimeout(timer);
  }, []);

  const problem = trouble ?? told?.problem ?? null;
  const mode = told?.mode ?? { kind: "fly" as const };
  const watching = mode.kind === "fly" ? null : mode.name;
  const on = server.state === "running";
  const line = !on ? "The server is off. This is its world as it was last saved." : told && told.players.length === 0 ? "Nobody is on right now." : watching ? (mode.kind === "eyes" ? `Seeing what ${watching} sees` : `Following ${watching}`) : "Flying around";

  return createPortal(
    <m.div role="dialog" aria-modal="true" aria-label={`Spectating ${server.name}`} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.22 }} className="fixed inset-0 z-[80] overflow-hidden bg-ink-950 text-cream">
      <div ref={stage} className="absolute inset-0" />
      <div ref={labels} aria-hidden="true" className="pointer-events-none absolute inset-0 overflow-hidden" />

      <header className="pointer-events-none absolute inset-x-0 top-0 flex items-start justify-between gap-4 p-5">
        <div className="min-w-0 rounded-2xl bg-ink-950/70 px-4 py-2.5 backdrop-blur-md">
          <p className="truncate font-display text-lg font-extrabold leading-tight">{server.name}</p>
          <p className="truncate text-sm text-cream-300">{line}</p>
        </div>
        <button type="button" onClick={onClose} className="pointer-events-auto flex h-11 shrink-0 items-center gap-2 rounded-full bg-ink-950/70 px-4 text-sm font-bold backdrop-blur-md transition-colors hover:bg-ink-900">
          <X size={16} aria-hidden="true" />
          Stop watching
        </button>
      </header>

      <AnimatePresence>
        {problem ? (
          <Middle key="problem">
            <p className="font-display text-2xl font-extrabold">Can't show this world</p>
            <p className="max-w-md text-sm leading-relaxed text-cream-300">{problem}</p>
            <Button icon={RotateCcw} onClick={() => setAttempt((count) => count + 1)}>
              Try again
            </Button>
          </Middle>
        ) : (
          (told?.loading ?? true) && (
            <Middle key="loading">
              <LoaderCircle size={26} className="animate-spin text-amber-soft" aria-hidden="true" />
              <p role="status" className="font-display text-xl font-extrabold">
                Reading the world
              </p>
              <p className="max-w-sm text-sm text-cream-300">The first look at a new Minecraft version downloads that version's blocks, which can take a minute.</p>
            </Middle>
          )
        )}
      </AnimatePresence>

      <footer className="pointer-events-none absolute inset-x-0 bottom-0 flex flex-col items-center gap-3 p-5">
        <AnimatePresence>
          {told?.edge && !problem && (
            <m.p role="status" key="edge" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: 6 }} className="rounded-full bg-ink-950/70 px-4 py-2 text-sm font-bold text-cream backdrop-blur-md">
              Nobody has explored past here yet
            </m.p>
          )}
          {hint && told && !told.loading && !problem && (
            <m.p key="hint" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: 6 }} className="rounded-full bg-ink-950/70 px-4 py-2 text-sm text-cream-200 backdrop-blur-md">
              Drag to look around. W A S D to fly, Space for up, Shift for down.
            </m.p>
          )}
        </AnimatePresence>
        <div className="pointer-events-auto flex max-w-full items-center gap-2 overflow-x-auto rounded-[22px] bg-ink-950/75 p-2 backdrop-blur-md">
          <Choice selected={mode.kind === "fly"} onClick={() => view.current?.fly()} icon={<Move3d size={18} aria-hidden="true" />}>
            Fly around
          </Choice>
          {told?.players.map((name) => (
            <Choice key={name} selected={watching === name} onClick={() => view.current?.follow(name)} icon={<Face skin={skins[name]} />}>
              {name}
            </Choice>
          ))}
          {watching && (
            <>
              <Divider />
              <Choice selected={mode.kind === "follow"} onClick={() => view.current?.follow(watching)} icon={<PersonStanding size={18} aria-hidden="true" />}>
                From behind
              </Choice>
              <Choice selected={mode.kind === "eyes"} onClick={() => view.current?.follow(watching, true)} icon={<Eye size={18} aria-hidden="true" />}>
                Their view
              </Choice>
            </>
          )}
          {!watching && (
            <>
              <Divider />
              <Hold label="Go up" onHold={(held) => view.current?.move(0, 0, held ? 1 : 0)}>
                <ArrowUp size={18} aria-hidden="true" />
              </Hold>
              <Hold label="Go down" onHold={(held) => view.current?.move(0, 0, held ? -1 : 0)}>
                <ArrowDown size={18} aria-hidden="true" />
              </Hold>
            </>
          )}
          {(told?.places.length ?? 0) > 1 && (
            <>
              <Divider />
              {told!.places.map((place) => (
                <Choice key={place} selected={told!.place === place} onClick={() => view.current?.visit(place)}>
                  {placeName(place)}
                </Choice>
              ))}
            </>
          )}
        </div>
      </footer>
    </m.div>,
    document.body,
  );
}

function Middle({ children }: { children: ReactNode }) {
  return (
    <m.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-3 bg-ink-950/80 text-center [&_button]:pointer-events-auto">
      {children}
    </m.div>
  );
}

function Divider() {
  return <span aria-hidden="true" className="h-6 w-px shrink-0 bg-cream/15" />;
}

function Choice({ selected, onClick, icon, children }: { selected: boolean; onClick: () => void; icon?: ReactNode; children: ReactNode }) {
  return (
    <button type="button" aria-pressed={selected} onClick={onClick} className={cn("flex h-11 shrink-0 items-center gap-2 rounded-2xl px-3.5 text-sm font-bold transition-colors duration-150", selected ? "bg-cream text-ink-900" : "text-cream-200 hover:bg-cream/10")}>
      {icon}
      {children}
    </button>
  );
}

function Hold({ label, onHold, children }: { label: string; onHold: (held: boolean) => void; children: ReactNode }) {
  return (
    <button type="button" aria-label={label} onPointerDown={() => onHold(true)} onPointerUp={() => onHold(false)} onPointerLeave={() => onHold(false)} onPointerCancel={() => onHold(false)} className="grid size-11 shrink-0 place-items-center rounded-2xl text-cream-200 transition-colors hover:bg-cream/10 active:bg-cream active:text-ink-900">
      {children}
    </button>
  );
}

/** The front of a player's head, with the hat over it. */
function Face({ skin }: { skin?: string }) {
  const layer = useMemo(() => (at: string) => ({ backgroundImage: `url(${skin})`, backgroundSize: "800% auto", backgroundPosition: at, imageRendering: "pixelated" as const }), [skin]);
  if (!skin) return <PersonStanding size={18} aria-hidden="true" />;
  return (
    <span aria-hidden="true" className="relative size-6 shrink-0 overflow-hidden rounded-[5px]">
      <span className="absolute inset-0" style={layer("14.2857% 14.2857%")} />
      <span className="absolute inset-0" style={layer("71.4286% 14.2857%")} />
    </span>
  );
}

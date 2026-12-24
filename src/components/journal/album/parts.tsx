import { Brush, Copy, NotebookPen, Pause, Pencil, Play } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { addNote, deleteNote, editNote, fileUrl, thumbUrl, updateHostedServer } from "../../../data/api";
import type { JournalEntry } from "../../../data/types";
import { cn } from "../../../lib/cn";
import { drawSoon, picturesChanged } from "../../../state/album";
import type { Card } from "../../../state/albumCards";
import { useModern } from "../../../lib/look";
import { useApp } from "../../../state/AppContext";
import { Ghost } from "../../brand/Ghost";
import { useLookArt } from "../../modern/art";
import { Button } from "../../ui/Button";
import { playTime, worldHue } from "../../worlds/WorldArt";
import { copyCard } from "./copyCard";
import { dimensionName, whenWords } from "./words";

/** What every look's album is given. Each lays it out in its own way. */
export interface AlbumProps {
  cards: Card[];
  card: Card;
  index: number;
  select: (index: number) => void;
  /** The picture on show: the card's, or a moment of its world growing. */
  path: string | null;
  /** The line about it: when, and for how long. */
  caption: string;
  /** Shows the card's next picture, where it has several. */
  nextPicture: (() => void) | null;
  /** Its world through time, playing: which moment of how many. */
  growing: { at: number; of: number } | null;
  /** Null where there's only one picture of the place. */
  grow: (() => void) | null;
  now: number;
  /** The Journal's tabs, which share a row with what can be done with the card. */
  tabs: ReactNode;
}

/** The row over the album: the Journal's tabs, and what can be done with the card. */
export function AlbumBar({ tabs, children }: { tabs: ReactNode; children: ReactNode }) {
  return (
    <div className="flex w-full flex-wrap items-center justify-between gap-x-6 gap-y-3">
      {tabs}
      {children}
    </div>
  );
}

/** A picture's address: the data folder's through Wisp, the preview's samples as they are. */
export const pictureUrl = (path: string, width: number) => (/^(\/|https?:|data:|blob:)/.test(path) ? path : thumbUrl(path, width));

/** A card's picture, filling its box; the world's or server's own icon where there's none. */
export function CardPicture({ card, path, width, className }: { card: Card; path: string | null; width: number; className?: string }) {
  const [missing, setMissing] = useState<string | null>(null);
  const url = path && path !== missing ? pictureUrl(path, width) : null;
  // The next picture is fetched first, then fades in over the one before it, which stays underneath.
  const [shown, setShown] = useState<{ now: string | null; before: string | null }>({ now: url, before: null });
  useEffect(() => {
    if (!url) {
      setShown({ now: null, before: null });
      return;
    }
    let active = true;
    const next = new Image();
    next.onload = () => active && setShown((last) => (last.now === url ? last : { now: url, before: last.now }));
    next.onerror = () => active && setMissing(path);
    next.src = url;
    return () => {
      active = false;
    };
  }, [url, path]);
  return (
    <div className={cn("overflow-hidden", className)}>
      {(!shown.now || !url) && <Blank card={card} />}
      {url && shown.before && <img key={`before ${shown.before}`} src={shown.before} alt="" draggable={false} className="absolute inset-0 size-full object-cover" />}
      {url && shown.now && <img key={shown.now} src={shown.now} alt="" draggable={false} decoding="async" className={cn("absolute inset-0 size-full object-cover", shown.before && "album-arrives")} />}
    </div>
  );
}

/** No picture of that day: the place's own icon, or the look's ghost, out with friends or with its map. */
function Blank({ card }: { card: Card }) {
  const art = useLookArt();
  const modern = useModern();
  const icon = card.icon?.url ?? (card.icon?.path ? fileUrl(card.icon.path, card.at) : null);
  const hue = worldHue(card.title);
  return (
    <div className="absolute inset-0 overflow-hidden bg-ink-800 [container-type:size]">
      {icon ? (
        <>
          <img src={icon} alt="" className="absolute inset-0 size-full scale-150 object-cover opacity-60 blur-2xl" />
          <img src={icon} alt="" className="absolute inset-0 m-auto size-[46cqmin] object-cover shadow-[0_8px_24px_rgba(0,0,0,0.5)] [image-rendering:pixelated]" />
        </>
      ) : (
        <>
          <img src={art.backdrop} alt="" draggable={false} className="absolute inset-0 size-full object-cover" />
          <span className="absolute inset-0" style={{ background: `linear-gradient(170deg, hsl(${hue} 42% 46% / 0.55), hsl(${(hue + 24) % 360} 38% 16% / 0.72))` }} />
          {modern ? (
            <img src={card.place.kind === "server" ? art.poses.pair : art.poses.map} alt="" draggable={false} className="absolute inset-x-0 bottom-[-4%] mx-auto h-[74cqh] w-auto max-w-[80%] object-contain" />
          ) : (
            <Ghost className="absolute inset-x-0 bottom-[-6%] mx-auto h-[62cqh] w-auto" />
          )}
        </>
      )}
    </div>
  );
}

/** "Last night, 2 h 14 min". */
export const captionOf = (card: Card, now: number) => `${whenWords(card.at, now)}, ${playTime(card.seconds)}`;

/** Where the day ended, with its coordinates to copy. */
export function LeftOff({ card, className }: { card: Card; className?: string }) {
  const { notify } = useApp();
  if (!card.leftAt) return null;
  const [x, y, z] = card.leftAt.at.map(Math.round);
  const place = `${x} ${y} ${z}`;
  return (
    <button
      type="button"
      title="Copy the coordinates"
      onClick={() =>
        navigator.clipboard.writeText(place).then(
          () => notify({ tone: "success", title: "Coordinates copied", body: place }),
          () => {},
        )
      }
      className={cn("group/left flex w-fit items-center gap-2 text-left", className)}
    >
      <span>
        You stopped at <span className="font-bold tabular-nums">{place}</span> in {dimensionName(card.leftAt.dimension)}
      </span>
      <Copy size={12} className="shrink-0 opacity-45 transition-opacity group-hover/left:opacity-100" aria-hidden="true" />
    </button>
  );
}

/** The day's notes, written straight on the card: press one to change it. */
export function CardNotes({ card, className, noteClassName, empty = "Write a note" }: { card: Card; className?: string; noteClassName?: string; empty?: string }) {
  const [editing, setEditing] = useState<string | null>(null);
  useEffect(() => setEditing(null), [card.key]);
  return (
    <div className={cn("flex flex-col items-start gap-1.5", className)}>
      {card.notes.map((note) =>
        editing === note.id ? (
          <NoteEditor key={note.id} card={card} note={note} className={noteClassName} onDone={() => setEditing(null)} />
        ) : (
          <button key={note.id} type="button" title="Edit this note" onClick={() => setEditing(note.id)} className={cn("group/note w-full whitespace-pre-wrap break-words text-left", noteClassName)}>
            {note.event.kind === "note" && note.event.text}
            <Pencil size={12} className="-mr-5 ml-2 inline opacity-0 transition-opacity group-hover/note:opacity-60 group-focus-visible/note:opacity-60" aria-hidden="true" />
          </button>
        ),
      )}
      {editing === "new" ? (
        <NoteEditor card={card} note={null} className={noteClassName} onDone={() => setEditing(null)} />
      ) : (
        <button type="button" onClick={() => setEditing("new")} className="flex items-center gap-1.5 py-0.5 text-[13px] font-bold opacity-65 transition-opacity hover:opacity-100">
          <NotebookPen size={13} aria-hidden="true" />
          {card.notes.length ? "Add another" : empty}
        </button>
      )}
    </div>
  );
}

function NoteEditor({ card, note, className, onDone }: { card: Card; note: JournalEntry | null; className?: string; onDone: () => void }) {
  const { notify } = useApp();
  const before = note?.event.kind === "note" ? note.event.text : "";
  const [text, setText] = useState(before);
  const [saving, setSaving] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    const element = area.current;
    if (!element) return;
    element.style.height = "auto";
    element.style.height = `${element.scrollHeight}px`;
  }, [text]);
  const erased = note !== null && !text.trim();
  const save = async () => {
    if (saving || (!note && !text.trim())) return;
    setSaving(true);
    try {
      if (!note) await addNote(card.entries[0].instanceId ?? null, card.place.kind === "world" ? card.place.folder : null, text, card.key);
      else if (erased) await deleteNote(note.id);
      else if (text.trim() !== before) await editNote(note.id, text);
      onDone();
    } catch (failure: unknown) {
      setSaving(false);
      notify({ tone: "info", title: "Couldn't save the note", body: failure instanceof Error ? failure.message : String(failure) });
    }
  };
  return (
    <div className="w-full">
      <textarea
        ref={area}
        autoFocus
        rows={1}
        value={text}
        maxLength={2000}
        aria-label="Note"
        placeholder="What happened, what's next…"
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) void save();
          if (event.key === "Escape") onDone();
        }}
        className={cn("no-scrollbar max-h-[30vh] w-full resize-none border-b border-current/30 bg-transparent pb-1 text-inherit outline-none placeholder:text-current/45 focus:border-current/70", className)}
      />
      <div className="mt-1 flex gap-3 text-[13px] font-bold">
        <button type="button" disabled={saving || (!note && !text.trim())} onClick={() => void save()} className="underline decoration-current/40 underline-offset-4 hover:decoration-current disabled:opacity-40">
          {erased ? "Delete this note" : "Save"}
        </button>
        <button type="button" onClick={onDone} className="opacity-65 hover:opacity-100">
          Cancel
        </button>
      </div>
    </div>
  );
}

/** Going back to the place on the card, and taking the card along. */
export function CardActions({ card, path, caption, className, children }: { card: Card; path: string | null; caption: string; className?: string; children?: ReactNode }) {
  const { home, settings, play, openHosted, notify } = useApp();
  const { place } = card;
  const start = (() => {
    if (place.kind === "world") return home?.worlds.some((world) => world.instanceId === place.instanceId && world.folder === place.folder) ? { label: "Play this world", go: () => play(place.instanceId, place.folder) } : null;
    if (place.kind === "server" && place.hosted) return { label: "Open the server", go: () => openHosted(place.hosted as string) };
    // An address that was only a way through Wisp for that evening leads nowhere now.
    if (place.kind === "server" && place.address && !/^(127\.|localhost|\[?::1)/.test(place.address)) {
      const instance = card.entries[0].instanceId;
      return instance && home?.instances.some((one) => one.id === instance) ? { label: "Join again", go: () => play(instance, null, place.address) } : null;
    }
    return null;
  })();
  const fail = (title: string) => (failure: unknown) => notify({ tone: "info", title, body: failure instanceof Error ? failure.message : String(failure) });
  const drawServer = (id: string) =>
    updateHostedServer(id, { pictures: true }).then(() => {
      picturesChanged();
      drawSoon(300);
      notify({ tone: "success", title: `Drawing ${card.title}`, body: "And again after each time you play there. Settings, Journal turns it off." });
    }, fail("Couldn't draw the server"));
  const copy = () =>
    copyCard(card, path, caption).then(
      () => notify({ tone: "success", title: "Card copied", body: "Paste it anywhere." }),
      fail("Couldn't copy the card"),
    );
  return (
    <div className={cn("flex flex-wrap items-center gap-2.5", className)}>
      {start && (
        <Button icon={Play} onClick={start.go}>
          {start.label}
        </Button>
      )}
      {children}
      {card.ask && settings?.journal.pictures && (
        <Button variant="secondary" icon={Brush} title="Others may live there, so Wisp asks for each server. The picture stays on this computer." onClick={() => void drawServer(card.ask as string)}>
          Draw this server
        </Button>
      )}
      <Button variant="secondary" icon={Copy} onClick={() => void copy()}>
        Copy card
      </Button>
    </div>
  );
}

/** The words on whatever each look plays a world's growth with. */
export const growLabel = (growing: AlbumProps["growing"]) => (growing ? "Stop" : "Watch it grow");
export const GrowIcon = ({ growing, size }: { growing: AlbumProps["growing"]; size: number }) =>
  growing ? <Pause size={size} fill="currentColor" strokeWidth={0} aria-hidden="true" /> : <Play size={size} fill="currentColor" strokeWidth={0} aria-hidden="true" />;

/** Keeps the chosen card in sight as the strip moves. */
export function useKeepInView(index: number) {
  const strip = useRef<HTMLDivElement>(null);
  const first = useRef(true);
  useEffect(() => {
    const element = strip.current;
    const chosen = element?.querySelector<HTMLElement>("[aria-current=true]");
    if (!element || !chosen) return;
    element.scrollTo({ left: chosen.offsetLeft - (element.clientWidth - chosen.offsetWidth) / 2, behavior: first.current ? "auto" : "smooth" });
    first.current = false;
  }, [index]);
  return strip;
}

/** A mouse wheel moves a sideways strip too. */
export function wheelSideways(event: React.WheelEvent<HTMLDivElement>) {
  if (Math.abs(event.deltaY) > Math.abs(event.deltaX)) event.currentTarget.scrollLeft += event.deltaY;
}

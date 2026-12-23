import { AlignCenter, Bold, Eraser, ImagePlus, Italic, Shuffle, Strikethrough, Trash2, Underline, Undo2, type LucideIcon } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { pickServerIcon } from "../../data/api";
import { cn } from "../../lib/cn";
import { useGameFont, type GameFont } from "../../lib/gameFont";
import { useLatest } from "../../lib/hooks";
import {
  GAME_COLORS,
  PLAIN,
  READY_STYLES,
  colorOf,
  letterAt,
  lettersOf,
  pastedLines,
  plainText,
  readMessage,
  restyle,
  rowsShown,
  runsOf,
  typeInto,
  widthOf,
  type Letter,
  type LetterStyle,
  type Message,
  type MessageLine,
  type ReadyStyle,
  type StyleFlag,
} from "../../lib/motd";
import { useApp } from "../../state/AppContext";
import { IconPicker } from "../instances/IconPicker";
import { builtinIcon } from "../instances/icons";
import { Button } from "../ui/Button";
import { ServerListPreview, type PreviewSpot } from "./ServerListPreview";
import { builtinServerIcon } from "./serverIcons";

export interface Look {
  message: Message;
  /** A 64 by 64 PNG data URL, or none. */
  icon: string | null;
}

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));
const LINE_NAMES = ["First line", "Second line"] as const;
/** Typing within this long of the last letter is undone together. */
const TYPING_MS = 700;

const TOOLS: { flag: StyleFlag; label: string; icon: LucideIcon }[] = [
  { flag: "bold", label: "Bold", icon: Bold },
  { flag: "italic", label: "Italic", icon: Italic },
  { flag: "underline", label: "Underline", icon: Underline },
  { flag: "strike", label: "Strike out", icon: Strikethrough },
  { flag: "magic", label: "Ever-changing letters", icon: Shuffle },
];

interface Picked {
  line: 0 | 1;
  from: number;
  to: number;
}

/**
 * Changes how a server looks in the game's server list, with the list itself on top: type the two
 * lines, colour a word or a whole line, pick a ready-made style and an icon. Used on the server's
 * page and while making one.
 */
export function LookEditor({
  name,
  version,
  players,
  maxPlayers,
  value,
  onChange,
  compact = false,
  aside,
  under,
}: {
  name: string;
  version: string | null;
  players: number;
  maxPlayers: number;
  value: Look;
  onChange: (look: Look) => void;
  /** Stacked and with the small preview, for a dialog. */
  compact?: boolean;
  /** Beside the undo button: whether it's saved, say. */
  aside?: ReactNode;
  /** A strip between the preview and the rest. */
  under?: ReactNode;
}) {
  const { notify } = useApp();
  const font = useGameFont(version);
  const [picked, setPicked] = useState<Picked>({ line: 0, from: 0, to: 0 });
  const [sweep, setSweep] = useState(0);
  const [builtin, setBuiltin] = useState<string | null>(null);
  const [past, setPast] = useState<Look[]>([]);
  const lastTyped = useRef(0);
  const boxes = [useRef<HTMLInputElement>(null), useRef<HTMLInputElement>(null)] as const;
  const iconSpot = useRef<HTMLDivElement>(null);
  const current = useLatest(value);

  const change = (next: Look, typing = false) => {
    const now = Date.now();
    // A run of typing is one step back, as text boxes everywhere have it.
    if (!typing || now - lastTyped.current > TYPING_MS) setPast((steps) => [...steps.slice(-49), current.current]);
    lastTyped.current = typing ? now : 0;
    onChange(next);
  };
  const undo = () => {
    const back = past[past.length - 1];
    if (!back) return;
    setPast((steps) => steps.slice(0, -1));
    lastTyped.current = 0;
    if (back.icon !== value.icon) setBuiltin(null);
    onChange(back);
  };

  const setLine = (at: 0 | 1, line: MessageLine, typing = false) => {
    const lines: Message = [...value.message];
    lines[at] = line;
    change({ ...value, message: lines }, typing);
  };

  // Colours and styles go on what's selected, or the whole line when nothing is.
  const line = value.message[picked.line];
  const part = picked.to > picked.from && picked.from < line.letters.length;
  const from = part ? picked.from : 0;
  const to = part ? Math.min(picked.to, line.letters.length) : line.letters.length;
  const target = line.letters.slice(from, to);
  const restyled = (style: Partial<LetterStyle>) => setLine(picked.line, { ...line, letters: restyle(line.letters, from, to, style) });
  const every = (is: (style: LetterStyle) => boolean) => target.length > 0 && target.every((letter) => is(letter.style));

  const choose = (at: 0 | 1, input: HTMLInputElement) => {
    const letters = value.message[at].letters;
    setPicked({ line: at, from: letterAt(letters, input.selectionStart ?? 0), to: letterAt(letters, input.selectionEnd ?? 0) });
  };

  const paste = (at: 0 | 1, input: HTMLInputElement, text: string) => {
    const lines = pastedLines(text);
    const had = value.message[at];
    const start = letterAt(had.letters, input.selectionStart ?? 0);
    const end = letterAt(had.letters, input.selectionEnd ?? 0);
    const words = typeInto([], lines[0], true);
    // Plain words join in with what's around them; coloured ones keep their colours.
    const joined = words.some((letter) => letter.style !== PLAIN) ? words : typeInto(had.letters.slice(0, start), plainText({ ...had, letters: had.letters.slice(0, start) }) + lines[0]).slice(start);
    const next: Message = [...value.message];
    next[at] = { ...had, letters: [...had.letters.slice(0, start), ...joined, ...had.letters.slice(end)] };
    // Both lines of a whole message, when that's what was copied.
    if (lines.length > 1 && at === 0 && font) {
      const whole = readMessage(lines.slice(0, 2).join("\n"), font.measure);
      next[0] = start === 0 && end === had.letters.length ? whole[0] : next[0];
      next[1] = whole[1];
    }
    change({ ...value, message: next });
    const after = [...had.letters.slice(0, start), ...joined].reduce((sum, letter) => sum + letter.char.length, 0);
    requestAnimationFrame(() => boxes[at].current?.setSelectionRange(after, after));
  };

  const apply = (style: ReadyStyle) => {
    change({ ...value, message: style.apply(value.message) });
    setSweep((count) => count + 1);
  };

  const setIcon = (icon: string | null, chosen: string | null = null) => {
    setBuiltin(chosen);
    // A picture takes a moment to come: whatever was typed meanwhile stays.
    change({ ...current.current, icon });
  };
  const fail = (failure: unknown) => notify({ tone: "info", title: "Couldn't use that picture", body: message(failure) });
  const browse = () => void pickServerIcon().then((icon) => icon && setIcon(icon), fail);
  const pickBuiltin = (id: string) => {
    const index = builtinIcon(id);
    if (index !== null) void builtinServerIcon(index).then((icon) => setIcon(icon, id), fail);
  };

  const onSpot = (spot: PreviewSpot) => {
    if (spot === "icon") {
      iconSpot.current?.scrollIntoView({ block: "nearest", behavior: "smooth" });
      browse();
      return;
    }
    boxes[spot].current?.focus();
    boxes[spot].current?.select();
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if ((event.metaKey || event.ctrlKey) && !event.shiftKey && event.key.toLowerCase() === "z") {
      event.preventDefault();
      undo();
    }
  };

  const hidden = useMemo(() => (font ? rowsShown(value.message, font.measure).hidden : false), [font, value.message]);
  const words = part ? plainText({ ...line, letters: target }).trim() : "";

  return (
    <div className="flex flex-col gap-5" onKeyDown={onKeyDown}>
      {/* In sight while the rest scrolls, where the window has the height for both. */}
      <div className={cn("z-10", compact ? "sticky -top-5" : "[@media(min-height:780px)]:sticky [@media(min-height:780px)]:top-[68px]")}>
        <ServerListPreview name={name} message={value.message} icon={value.icon} players={players} maxPlayers={maxPlayers} version={version} compact={compact} sweep={sweep} onSpot={onSpot} />
      </div>
      {under}
      <AnimatePresence initial={false}>
        {hidden && (
          <m.p
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            transition={{ duration: 0.22 }}
            className="-mt-2 overflow-hidden text-sm text-amber-soft"
          >
            Minecraft only shows two rows, so the end of this is cut off. Shorten it a little.
          </m.p>
        )}
      </AnimatePresence>

      <div className={cn("grid items-start gap-5", !compact && "xl:grid-cols-[minmax(0,1fr)_360px]")}>
        <section className={cn("flex min-w-0 flex-col gap-4", !compact && "wisp-surface look-surface rounded-[24px] p-6")}>
          <header className="flex items-start gap-3">
            <div className="min-w-0 flex-1">
              <h2 className="ui-panel-title font-display text-[19px] font-bold tracking-[-0.01em]">Message</h2>
              <p className="mt-0.5 text-[13px] leading-relaxed text-mute">Select some words to change just those, or click a colour for the whole line.</p>
            </div>
            {aside}
            <button
              type="button"
              onClick={undo}
              disabled={past.length === 0}
              className="flex h-8 shrink-0 items-center gap-1.5 rounded-full border border-cream/15 px-3 text-xs font-bold text-cream-300 transition-colors enabled:hover:border-cream/35 enabled:hover:text-cream disabled:opacity-40"
            >
              <Undo2 size={13} aria-hidden="true" />
              Undo
            </button>
          </header>

          <div className="flex flex-col gap-2.5">
            {([0, 1] as const).map((at) => (
              <LineBox
                key={at}
                box={boxes[at]}
                label={LINE_NAMES[at]}
                line={value.message[at]}
                chosen={picked.line === at}
                placeholder={at === 0 ? "A Minecraft Server" : "Leave empty for one line"}
                onSelect={(input) => choose(at, input)}
                onText={(text) => setLine(at, { ...value.message[at], letters: typeInto(value.message[at].letters, text) }, true)}
                onPaste={(input, text) => paste(at, input, text)}
                onEnter={() => boxes[at === 0 ? 1 : 0].current?.focus()}
                onCenter={() => {
                  setPicked({ line: at, from: 0, to: 0 });
                  setLine(at, { ...value.message[at], centered: !value.message[at].centered });
                }}
              />
            ))}
          </div>

          {/* Pressing these keeps the words selected: the box never loses the keyboard. */}
          <div className="ui-well flex flex-col gap-3 rounded-2xl bg-ink-900/50 p-3.5" onMouseDown={(event) => event.preventDefault()}>
            <p className="truncate text-xs text-mute" aria-live="polite">
              Styling <span className="font-bold text-cream-200">{words ? `"${words}"` : picked.line === 0 ? "the whole first line" : "the whole second line"}</span>
            </p>
            <div role="group" aria-label="Colour" className="grid grid-cols-[repeat(16,minmax(0,30px))] gap-1.5">
              {GAME_COLORS.map((color) => (
                <Swatch key={color.code} name={color.name} hex={color.hex} edge={color.shadow} chosen={every((style) => style.color === color.code)} disabled={target.length === 0} onClick={() => restyled({ color: color.code })} />
              ))}
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              {TOOLS.map(({ flag, label, icon: Icon }) => {
                const on = every((style) => style[flag]);
                return (
                  <button
                    key={flag}
                    type="button"
                    aria-label={label}
                    aria-pressed={on}
                    title={label}
                    disabled={target.length === 0}
                    onClick={() => restyled({ [flag]: !on })}
                    className={cn(
                      "grid size-9 place-items-center rounded-lg border transition-[background-color,border-color,color,transform] duration-150 enabled:active:scale-90 disabled:opacity-40",
                      on ? "ui-chip-on border-cream bg-cream text-ink-900" : "ui-chip border-cream/12 text-cream-300 enabled:hover:border-cream/35 enabled:hover:text-cream",
                    )}
                  >
                    <Icon size={15} strokeWidth={2.4} aria-hidden="true" />
                  </button>
                );
              })}
              <button
                type="button"
                disabled={target.length === 0 || every((style) => runsOf([{ char: "", style }, { char: "", style: PLAIN }]).length === 1)}
                onClick={() => restyled(PLAIN)}
                className="ui-chip flex h-9 items-center gap-1.5 rounded-lg border border-cream/12 px-3 text-xs font-bold text-cream-300 transition-colors enabled:hover:border-cream/35 enabled:hover:text-cream disabled:opacity-40"
              >
                <Eraser size={14} aria-hidden="true" />
                Clear
              </button>
            </div>
          </div>

          <div className="flex flex-col gap-2">
            <h3 className="text-[13px] font-semibold text-mute">Ready-made styles, on your words</h3>
            <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
              {READY_STYLES.map((style) => (
                <StyleCard key={style.id} style={style} font={font} disabled={value.message.every((each) => each.letters.length === 0)} onPick={() => apply(style)} />
              ))}
            </div>
          </div>
        </section>

        <section ref={iconSpot} className={cn("flex min-w-0 flex-col gap-4", !compact && "wisp-surface look-surface rounded-[24px] p-6")}>
          <div>
            <h2 className="ui-panel-title font-display text-[19px] font-bold tracking-[-0.01em]">Icon</h2>
            <p className="mt-0.5 text-[13px] leading-relaxed text-mute">Any picture works: Wisp cuts it square and makes it the game's size.</p>
          </div>
          <div className="flex flex-wrap items-center gap-2.5">
            <Button variant="secondary" icon={ImagePlus} className="h-10 px-4 text-[13px]" onClick={browse}>
              Choose a picture
            </Button>
            {value.icon && (
              <button type="button" onClick={() => setIcon(null)} className="flex h-10 items-center gap-1.5 rounded-full px-3 text-xs font-bold text-cream-300 transition-colors hover:text-cream">
                <Trash2 size={14} aria-hidden="true" />
                Remove
              </button>
            )}
          </div>
          <div className="flex max-w-[480px] flex-col gap-2">
            <h3 className="text-[13px] font-semibold text-mute">Or one of Wisp's</h3>
            <IconPicker value={builtin} onChange={pickBuiltin} />
          </div>
        </section>
      </div>
    </div>
  );
}

/** One of the game's colours, as a little block of it. */
function Swatch({ name, hex, edge, chosen, disabled, onClick }: { name: string; hex: string; edge: string; chosen: boolean; disabled: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      aria-label={name}
      aria-pressed={chosen}
      title={name}
      disabled={disabled}
      onClick={onClick}
      style={{ backgroundColor: hex, boxShadow: `inset 0 -4px 0 ${edge}66, inset 0 2px 0 rgb(255 255 255 / 0.28), 0 0 0 1px rgb(255 255 255 / 0.14)` }}
      className={cn(
        "relative aspect-square w-full rounded-[5px] transition-transform duration-150 ease-out-expo enabled:hover:-translate-y-0.5 enabled:active:translate-y-0 enabled:active:scale-90 disabled:opacity-40",
        chosen && "outline-2 outline-offset-2 outline-cream",
      )}
    />
  );
}

/**
 * A line to type in, its words shown in their colours: a see-through text box over the same words
 * drawn styled. Nothing here changes a letter's width, so the two always line up.
 */
function LineBox({
  box,
  label,
  line,
  chosen,
  placeholder,
  onSelect,
  onText,
  onPaste,
  onEnter,
  onCenter,
}: {
  box: React.RefObject<HTMLInputElement | null>;
  label: string;
  line: MessageLine;
  chosen: boolean;
  placeholder: string;
  onSelect: (input: HTMLInputElement) => void;
  onText: (text: string) => void;
  onPaste: (input: HTMLInputElement, text: string) => void;
  /** Enter goes to the other line, and never sends the form this may be in. */
  onEnter: () => void;
  onCenter: () => void;
}) {
  const behind = useRef<HTMLDivElement>(null);
  const follow = () => {
    if (behind.current && box.current) behind.current.style.transform = `translateX(${-box.current.scrollLeft}px)`;
  };
  useLayoutEffect(follow);
  const text = plainText(line);
  // Safari's text boxes scroll as the caret moves without saying so.
  useEffect(() => {
    const input = box.current;
    if (!input) return;
    input.addEventListener("scroll", follow, { passive: true });
    return () => input.removeEventListener("scroll", follow);
  });
  const type = "whitespace-pre font-pixel text-[17px] leading-none tracking-normal [font-kerning:none] [font-variant-ligatures:none]";
  return (
    <div className="flex items-stretch gap-2">
      <div className={cn("ui-field relative h-12 min-w-0 flex-1 overflow-hidden rounded-xl border bg-ink-900/60 transition-colors duration-200", chosen ? "border-cream/30" : "border-cream/12", "focus-within:border-cream/50")}>
        <div aria-hidden="true" className="pointer-events-none absolute inset-x-4 inset-y-0 flex items-center overflow-hidden">
          <div ref={behind} className={type}>
            {runsOf(line.letters).map((run, index) => (
              <span key={index} style={styleOf(run.style)}>
                {run.text}
              </span>
            ))}
          </div>
        </div>
        <input
          ref={box}
          aria-label={label}
          value={text}
          placeholder={placeholder}
          spellCheck={false}
          autoComplete="off"
          onFocus={(event) => onSelect(event.currentTarget)}
          onSelect={(event) => onSelect(event.currentTarget)}
          onChange={(event) => {
            onText(event.target.value);
            follow();
          }}
          onKeyUp={follow}
          onKeyDown={(event) => {
            if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
            event.preventDefault();
            onEnter();
          }}
          onPaste={(event) => {
            event.preventDefault();
            onPaste(event.currentTarget, event.clipboardData.getData("text"));
          }}
          className={cn(type, "absolute inset-x-4 inset-y-0 w-[calc(100%-2rem)] bg-transparent text-transparent caret-cream outline-none selection:bg-cream/25 selection:text-transparent placeholder:text-mute-2")}
        />
      </div>
      <button
        type="button"
        aria-pressed={line.centered}
        aria-label={`Centre the ${label.toLowerCase()}`}
        title="Keeps this line in the middle as you change it"
        onMouseDown={(event) => event.preventDefault()}
        onClick={onCenter}
        className={cn(
          "flex shrink-0 items-center gap-1.5 rounded-xl border px-3.5 text-xs font-bold transition-[background-color,border-color,color,transform] duration-150 active:scale-95",
          line.centered ? "ui-chip-on border-cream bg-cream text-ink-900" : "ui-chip border-cream/12 text-cream-300 hover:border-cream/35 hover:text-cream",
        )}
      >
        <AlignCenter size={15} strokeWidth={2.4} aria-hidden="true" />
        Centre
      </button>
    </div>
  );
}

/** A style in the text box. Bold is a second print beside the first, as the game does it, so letters keep their width. */
function styleOf(style: LetterStyle): React.CSSProperties {
  const { hex } = colorOf(style);
  // Black on the dark box still has to be read.
  const halo = hex === "#000000" || hex === "#0000aa" ? "0 0 3px rgb(255 255 255 / 0.55)" : null;
  return {
    color: hex,
    fontStyle: style.italic ? "italic" : undefined,
    textDecorationLine: [style.underline && "underline", style.strike && "line-through"].filter(Boolean).join(" ") || undefined,
    textShadow: [style.bold && "0.9px 0 0 currentColor", halo].filter(Boolean).join(", ") || undefined,
    opacity: style.magic ? 0.55 : undefined,
  };
}

const SAMPLES: Record<string, [string, string]> = { event: ["Event [new]", "Today - all day"] };

/** A ready-made style, written in itself with the game's letters. */
function StyleCard({ style, font, disabled, onPick }: { style: ReadyStyle; font: GameFont | null; disabled: boolean; onPick: () => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const rows = useMemo<Letter[][]>(() => {
    const [one, two] = SAMPLES[style.id] ?? [style.name, "Your server"];
    return style
      .apply([
        { letters: lettersOf(one), centered: false },
        { letters: lettersOf(two), centered: false },
      ])
      .map((line) => line.letters);
  }, [style]);
  const ratio = Math.max(1, Math.round((window.devicePixelRatio || 1) * 2));
  const width = font ? Math.max(...rows.map((row) => widthOf(row, font.measure))) + 1 : 60;
  const HEIGHT = 20;
  useLayoutEffect(() => {
    const ctx = canvas.current?.getContext("2d");
    if (!ctx || !font) return;
    ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
    rows.forEach((row, at) => font.draw(ctx, row, Math.floor((width - widthOf(row, font.measure)) / 2), 1 + at * 10, ratio));
  }, [font, rows, ratio, width]);
  return (
    <button
      type="button"
      aria-label={`${style.name} style`}
      title={disabled ? "Write a message first" : `${style.name} style`}
      disabled={disabled}
      onClick={onPick}
      className="ui-card group grid h-[68px] place-items-center overflow-hidden rounded-2xl border border-cream/10 bg-ink-900/70 px-2 transition-[border-color,transform] duration-200 enabled:hover:border-cream/35 enabled:active:scale-[0.97] disabled:opacity-45"
    >
      <canvas
        ref={canvas}
        aria-hidden="true"
        width={width * ratio}
        height={HEIGHT * ratio}
        style={{ width: (width * ratio) / (window.devicePixelRatio || 1), height: (HEIGHT * ratio) / (window.devicePixelRatio || 1) }}
        className="max-w-full object-contain transition-transform duration-300 ease-out-expo group-enabled:group-hover:scale-105"
      />
    </button>
  );
}

/**
 * A server's message in the game's server list, as something to edit: two lines of letters, each
 * letter in its own style. The game keeps it as plain text with colour codes in it ("§6§lSummer"),
 * which is what's read here and written back.
 */

export interface LetterStyle {
  /** One of the game's sixteen colours by its code ("6" is gold), or none for the list's own grey. */
  color: string | null;
  bold: boolean;
  italic: boolean;
  underline: boolean;
  strike: boolean;
  /** Letters that never stop changing. */
  magic: boolean;
}
export type StyleFlag = "bold" | "italic" | "underline" | "strike" | "magic";

export interface Letter {
  char: string;
  style: LetterStyle;
}
export interface MessageLine {
  letters: Letter[];
  /** Pushed to the middle with spaces, the only way the game has. */
  centered: boolean;
}
/** Always two lines: the game shows no more. */
export type Message = [MessageLine, MessageLine];

export interface GameColor {
  code: string;
  name: string;
  hex: string;
  /** The game's drop shadow for it: a quarter as bright. */
  shadow: string;
}

const COLORS: [string, string, string][] = [
  ["0", "Black", "#000000"],
  ["8", "Dark grey", "#555555"],
  ["7", "Grey", "#aaaaaa"],
  ["f", "White", "#ffffff"],
  ["4", "Dark red", "#aa0000"],
  ["c", "Red", "#ff5555"],
  ["6", "Gold", "#ffaa00"],
  ["e", "Yellow", "#ffff55"],
  ["2", "Dark green", "#00aa00"],
  ["a", "Green", "#55ff55"],
  ["3", "Dark aqua", "#00aaaa"],
  ["b", "Aqua", "#55ffff"],
  ["1", "Dark blue", "#0000aa"],
  ["9", "Blue", "#5555ff"],
  ["5", "Dark purple", "#aa00aa"],
  ["d", "Pink", "#ff55ff"],
];
export const shadowOf = (hex: string) => `#${[1, 3, 5].map((at) => (parseInt(hex.slice(at, at + 2), 16) >> 2).toString(16).padStart(2, "0")).join("")}`;
export const GAME_COLORS: GameColor[] = COLORS.map(([code, name, hex]) => ({ code, name, hex, shadow: shadowOf(hex) }));
/** What the list writes a message in when it has no colour of its own. */
export const PLAIN_COLOR: GameColor = { code: "r", name: "The list's grey", hex: "#808080", shadow: shadowOf("#808080") };
const BY_CODE = new Map(GAME_COLORS.map((color) => [color.code, color]));
export const colorOf = (style: LetterStyle): GameColor => (style.color === null ? PLAIN_COLOR : (BY_CODE.get(style.color) ?? PLAIN_COLOR));

export const PLAIN: LetterStyle = { color: null, bold: false, italic: false, underline: false, strike: false, magic: false };
export const FLAGS: { flag: StyleFlag; code: string }[] = [
  { flag: "magic", code: "k" },
  { flag: "bold", code: "l" },
  { flag: "strike", code: "m" },
  { flag: "underline", code: "n" },
  { flag: "italic", code: "o" },
];
const FLAG_OF = new Map(FLAGS.map(({ flag, code }) => [code, flag]));

export const sameStyle = (a: LetterStyle, b: LetterStyle) => a.color === b.color && FLAGS.every(({ flag }) => a[flag] === b[flag]);
export const plainText = (line: MessageLine) => line.letters.map((letter) => letter.char).join("");
export const emptyLine = (): MessageLine => ({ letters: [], centered: false });
/** One style for a whole piece of text. */
export const lettersOf = (text: string, style: LetterStyle = PLAIN): Letter[] => [...text].map((char) => ({ char, style }));

/** The style after one more code. A colour also drops bold, italics and the rest, as in the game. */
function withCode(style: LetterStyle, code: string): LetterStyle {
  if (code === "r") return PLAIN;
  if (BY_CODE.has(code)) return { ...PLAIN, color: code };
  const flag = FLAG_OF.get(code);
  return flag ? { ...style, [flag]: true } : style;
}

/** Text with codes in it as styled letters, starting in `style`. */
function readCodes(text: string, style: LetterStyle): { letters: Letter[]; style: LetterStyle } {
  const letters: Letter[] = [];
  const chars = [...text];
  for (let at = 0; at < chars.length; at += 1) {
    if (chars[at] !== "§") {
      letters.push({ char: chars[at], style });
      continue;
    }
    // A code's letter goes with it, known or not; the game shows neither.
    at += 1;
    if (at < chars.length) style = withCode(style, chars[at].toLowerCase());
  }
  return { letters, style };
}

/** How wide a letter is in the game's pixels, with the gap after it. */
export type Measure = (char: string, bold: boolean) => number;
/** The room a message has in the list, in the game's pixels (26.3; older versions have 4 more). */
export const LINE_WIDTH = 267;

export const widthOf = (letters: Letter[], measure: Measure) => letters.reduce((sum, letter) => sum + measure(letter.char, letter.style.bold), 0);

const indentOf = (letters: Letter[], measure: Measure) => Math.max(0, Math.round((LINE_WIDTH - widthOf(letters, measure)) / 2 / measure(" ", false)));

/**
 * Reads a saved message. Spaces at the front of a line that put it in the middle become the line's
 * `centered`, so changing the words keeps it there.
 */
export function readMessage(saved: string, measure: Measure): Message {
  let style = PLAIN;
  const lines = saved.split(/\r?\n/).slice(0, 2).map((text): MessageLine => {
    const read = readCodes(text, style);
    style = read.style;
    const letters = read.letters;
    const spaces = letters.findIndex((letter) => !isGap(letter));
    if (spaces > 0) {
      const words = trimEnd(letters.slice(spaces));
      // Made elsewhere, the middle may be a little off (or meant for another width).
      if (spaces > 1 && Math.abs(spaces - indentOf(words, measure)) <= 3) return { letters: words, centered: true };
    }
    return { letters, centered: false };
  });
  return [lines[0] ?? emptyLine(), lines[1] ?? emptyLine()];
}

/** A space that shows nothing: struck-out and underlined ones draw bars, which people use as frames. */
const isGap = ({ char, style }: Letter) => char === " " && !style.strike && !style.underline;

function trimEnd(letters: Letter[]): Letter[] {
  let end = letters.length;
  while (end > 0 && isGap(letters[end - 1])) end -= 1;
  return letters.slice(0, end);
}

/** The codes that turn one style into another, as few as the game allows. */
function codesBetween(from: LetterStyle, to: LetterStyle): string {
  if (sameStyle(from, to)) return "";
  // Nothing but a colour (or a reset) takes bold and the rest away again.
  const drops = from.color !== to.color || FLAGS.some(({ flag }) => from[flag] && !to[flag]);
  const start = drops ? `§${to.color ?? "r"}` : "";
  return start + FLAGS.filter(({ flag }) => to[flag] && (drops || !from[flag])).map(({ code }) => `§${code}`).join("");
}

/** The message as the game keeps it. */
export function writeMessage(message: Message, measure: Measure): string {
  let style = PLAIN;
  const lines = message.map((line) => {
    const letters = line.centered ? trimEnd(line.letters) : line.letters;
    let text = "";
    if (line.centered && letters.length > 0) {
      const indent = indentOf(letters, measure);
      if (indent > 0) {
        // Plain spaces: bold ones are wider, and struck-out ones would show.
        text += codesBetween(style, PLAIN) + " ".repeat(indent);
        style = PLAIN;
      }
    }
    for (const letter of letters) {
      text += codesBetween(style, letter.style) + letter.char;
      style = letter.style;
    }
    return text;
  });
  return lines[1] === "" ? lines[0] : lines.join("\n");
}

/**
 * The letters after typing: what stayed keeps its style, and new letters take the style of the one
 * before them. Colour codes typed or pasted (§, &, or \u00A7 from a website) become the style.
 */
export function typeInto(letters: Letter[], text: string, pasted = false): Letter[] {
  const before = letters.map((letter) => letter.char);
  const after = [...text];
  let start = 0;
  while (start < before.length && start < after.length && before[start] === after[start]) start += 1;
  let end = 0;
  while (end < before.length - start && end < after.length - start && before[before.length - 1 - end] === after[after.length - 1 - end]) end += 1;
  // A code typed by hand waits on screen for the letter it colours, then goes with it.
  while (start > 0 && (before[start - 1] === "§" || before[start - 2] === "§")) start -= before[start - 1] === "§" ? 1 : 2;
  const style = letters[start - 1]?.style ?? letters[start]?.style ?? PLAIN;
  const typed = after.slice(start, after.length - end).join("");
  return [...letters.slice(0, start), ...typedLetters(typed, style, pasted), ...letters.slice(before.length - end)];
}

/** New letters in the style they land in, or in the colours they bring. */
function typedLetters(typed: string, style: LetterStyle, pasted: boolean): Letter[] {
  const text = pasted ? withSectionSigns(typed) : typed;
  if (!/§[0-9a-fk-or][^§]/i.test(text)) return lettersOf(text, style);
  return readCodes(text, pasted ? PLAIN : style).letters;
}

/** Codes as websites hand them out, as the game's own. */
export function withSectionSigns(text: string): string {
  const real = text.replace(/\\u00a7/gi, "§");
  if (real.includes("§")) return real;
  // "&6" is a code when the text starts with one or has a few; "Q&A" alone is just that.
  const codes = real.match(/&[0-9a-fk-or]/gi)?.length ?? 0;
  return /^\s*&[0-9a-fk-or]/i.test(real) || codes > 1 ? real.replace(/&([0-9a-fk-or])/gi, "§$1") : real;
}

/** A whole message pasted into one line: both its lines, when it has two. */
export function pastedLines(text: string): string[] {
  return withSectionSigns(text).replace(/^motd\s*=\s*/i, "").split(/\r?\n|\\n/).map((line) => line.replace(/\t/g, " "));
}

/** Which letter a place in the text box is at: the box counts some letters (rare scripts and pictures) as two. */
export function letterAt(letters: Letter[], offset: number): number {
  let seen = 0;
  for (let at = 0; at < letters.length; at += 1) {
    if (seen >= offset) return at;
    seen += letters[at].char.length;
  }
  return letters.length;
}

/** Changes the style of the letters from `from` up to `to`. */
export function restyle(letters: Letter[], from: number, to: number, change: Partial<LetterStyle>): Letter[] {
  return letters.map((letter, at) => (at >= from && at < to ? { ...letter, style: { ...letter.style, ...change } } : letter));
}

/** The words the game puts on each row: it moves what doesn't fit to the next one, and shows two. */
export function rowsShown(message: Message, measure: Measure): { rows: Letter[][]; hidden: boolean } {
  const rows: Letter[][] = [];
  const used = message[1].letters.length > 0 || message[1].centered ? message : [message[0]];
  for (const line of used) {
    let rest = line.centered ? [...lettersOf(" ".repeat(indentOf(trimEnd(line.letters), measure))), ...trimEnd(line.letters)] : line.letters;
    for (;;) {
      const cut = breakAt(rest, measure);
      if (cut === null) break;
      rows.push(rest.slice(0, cut.end));
      rest = rest.slice(cut.next);
    }
    rows.push(rest);
  }
  return { rows: rows.slice(0, 2), hidden: rows.slice(2).some((row) => row.some((letter) => letter.char !== " ")) };
}

/** Where a row too long for the list breaks: at its last space that fits, or mid-word without one. */
function breakAt(letters: Letter[], measure: Measure): { end: number; next: number } | null {
  let width = 0;
  let space = -1;
  for (let at = 0; at < letters.length; at += 1) {
    const { char, style } = letters[at];
    if (char === " ") space = at;
    width += measure(char, style.bold);
    if (width > LINE_WIDTH && at > 0) return space >= 0 ? { end: space, next: space + 1 } : { end: at, next: at };
  }
  return null;
}

/** Rows of letters in one style, for drawing. */
export function runsOf(letters: Letter[]): { text: string; style: LetterStyle }[] {
  const runs: { text: string; style: LetterStyle }[] = [];
  for (const { char, style } of letters) {
    const last = runs[runs.length - 1];
    if (last && sameStyle(last.style, style)) last.text += char;
    else runs.push({ text: char, style });
  }
  return runs;
}

// ── Ready-made styles: they colour the words you have ──

const colored = (color: string, more: Partial<LetterStyle> = {}): LetterStyle => ({ ...PLAIN, ...more, color });
const all = (letters: Letter[], style: LetterStyle) => letters.map((letter) => ({ ...letter, style }));

/** Colours running along the words, one step at a time (the game has sixteen, so no smooth fade). */
function along(letters: Letter[], colors: string, more: Partial<LetterStyle>): Letter[] {
  return letters.map((letter, at) => ({ ...letter, style: colored(colors[Math.min(colors.length - 1, Math.floor((at / Math.max(1, letters.length)) * colors.length))], more) }));
}

/** What's in [brackets] in another colour. */
function bracketed(letters: Letter[], style: LetterStyle, inside: LetterStyle): Letter[] {
  let open = false;
  return letters.map((letter) => {
    if (letter.char === "[") open = true;
    const styled = { ...letter, style: open ? inside : style };
    if (letter.char === "]") open = false;
    return styled;
  });
}

/** The words up to the first dash in one style, and the rest in another. */
function halves(letters: Letter[], first: LetterStyle, dash: LetterStyle, second: LetterStyle): Letter[] {
  const at = letters.findIndex((letter, index) => /[-–—|:]/.test(letter.char) && letters[index - 1]?.char === " ");
  if (at < 0) return all(letters, first);
  return letters.map((letter, index) => ({ ...letter, style: index < at ? first : index === at ? dash : second }));
}

export interface ReadyStyle {
  id: string;
  name: string;
  apply: (message: Message) => Message;
}
const ready = (id: string, name: string, first: (letters: Letter[]) => Letter[], second: (letters: Letter[]) => Letter[], centered?: boolean): ReadyStyle => ({
  id,
  name,
  apply: ([one, two]) => [
    { letters: first(one.letters), centered: centered ?? one.centered },
    { letters: second(two.letters), centered: centered ?? two.centered },
  ],
});

export const READY_STYLES: ReadyStyle[] = [
  ready("event", "Event", (l) => bracketed(l, colored("a"), colored("c")), (l) => halves(l, colored("6", { bold: true }), colored("f", { bold: true }), colored("e", { bold: true })), true),
  ready("ember", "Ember", (l) => along(l, "4c6e6c4", { bold: true }), (l) => all(l, colored("7"))),
  ready("frost", "Frost", (l) => along(l, "93bfb39", { bold: true }), (l) => all(l, colored("7"))),
  ready("dusk", "Dusk", (l) => along(l, "5dfd5", { bold: true }), (l) => all(l, colored("7", { italic: true }))),
  ready("grove", "Grove", (l) => along(l, "2aea2", { bold: true }), (l) => all(l, colored("f"))),
  ready("quiet", "Quiet", (l) => all(l, colored("f")), (l) => all(l, colored("8"))),
];

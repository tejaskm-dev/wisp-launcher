import { describe, expect, it } from "vitest";
import { LINE_WIDTH, PLAIN, READY_STYLES, letterAt, lettersOf, pastedLines, plainText, readMessage, restyle, rowsShown, typeInto, widthOf, withSectionSigns, writeMessage, type Measure, type Message } from "./motd";

// Minecraft's widths for the letters used here, bold a pixel wider.
const NARROW: Record<string, number> = { " ": 4, i: 2, l: 3, t: 4, I: 4, "[": 4, "]": 4, ".": 2, "!": 2, ",": 2 };
const measure: Measure = (char, bold) => (NARROW[char] ?? 6) + (bold ? 1 : 0);
const read = (text: string) => readMessage(text, measure);
const write = (message: Message) => writeMessage(message, measure);
const line = (text: string, centered = false) => ({ letters: lettersOf(text), centered });

describe("a server's message", () => {
  it("reads and writes the game's codes unchanged", () => {
    for (const saved of ["A Minecraft Server", "§aHypixel Network §c[1.8-1.19]\n§6§lSUMMER §e§lEVENT", "§lBold§r plain", "§6§l§nBoth", "§kmagic", "", "\n§bsecond only"]) expect(write(read(saved))).toBe(saved);
  });

  it("keeps styles as the game does: a colour drops bold, and lines carry on", () => {
    const [first, second] = read("§l§6gold §lbold\nstill bold");
    expect(first.letters[0].style).toEqual({ ...PLAIN, color: "6" });
    expect(first.letters[5].style).toEqual({ ...PLAIN, color: "6", bold: true });
    expect(second.letters[0].style).toEqual({ ...PLAIN, color: "6", bold: true });
    // Taking bold away needs the colour again; a plain second line needs a reset.
    const message = read("§6§lAB\nCD");
    message[0].letters = restyle(message[0].letters, 1, 2, { bold: false });
    message[1].letters = restyle(message[1].letters, 0, 2, PLAIN);
    expect(write(message)).toBe("§6§lA§6B\n§rCD");
  });

  it("forgets codes the game doesn't know, and a code with nothing after it", () => {
    expect(write(read("§zhello§"))).toBe("hello");
  });

  it("puts a line in the middle with spaces, and knows one when it reads it back", () => {
    const saved = write([{ letters: lettersOf("Summer Event", { ...PLAIN, color: "6", bold: true }), centered: true }, line("[1.8]", true)]);
    const [first, second] = saved.split("\n");
    expect(first).toMatch(/^ +§6§lSummer Event$/);
    expect(second).toMatch(/^§r +\[1\.8\]$/);
    const back = read(saved);
    expect(back.map((each) => [plainText(each), each.centered])).toEqual([
      ["Summer Event", true],
      ["[1.8]", true],
    ]);
    // Really the middle: as much room before as after, give or take half a space.
    const row = rowsShown(back, measure).rows[0];
    const before = 4 * row.findIndex((letter) => letter.char !== " ");
    expect(Math.abs(before - (LINE_WIDTH - widthOf(row, measure)))).toBeLessThanOrEqual(4);
    // A couple of spaces someone typed are just that.
    expect(read("  hello")[0]).toEqual(line("  hello"));
    // Struck-out spaces are bars, not room.
    expect(plainText(read("§8§m          §r Hi")[0])).toBe("           Hi");
  });

  it("shows what the game shows: long lines move down and the rest is gone", () => {
    const words = Array.from({ length: 20 }, () => "words").join(" ");
    const { rows, hidden } = rowsShown([line(words), line("")], measure);
    expect(rows).toHaveLength(2);
    expect(widthOf(rows[0], measure)).toBeLessThanOrEqual(LINE_WIDTH);
    expect(rows[1][0].char).toBe("w");
    expect(hidden).toBe(widthOf(lettersOf(words), measure) > LINE_WIDTH * 2);
    expect(rowsShown([line(words), line("lost")], measure).hidden).toBe(true);
    expect(rowsShown([line("x".repeat(60)), line("")], measure).rows[0]).toHaveLength(Math.floor(LINE_WIDTH / 6));
    expect(rowsShown([line("short"), line("both")], measure)).toMatchObject({ hidden: false });
  });

  it("gives typed letters the style beside them and leaves the rest alone", () => {
    const letters = read("§6AB§cCD")[0].letters;
    const typed = typeInto(letters, "ABxCD");
    expect(typed.map((letter) => letter.style.color)).toEqual(["6", "6", "6", "c", "c"]);
    expect(typeInto(letters, "ACD").map((letter) => letter.style.color)).toEqual(["6", "c", "c"]);
    expect(typeInto(letters, "")).toEqual([]);
    expect(typeInto([], "new")).toEqual(lettersOf("new"));
  });

  it("takes colour codes typed or pasted", () => {
    // Letter by letter, as hands do it: the codes stay on screen until there's something to colour.
    let letters = lettersOf("Hi ");
    for (const text of ["Hi §", "Hi §6", "Hi §6§", "Hi §6§l"]) {
      letters = typeInto(letters, text);
      expect(letters.map((letter) => letter.char).join("")).toBe(text);
    }
    letters = typeInto(letters, "Hi §6§lx");
    expect(letters.map((letter) => letter.char).join("")).toBe("Hi x");
    expect(letters.at(-1)).toEqual({ char: "x", style: { ...PLAIN, color: "6", bold: true } });
    expect(typeInto([], "&6&lSummer", true)[0]).toEqual({ char: "S", style: { ...PLAIN, color: "6", bold: true } });
    expect(withSectionSigns("\\u00A7aGreen")).toBe("§aGreen");
    expect(withSectionSigns("Q&A night")).toBe("Q&A night");
    expect(pastedLines("motd=\\u00A7aOne\\n\\u00A7cTwo")).toEqual(["§aOne", "§cTwo"]);
    expect(pastedLines("just words")).toEqual(["just words"]);
  });

  it("finds a letter from a place in the text box", () => {
    const letters = lettersOf("a\u{1F600}b");
    expect([0, 1, 3, 4, 9].map((offset) => letterAt(letters, offset))).toEqual([0, 1, 2, 3, 3]);
  });

  it("colours your own words with the ready-made styles", () => {
    const words: Message = [line("Hypixel Network [1.8-1.19]"), line("SUMMER EVENT - LEVEL UP")];
    for (const style of READY_STYLES) {
      const styled = style.apply(words);
      expect(styled.map(plainText)).toEqual(words.map(plainText));
      expect(read(write(styled)).map(plainText)).toEqual(words.map(plainText));
      expect(style.apply([line(""), line("")]).map(plainText)).toEqual(["", ""]);
    }
    expect(write(READY_STYLES[0].apply(words)).replace(/ {2,}/g, "")).toBe("§aHypixel Network §c[1.8-1.19]\n§r§6§lSUMMER EVENT §f§l-§e§l LEVEL UP");
  });
});

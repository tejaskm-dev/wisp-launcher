import boot from "../../../assets/journal/boot.webp";
import pick from "../../../assets/journal/pick.webp";
import skull from "../../../assets/journal/skull.webp";
import trophy from "../../../assets/journal/trophy.webp";
import { dayOf, type Card } from "../../../state/albumCards";

const DAY = 86_400_000;

/** "Today", "Last night", "Saturday", "Dec 14". */
export function whenWords(at: number, now: number): string {
  const days = Math.round((dayOf(now) - dayOf(at)) / DAY);
  const hour = new Date(at).getHours();
  if (days <= 0) return "Today";
  if (days === 1) return hour >= 18 || hour < 5 ? "Last night" : "Yesterday";
  const day = new Date(dayOf(at));
  if (days < 7) return day.toLocaleDateString(undefined, { weekday: "long" });
  return shortDate(at, now);
}

/** The same for a small card: "Sat", "Dec 14". */
export function shortWhen(at: number, now: number): string {
  const days = Math.round((dayOf(now) - dayOf(at)) / DAY);
  if (days <= 0) return "Today";
  if (days < 7) return new Date(dayOf(at)).toLocaleDateString(undefined, { weekday: "short" });
  return shortDate(at, now);
}

export function shortDate(at: number, now: number): string {
  const day = new Date(dayOf(at));
  return day.toLocaleDateString(undefined, { month: "short", day: "numeric", year: day.getFullYear() === new Date(now).getFullYear() ? undefined : "numeric" });
}

export interface Fact {
  icon: string;
  value: string;
  /** What it counts, under the number. */
  label: string;
  /** Both in one line. */
  line: string;
}

/** "840 m", "1.8 km". */
export function distance(metres: number): { value: string; unit: string } {
  if (metres < 1000) return { value: String(Math.round(metres)), unit: "m" };
  const km = metres / 1000;
  return { value: km < 10 ? km.toFixed(1) : String(Math.round(km)), unit: "km" };
}

const count = (value: number, one: string, many: string) => (value === 1 ? one : many);

/** What was done that day, in numbers: only what there is something to say about. */
export function factsOf(card: Card): Fact[] {
  const { tally } = card;
  if (!tally) return [];
  const facts: Fact[] = [];
  if (tally.mined > 0) facts.push({ icon: pick, value: tally.mined.toLocaleString(), label: "mined", line: `${tally.mined.toLocaleString()} ${count(tally.mined, "block", "blocks")} mined` });
  if (tally.deaths > 0) facts.push({ icon: skull, value: String(tally.deaths), label: count(tally.deaths, "death", "deaths"), line: `${tally.deaths} ${count(tally.deaths, "death", "deaths")}` });
  if (tally.travelled >= 1) {
    const { value, unit } = distance(tally.travelled);
    facts.push({ icon: boot, value, label: unit === "km" ? "km travelled" : "m travelled", line: `${value} ${unit} travelled` });
  }
  const earned = tally.advancements?.length ?? 0;
  if (earned > 0) facts.push({ icon: trophy, value: String(earned), label: count(earned, "advancement", "advancements"), line: `${earned} ${count(earned, "advancement", "advancements")}` });
  return facts;
}

/** "minecraft:cherry_log" as "cherry log". */
export const blockName = (id: string) => (id.split(":").at(-1) ?? id).replaceAll("_", " ");

const DIMENSIONS: Record<string, string> = { "minecraft:overworld": "the Overworld", "minecraft:the_nether": "the Nether", "minecraft:the_end": "the End" };
export const dimensionName = (id: string) => DIMENSIONS[id] ?? blockName(id);

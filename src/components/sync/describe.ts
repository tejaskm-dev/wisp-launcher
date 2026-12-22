import type { SyncActivity, SyncCheck, SyncItem, SyncOverview, SyncPlan, SyncPrefs, SyncStatus, SyncTrouble } from "../../data/types";
import { formatBytes, timeAgo } from "../../lib/format";

/** Everything sync says, in one place: plain words, true to what the engine does. */

const plural = (count: number, one: string) => `${count} ${count === 1 ? one : `${one}s`}`;

/** "5 worlds and 2 instances", leaving out what there's none of. */
export function amountOf(worlds: number, instances: number): string {
  return [worlds > 0 && plural(worlds, "world"), instances > 0 && plural(instances, "instance")].filter(Boolean).join(" and ");
}

/** "a", "a and b", "a, b and c". */
export function listOf(names: string[]): string {
  return names.length < 2 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`;
}

/** "Sam's PC" → "Sam's PC's", "Alexis" → "Alexis'". */
export function possessive(name: string): string {
  return name.endsWith("s") ? `${name}'` : `${name}'s`;
}

/** The folder's name in a sentence: a cloud's own ("iCloud Drive"), or the folder you picked. */
export function placeOf(folder: { label: string } | null | undefined): string {
  return !folder || folder.label === "A folder" ? "your sync folder" : folder.label;
}

/** How long, roughly: "6 min", "3 h", "2 days". */
export function spanOf(ms: number): string {
  const minutes = Math.max(1, Math.round(ms / 60_000));
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.round(minutes / 60);
  return hours < 48 ? `${hours} h` : plural(Math.round(hours / 24), "day");
}

const sentence = (text: string) => (/[.!?]$/.test(text) ? text : `${text}.`);

// ── Before turning it on ──

/** What turning sync on will do: "Sends 6 worlds and 4 instances, up to 1.2 GB." */
export function describePlan(plan: SyncPlan, from: string[]): string {
  const brings = amountOf(plan.cloudWorlds, plan.cloudInstances);
  const sends = amountOf(plan.worlds, plan.instances);
  const lines: string[] = [];
  if (brings) lines.push(`Brings ${brings}${plan.bringBytes > 0 ? `, ${formatBytes(plan.bringBytes)},` : ""} from ${listOf(from) || "your other computer"}.`);
  if (sends) lines.push(`Sends ${sends}${plan.sendBytes > 0 ? `, up to ${formatBytes(plan.sendBytes)}` : ""}.`);
  if (lines.length === 0) lines.push(`Nothing to send yet: new worlds and instances go to ${plan.label} as you make them.`);
  return lines.join(" ");
}

// ── What's moving ──

export interface ActivityView {
  /** "Sending Cherry Hills". */
  title: string;
  /** "120 MB of 312 MB", or nothing when there's no telling. */
  amount: string;
  /** 0 to 1, or null when there's nothing to measure. */
  fraction: number | null;
}

export function describeActivity(activity: SyncActivity): ActivityView {
  const step = activity.step ?? (activity.direction === "up" ? "sending" : "bringing");
  const title = {
    checking: `Checking ${activity.name}`,
    sending: `Sending ${activity.name}`,
    bringing: `Bringing ${activity.name}`,
    placing: `Putting ${activity.name} in place`,
  }[step];
  const measured = activity.total > 0;
  return {
    title,
    amount: measured ? `${formatBytes(Math.min(activity.done, activity.total))} of ${formatBytes(activity.total)}` : "",
    fraction: measured ? Math.min(1, activity.done / activity.total) : null,
  };
}

// ── The one sentence ──

/** The one thing wrong, also for overviews saved before Wisp said it in full. */
export function troubleOf(overview: SyncOverview): SyncTrouble | null {
  if (overview.trouble) return overview.trouble;
  const label = placeOf(overview.folder);
  switch (overview.phase) {
    case "unreachable":
      return { kind: "unreachable", title: `Can't reach ${label}`, advice: overview.message ?? `Check that ${label} is running and signed in.`, action: "retry" };
    case "needs-update":
      return { kind: "needs-update", title: "This Wisp is too old for the folder", advice: overview.message ?? "A newer Wisp on another computer wrote it. Update Wisp here and sync carries on.", action: "check-updates" };
    case "failed":
      return { kind: "other", title: "Sync didn't finish", advice: overview.message ?? "Nothing here was lost. Try again in a moment.", action: "retry" };
    default:
      return null;
  }
}

export type StatusTone = "good" | "busy" | "wait" | "choose" | "trouble";

export interface StatusView {
  tone: StatusTone;
  /** Is everything safe right now? */
  title: string;
  /** One more sentence: why, or what happens next. */
  line: string;
}

/** Just turned on: the first sync hasn't finished yet. */
export function isFirstSync(overview: SyncOverview): boolean {
  return overview.folder !== null && overview.lastSynced === null && overview.items.length === 0;
}

const isStuck = (item: SyncItem) => item.state.kind === "waiting" && item.state.stuck === true;

/** The other computers' names, to say which one to open. */
export function othersOf(overview: SyncOverview): string {
  const names = overview.devices.filter((device) => !device.this).map((device) => device.name);
  return names.length === 1 ? names[0] : "your other computer";
}

/** Whether everything is safe right now, in one sentence, and one more to explain it. */
export function describeSync(overview: SyncOverview, activity: SyncActivity | null): StatusView {
  const label = placeOf(overview.folder);
  const trouble = troubleOf(overview);
  if (trouble) return { tone: "trouble", title: trouble.title, line: trouble.advice };
  if (isFirstSync(overview)) return { tone: "busy", title: `Setting up with ${label}`, line: "The first time takes the longest. You can leave this page; Wisp carries on." };

  const of = (kind: SyncItem["state"]["kind"]) => overview.items.filter((item) => item.state.kind === kind);
  const conflicts = of("conflict");
  if (conflicts.length === 1) return { tone: "choose", title: `Choose which ${conflicts[0].name} to keep`, line: "It changed on two computers. Both copies are kept until you choose." };
  if (conflicts.length > 1) return { tone: "choose", title: `Choose which copy to keep of ${conflicts.length} worlds`, line: "They changed on two computers. Every copy is kept until you choose." };
  const failed = of("failed");
  if (failed.length > 0) {
    return { tone: "trouble", title: failed.length === 1 ? `${failed[0].name} didn't sync` : `${failed.length} things didn't sync`, line: "Nothing here is lost. Wisp keeps trying, but something in the way needs you." };
  }
  const newer = of("needs-update");
  if (newer.length > 0) {
    const them = newer.length === 1 ? "it" : "them";
    return { tone: "trouble", title: `Update Wisp to sync ${newer.length === 1 ? newer[0].name : `${newer.length} things`}`, line: `A newer Wisp on another computer synced ${them}. Until then this computer leaves ${them} alone.` };
  }
  const waiting = of("waiting");
  if (waiting.length > 0 || overview.phase === "waiting") {
    const files = waiting.reduce((sum, item) => sum + (item.state.kind === "waiting" ? item.state.files : 0), 0);
    if (waiting.some(isStuck)) return { tone: "wait", title: `Waiting for ${othersOf(overview)}`, line: `${files === 1 ? "A file hasn't" : `${files} files haven't`} arrived in over an hour. Open Wisp there and leave it online for a bit.` };
    return { tone: "wait", title: files > 0 ? `${label} is still bringing ${plural(files, "file")}` : `${label} is still bringing files`, line: "They come from your other computer. Wisp puts them in place by itself once they're all here." };
  }
  if (activity) {
    const step = activity.step ?? (activity.direction === "up" ? "sending" : "bringing");
    const title = { checking: "Checking everything", sending: `Sending your changes to ${label}`, bringing: "Bringing the newest copies here", placing: "Putting the newest copies in place" }[step];
    return { tone: "busy", title, line: "You can carry on with something else; Wisp says here when it's done." };
  }
  if (overview.phase === "working") return { tone: "busy", title: "Looking for changes", line: "On this computer and in the folder." };
  const pending = of("pending");
  if (pending.length > 0) {
    const whys = new Set(pending.map((item) => (item.state.kind === "pending" ? item.state.why : null)));
    const why = whys.size === 1 ? [...whys][0] : null;
    const reason = why ? `${sentence(why)} ` : "";
    if (pending.length === 1) return { tone: "wait", title: `Everything but ${pending[0].name} is safe in ${label}`, line: `${reason}It goes up by itself as soon as it can.` };
    return { tone: "wait", title: `${pending.length} things still have to go to ${label}`, line: `${reason}They go up by themselves as soon as they can.` };
  }
  const here = overview.items.filter((item) => item.state.kind !== "cloud-only" && item.state.kind !== "removed");
  if (here.length === 0) return { tone: "good", title: "Ready for your first world", line: `Worlds and instances you make go to ${label} by themselves.` };
  const playing = overview.devices.find((device) => !device.this && device.playing.length > 0);
  if (playing) return { tone: "good", title: `Everything is safe in ${label}`, line: `${playing.name} is playing ${listOf(playing.playing)} right now. What changes there comes here once it's done.` };
  const coming = of("cloud-newer");
  if (coming.length > 0) return { tone: "good", title: `Everything is safe in ${label}`, line: `${coming.length === 1 ? `${coming[0].name} has a newer copy there. It comes` : `${coming.length} things have newer copies there. They come`} down before you play.` };
  const worlds = here.filter((item) => item.kind === "world").length;
  const match = `${amountOf(worlds, here.length - worlds)} here ${here.length === 1 ? "matches" : "match"} the folder`;
  const others = overview.devices.filter((device) => !device.this).length;
  return {
    tone: "good",
    title: `Everything is safe in ${label}`,
    line: others > 0 ? `${match}, and what's in it reaches your other ${others === 1 ? "computer" : "computers"} by itself.` : `${match}. Turn sync on in Wisp on another computer, and it all shows up there too.`,
  };
}

// ── The top bar's word ──

export interface ChipView {
  icon: "cloud" | "check" | "moving" | "wait" | "choose" | "trouble";
  label: string;
}

/** Sync in a word or three, for the top bar. */
export function describeChip(status: SyncStatus, live: { overview: SyncOverview | null; busy: boolean; starting: boolean }): ChipView {
  if (live.starting) return { icon: "moving", label: "Setting up…" };
  if (status.state === "off") return { icon: "cloud", label: "Set up sync" };
  if (status.conflicts > 0) return { icon: "choose", label: `${plural(status.conflicts, "world")} to choose` };
  const overview = live.overview?.folder ? live.overview : null;
  const trouble = overview ? troubleOf(overview) : null;
  if (trouble) return { icon: "trouble", label: trouble.kind === "needs-update" ? "Update to sync" : trouble.kind === "unreachable" ? `Can't reach ${status.label}` : trouble.title };
  if (!overview && (status.phase === "unreachable" || status.phase === "failed")) return { icon: "trouble", label: status.phase === "failed" ? "Sync didn't finish" : `Can't reach ${status.label}` };
  if (!overview && status.phase === "needs-update") return { icon: "trouble", label: "Update to sync" };
  const failed = overview?.items.filter((item) => item.state.kind === "failed" || item.state.kind === "needs-update").length ?? 0;
  if (failed > 0) return { icon: "trouble", label: `${failed} didn't sync` };
  if (live.busy || status.phase === "working") return { icon: "moving", label: "Syncing…" };
  if (status.phase === "waiting") return { icon: "wait", label: "Arriving…" };
  const pending = overview?.items.filter((item) => item.state.kind === "pending").length ?? 0;
  if (pending > 0) return { icon: "wait", label: `${pending} to send` };
  return { icon: "check", label: "Synced" };
}

// ── One world or instance ──

/** Where it stands, and who last changed it and when. */
export function describeItem(item: SyncItem, now: number, here: string | null): string {
  const state = item.state;
  const on = (device: string) => (!device || device === here ? "on this computer" : `on ${device}`);
  switch (state.kind) {
    case "synced":
      return `${item.kind === "instance" ? "Mods and settings changed" : "Changed"} ${timeAgo(state.at, now)} ${on(state.device)}`;
    case "pending":
      return state.why ? `Not sent yet. ${sentence(state.why)}` : "Not sent yet. It goes up when it can.";
    case "cloud-newer":
      return `Changed ${timeAgo(state.at, now)} ${on(state.device)}. Comes down before you play.`;
    case "conflict":
      return "Changed in two places. Choose above.";
    case "in-use":
      return `Being played on ${state.device} right now`;
    case "waiting":
      return `${plural(state.files, "file")} still to arrive${state.since ? `, waiting for ${spanOf(now - state.since)}` : ""}`;
    case "cloud-only":
      return state.needsInstance ? `From ${state.device}. Comes along when its instance does.` : `From ${state.device}, changed ${timeAgo(state.at, now)}`;
    case "removed":
      return `Taken out of the cloud ${on(state.device)}. This copy stays here.`;
    case "failed":
      return state.message;
    case "needs-update":
      return "Synced by a newer Wisp. Update Wisp to get it.";
  }
}

/** An instance with everything of its own that syncs. */
export interface SyncGroup {
  id: string;
  name: string;
  /** The instance itself, when it's in the list (it isn't when only worlds sync). */
  instance: SyncItem | null;
  worlds: SyncItem[];
  /** False when all of it is only in the cloud. */
  here: boolean;
}

const changedAt = (item: SyncItem) => ("at" in item.state ? item.state.at : Number.MAX_SAFE_INTEGER);

/** Worlds under their instances, the ones changed last first; what's only in the cloud comes at the end. */
export function groupItems(items: SyncItem[]): SyncGroup[] {
  const groups: SyncGroup[] = [];
  for (const item of items) {
    if (item.kind !== "instance") continue;
    groups.push({ id: item.key, name: item.name, instance: item, worlds: [], here: item.state.kind !== "cloud-only" });
  }
  for (const item of items) {
    if (item.kind !== "world") continue;
    let group = groups.find((candidate) => (item.instanceId ? candidate.instance?.instanceId === item.instanceId : item.instanceName != null && !candidate.instance?.instanceId && candidate.name === item.instanceName));
    if (!group) {
      const name = item.instanceName ?? "Other worlds";
      const id = `worlds:${item.instanceId ?? name}`;
      group = groups.find((candidate) => candidate.id === id);
      if (!group) {
        group = { id, name, instance: null, worlds: [], here: item.instanceId !== null };
        groups.push(group);
      }
    }
    group.worlds.push(item);
  }
  // What's here first, then the ones in the cloud alone; changed last on top.
  for (const group of groups) group.worlds.sort((a, b) => Number(a.state.kind === "cloud-only") - Number(b.state.kind === "cloud-only") || changedAt(b) - changedAt(a) || a.name.localeCompare(b.name));
  const newest = (group: SyncGroup) => Math.max(0, ...[...group.worlds, ...(group.instance ? [group.instance] : [])].map(changedAt));
  return groups.sort((a, b) => Number(b.here) - Number(a.here) || newest(b) - newest(a) || a.name.localeCompare(b.name));
}

// ── The rest ──

/** What came of checking every file. */
export function describeCheck(check: SyncCheck): { good: boolean; text: string } {
  const all = `${check.files === 1 ? "The one file" : `All ${check.files.toLocaleString()} files`} in the folder (${formatBytes(check.bytes)})`;
  const wrong = check.damaged + check.missing;
  if (wrong === 0) return { good: true, text: `${all} ${check.files === 1 ? "is" : "are"} in good order.` };
  const found = `Read ${plural(check.files, "file")} (${formatBytes(check.bytes)}). ${listOf([check.damaged > 0 && `${check.damaged} ${check.damaged === 1 ? "was" : "were"} damaged`, check.missing > 0 && `${check.missing} ${check.missing === 1 ? "was" : "were"} missing`].filter((part): part is string => Boolean(part)))}.`;
  const left = wrong - check.repaired;
  if (left <= 0) return { good: true, text: `${found} Wisp wrote ${wrong === 1 ? "it" : "them"} again from this computer, so everything is in good order now.` };
  return {
    good: false,
    text: `${found} ${check.repaired > 0 ? `Wisp wrote ${check.repaired} again from this computer. ` : ""}${left === 1 ? "One" : left} ${left === 1 ? "isn't" : "aren't"} on this computer to write again: check from your other computer too.`,
  };
}

export const WHAT_SYNCS: { key: Exclude<keyof SyncPrefs, "settleConflicts">; label: string; description: string }[] = [
  { key: "worlds", label: "Worlds", description: "Every save, with a restore point each time it syncs. Worlds are never merged: two copies of one world never mix." },
  { key: "instances", label: "Instances and mods", description: "Version, loader, mods and their settings. Mods Modrinth has download fresh on each computer; only ones you added yourself are copied." },
  { key: "options", label: "Options and keybinds", description: "Controls, sound, chat, language and other options, merged setting by setting." },
  { key: "servers", label: "Server list", description: "The multiplayer servers you've added, merged by address." },
  { key: "resourcePacks", label: "Resource packs and shaders", description: "Packs in each instance's resource pack and shader folders." },
  { key: "screenshots", label: "Screenshots", description: "These add up quickly, so they're off unless you want them." },
];

/** "Everything but screenshots", for the closed "What syncs". */
export function describeChoices(prefs: SyncPrefs): string {
  const lower = (item: (typeof WHAT_SYNCS)[number]) => item.label.toLowerCase();
  const off = WHAT_SYNCS.filter((item) => !prefs[item.key]);
  const on = WHAT_SYNCS.filter((item) => prefs[item.key]);
  if (off.length === 0) return "Everything";
  if (on.length === 0) return "Nothing: every switch is off";
  if (off.length <= 2) return `Everything but ${listOf(off.map(lower))}`;
  const text = listOf(on.map(lower));
  return `${text.charAt(0).toUpperCase()}${text.slice(1)}`;
}

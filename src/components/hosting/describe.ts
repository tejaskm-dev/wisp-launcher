import type { HostedView, Loader, PlayitView, ServerSoftware } from "../../data/types";
import { loaderName, timeAgo } from "../../lib/format";

const SOFTWARE_NAMES: Record<ServerSoftware, string> = { paper: "Paper", purpur: "Purpur", folia: "Folia", spigot: "Spigot" };

/** What a server runs, by name: "Paper", "Fabric", "Vanilla". */
export function softwareName(server: Pick<HostedView, "software" | "loader">): string {
  return server.software ? SOFTWARE_NAMES[server.software] : loaderName(server.loader);
}

/** "12 mods", "3 plugins", or nothing for none. */
export function contentCount(server: Pick<HostedView, "software" | "modCount">): string | null {
  if (server.modCount === 0) return null;
  const noun = server.software ? "plugin" : "mod";
  return `${server.modCount} ${noun}${server.modCount === 1 ? "" : "s"}`;
}
import { describeLaunch } from "../launch/describe";

export interface HostedStatus {
  /** Short: "2 of 10 on", "Starting…". */
  label: string;
  /** A line under it. */
  detail: string;
  tone: "moss" | "amber" | "coral" | "mute";
  /** Something is happening that Stop would cut short. */
  busy: boolean;
  /** 0 to 1 while downloading. */
  progress: number | null;
  /** Up and taking players. */
  running: boolean;
}

function duration(ms: number): string {
  const minutes = Math.max(1, Math.round(ms / 60_000));
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  return minutes % 60 === 0 ? `${hours} h` : `${hours} h ${minutes % 60} min`;
}

/** What a hosted server is doing, in words. */
export function hostedStatus(server: HostedView, now: number): HostedStatus {
  switch (server.state) {
    case "preparing": {
      const view = describeLaunch(server.progress ?? { phase: "checking" }, now);
      return { label: view.label === "Getting ready…" ? "Setting up…" : view.label, detail: view.detail ?? "Getting the server's files", tone: "amber", busy: true, progress: view.progress ?? null, running: false };
    }
    case "starting":
      return { label: "Starting…", detail: "Loading the world", tone: "amber", busy: true, progress: null, running: false };
    case "running":
      return {
        label: `${server.players.length} of ${server.maxPlayers} on`,
        detail: server.readyAt ? `Up for ${duration(now - server.readyAt)}` : "Up",
        tone: "moss",
        busy: false,
        progress: null,
        running: true,
      };
    case "stopping":
      return { label: "Stopping…", detail: "Saving the world", tone: "amber", busy: true, progress: null, running: false };
    case "crashed":
      return { label: "Stopped unexpectedly", detail: server.failure ?? "Its console shows the last thing it said.", tone: "coral", busy: false, progress: null, running: false };
    default:
      return {
        label: "Stopped",
        detail: server.failure ?? (server.lastStarted ? `Last ran ${timeAgo(server.lastStarted, now)}` : "Hasn't run yet"),
        tone: server.failure ? "coral" : "mute",
        busy: false,
        progress: null,
        running: false,
      };
  }
}

export const TONE_DOT: Record<HostedStatus["tone"], string> = { moss: "bg-moss", amber: "bg-amber", coral: "bg-coral", mute: "bg-mute-2" };
export const TONE_TEXT: Record<HostedStatus["tone"], string> = { moss: "text-moss-soft", amber: "text-amber-soft", coral: "text-coral", mute: "text-mute" };

/** playit can carry players right now: this build runs it, and playit.gg still knows this computer
 * (a link it forgot stays saved, and gives no address until it's made again). */
export function playitWorks(playit: Pick<PlayitView, "builtIn" | "linked" | "problem"> | null | undefined): boolean {
  return playit?.builtIn === true && playit.linked && !playit.problem;
}

/** Where a playit account's computers are, to remove an old one. */
export const PLAYIT_AGENTS = "https://playit.gg/account/agents";

/** When Wisp tries again, in words that count down. */
export function retryIn(at: number, now: number): string {
  const seconds = Math.ceil((at - now) / 1000);
  if (seconds <= 0) return "Trying again now…";
  if (seconds < 90) return `Trying again in ${seconds} second${seconds === 1 ? "" : "s"}`;
  return `Trying again in ${Math.round(seconds / 60)} minutes`;
}

/**
 * Where a server without a public address stands, and what a click does about it: "asking"
 * (Wisp is getting one), "full" (the playit account has no room: make some on playit.gg),
 * "stuck" (playit didn't give one: try again), "missing" (it has none:
 * make it), "given" (another server has it until this one starts), "setup" (playit isn't linked).
 */
export function missingAddress(
  server: Pick<HostedView, "addressAsking" | "addressProblem" | "accountFull" | "addressWentTo">,
  playit: Parameters<typeof playitWorks>[0],
): "asking" | "full" | "stuck" | "missing" | "given" | "setup" {
  if (!playitWorks(playit)) return "setup";
  // Wisp asks again in the background: what's wrong stays up until it isn't.
  if (server.addressProblem) return server.accountFull ? "full" : "stuck";
  if (server.addressAsking) return "asking";
  return server.addressWentTo ? "given" : "missing";
}

/** Phone players have a dot before their name on the server (Floodgate's doing). */
export const onPhone = (name: string) => name.startsWith(".");

/** A player's name as people know it: a phone player's gamertag, without the server's changes. */
export const playerLabel = (name: string) => (onPhone(name) ? name.slice(1).replace(/_/g, " ") : name);

const versionParts = (version: string) => version.split(".").map(Number);

/** Whether phones could join a server that's about to be made, and what they'd need instead. */
export function phonesNote(server: { software: ServerSoftware | null; loader: Loader; version: string | null }, phonesVersion: string | null): string {
  if (server.software) {
    const [major = 0, minor = 0, patch = 0] = versionParts(server.version ?? phonesVersion ?? "26");
    const old = major === 1 && (minor < 20 || (minor === 20 && patch < 5));
    const [theirs = major, theirMinor = minor] = phonesVersion ? versionParts(phonesVersion) : [];
    if (major > theirs || (major === theirs && minor > theirMinor)) return `Phones and tablets can join up to Minecraft ${phonesVersion} for now, so not this one yet.`;
    return old ? "Phones and tablets can't join this one: they need Minecraft 1.20.5 or newer here." : "Phones and tablets can join too, whatever version they're on. Turn it on from the server's page.";
  }
  if (server.loader === "vanilla") return "Phones and tablets can't join a Vanilla server. Paper, under Plugins, plays the same and lets them in.";
  const runs = loaderName(server.loader);
  if (server.loader !== "fabric" && server.loader !== "neoforge") return `Phones and tablets can't join a ${runs} server. Paper, Fabric and NeoForge servers can take them.`;
  if (!phonesVersion) return "Phones and tablets can join too, when the mods add no blocks or items.";
  if (server.version && server.version !== phonesVersion) return `Phones and tablets can join ${runs} servers on Minecraft ${phonesVersion} for now, so not this one. Paper takes them on 1.20.5 to ${phonesVersion}.`;
  return `Phones and tablets can join too on Minecraft ${phonesVersion}, when the mods add no blocks or items. Turn it on from the server's page.`;
}

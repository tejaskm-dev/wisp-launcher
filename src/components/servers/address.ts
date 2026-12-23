import type { ServerSummary } from "../../data/types";

/** The same server however it's written: "Example.net" and "example.net:25565" match. */
export function addressKey(address: string): string {
  const text = address.trim().toLowerCase();
  if (text.startsWith("[")) {
    const end = text.indexOf("]");
    return `${text.slice(1, end)}:${text.slice(end + 2) || "25565"}`;
  }
  const parts = text.split(":");
  if (parts.length === 2) return `${parts[0].replace(/\.$/, "")}:${parts[1]}`;
  return `${text.replace(/\.$/, "")}:25565`;
}

export const sameServer = (a: string | null | undefined, b: string) => !!a && addressKey(a) === addressKey(b);

/** The servers to join: ones hosted on this computer have a card of their own. */
export const toJoin = (servers: ServerSummary[]) => servers.filter((server) => server.kind !== "hosted-here");

/** The addresses that can be asked who's online: a server only Wisp can reach has none. */
export const askable = (servers: ServerSummary[]) => servers.filter((server) => server.kind !== "through-wisp").map((server) => server.address);

const MODE_KEY = "wisp.discoverMode";

/** Whether Discover shows content or servers (remembered between visits). */
export function readDiscoverMode(): "content" | "servers" {
  try {
    return localStorage.getItem(MODE_KEY) === "servers" ? "servers" : "content";
  } catch {
    return "content";
  }
}

export function saveDiscoverMode(mode: "content" | "servers") {
  try {
    localStorage.setItem(MODE_KEY, mode);
  } catch {
    // Only a convenience.
  }
}

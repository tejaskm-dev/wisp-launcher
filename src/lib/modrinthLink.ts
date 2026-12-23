/** What a pasted Modrinth link points at. */
export type ModrinthLink = { kind: "collection"; id: string } | { kind: "project"; id: string };

/** Reads a Modrinth link (with or without https://) out of what someone typed or pasted. */
export function modrinthLink(text: string): ModrinthLink | null {
  const found = /(?:^|\/\/|\s|\.)modrinth\.com\/(collection|mod|modpack|resourcepack|shader|datapack|plugin|project)\/([^\s/?#]+)/i.exec(text.trim());
  if (!found) return null;
  const id = decodeURIComponent(found[2]);
  if (found[1].toLowerCase() === "collection") return /^[A-Za-z0-9]+$/.test(id) ? { kind: "collection", id } : null;
  return { kind: "project", id };
}

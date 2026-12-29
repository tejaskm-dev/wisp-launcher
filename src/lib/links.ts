/** The page an invite link opens, up to the code (wisp_core::invites has the same one). */
/** Where the phone app is, with a code for the phone's camera when it's opened on a computer. */
export const PHONE_APP_PAGE = "https://wisp-site-ashen.vercel.app/download/#android";
const INVITE_PAGE = "https://wisp-site-ashen.vercel.app/invite/#";
const INVITE = /^(?:https:\/\/wisp-site-ashen\.vercel\.app\/invite\/?#|wisp:\/\/invite\/)((?:WISP-)?[0-9A-Z]{4}-[0-9A-Z]{4}-[0-9A-Z]{4})\/?$/i;

/** The link that shares a friend code or a server's join code. */
export const inviteLink = (code: string) => `${INVITE_PAGE}${code}`;

/** The code in an invite link (a server's starts with "WISP-"), or null when it isn't one. */
export const inviteIn = (link: string): string | null => INVITE.exec(link.trim())?.[1].toUpperCase() ?? null;

/** What an invite's code is for. */
export const invitesTo = (code: string): "server" | "friend" => (code.startsWith("WISP-") ? "server" : "friend");

export interface LinkPiece {
  /** As it was written. */
  text: string;
  /** Where it goes. */
  url: string;
}

const LINK = /(?:https?:\/\/|www\.|discord\.gg\/)[^\s<>"'`]+|\bWISP(?:-[0-9A-Z]{4}){3}\b/gi;

/** A link as written, without the punctuation of the sentence around it. */
function trimmed(link: string): string {
  let end = link.length;
  while (end > 0) {
    const last = link[end - 1];
    const text = link.slice(0, end);
    if (/[.,!?;:*_~]/.test(last)) end -= 1;
    else if (last === ")" && text.split(")").length > text.split("(").length) end -= 1;
    else if (last === "]" && text.split("]").length > text.split("[").length) end -= 1;
    else break;
  }
  return link.slice(0, end);
}

/** Where a link goes, or null for one that isn't what it looks like. */
function addressOf(link: string): string | null {
  if (/^WISP-/i.test(link)) return inviteLink(link.toUpperCase());
  try {
    const url = new URL(/^https?:/i.test(link) ? link : `https://${link}`);
    // "https://youtube.com@somewhere.else" goes somewhere else: not a link here.
    if (url.username || url.password || !url.hostname.includes(".")) return null;
    return url.href;
  } catch {
    return null;
  }
}

/** A message in pieces: its words, and the links in it. */
export function linkify(text: string): (string | LinkPiece)[] {
  const pieces: (string | LinkPiece)[] = [];
  let from = 0;
  for (const match of text.matchAll(LINK)) {
    const link = trimmed(match[0]);
    const url = addressOf(link);
    if (!url) continue;
    if (match.index > from) pieces.push(text.slice(from, match.index));
    pieces.push({ text: link, url });
    from = match.index + link.length;
  }
  if (from < text.length) pieces.push(text.slice(from));
  return pieces;
}

/** The site a link goes to, as the browser reads it (letters that only look alike show as what they are). */
export function siteOf(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

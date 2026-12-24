import { LEGAL, type ReportReason } from "../data/legal";
import type { Reported } from "../state/legal";

/** Windows hands an email app a link of about 2,000 characters at most. */
const LINK_LIMIT = 1900;

export interface Report {
  who: Reported;
  reason: ReportReason;
  /** What happened, in the reporter's words. */
  words: string;
  version: string;
}

const when = (at: number) => new Date(at).toISOString().replace("T", " ").slice(0, 16) + " UTC";

/** The report as it reads in the email. */
export function reportText({ who, reason, words, version }: Report): string {
  return [
    `What it's about: ${reason.label}`,
    `Who: ${who.name}`,
    who.friendCode && `Friend code: ${who.friendCode}`,
    who.key && `Friend key: ${who.key}`,
    who.server && `Server: ${who.server}`,
    who.message && `What they wrote (${when(who.message.at)}): ${who.message.text}`,
    words.trim() && `\nWhat happened:\n${words.trim()}`,
    `\nWisp ${version}`,
  ]
    .filter(Boolean)
    .join("\n");
}

const link = (reason: ReportReason, body: string) => `mailto:${LEGAL.contact}?subject=${encodeURIComponent(`Report: ${reason.label}`)}&body=${encodeURIComponent(body)}`;

/**
 * The link that opens the report in the player's email app. A report too long for a link is copied
 * by whoever calls this instead, and the email says to paste it.
 */
export function reportLink(report: Report): { url: string; whole: boolean } {
  const url = link(report.reason, reportText(report));
  if (url.length <= LINK_LIMIT) return { url, whole: true };
  return { url: link(report.reason, "Wisp has copied your report. Paste it here."), whole: false };
}

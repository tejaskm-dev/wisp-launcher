import source from "../../legal/legal.json";
/**
 * The privacy policy and the terms, from the one file every Wisp shows them from: this app, the
 * phones (crates/wisp-phone) and the website (its scripts/legal.mjs copies it). Wisp contacting
 * somebody new, or keeping something new, means changing legal/legal.json first.
 */

export type LegalId = "privacy" | "terms";

export interface Contacted {
  name: string;
  why: string;
  when: string;
}

export type LegalBlock = { text: string } | { list: string[] } | { who: Contacted[] };

export interface LegalSection {
  id: string;
  title: string;
  blocks: LegalBlock[];
}

/** What the ghost is doing on a note. Each app draws it with its own pictures. */
export type NoteGhost = "crate" | "sleep" | "pair" | "map" | "wave" | "tea" | "lantern";

export interface LegalDocument {
  id: LegalId;
  title: string;
  tagline: string;
  /** The whole thing in five notes, each with the ghost doing something. */
  short: { ghost: NoteGhost; title: string; text: string }[];
  sections: LegalSection[];
}

export interface ReportReason {
  id: string;
  label: string;
}

interface Legal {
  updated: string;
  contact: string;
  /** What you agree to, said where you agree to it: as Wisp starts, and beside turning Friends on. */
  agree: { start: string; friends: string };
  documents: LegalDocument[];
  report: { note: string; danger: string; reasons: ReportReason[] };
}

export const LEGAL = source as Legal;

export const legalDocument = (id: LegalId): LegalDocument => LEGAL.documents.find((entry) => entry.id === id)!;

/** Everyone Wisp talks to, as the policy lists them. */
export const CONTACTED: Contacted[] = LEGAL.documents.flatMap((entry) => entry.sections).flatMap((section) => section.blocks.flatMap((block) => ("who" in block ? block.who : [])));

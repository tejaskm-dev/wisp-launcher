import { describe, expect, it } from "vitest";
import { CONTACTED, LEGAL, legalDocument } from "../data/legal";
import { reportLink, reportText } from "./report";

const reason = LEGAL.report.reasons[0];
const who = { name: "Mossy & Co", key: "npub1abc", friendCode: "K7M2-9QXA-4F2P", message: { text: "50% off? click #here", at: Date.UTC(2026, 11, 24, 10, 5) } };

describe("a report", () => {
  it("says who, what they wrote and when, and what happened", () => {
    const text = reportText({ who, reason, words: "  They keep doing it.  ", version: "0.3.4" });
    expect(text).toContain("Who: Mossy & Co");
    expect(text).toContain("Friend code: K7M2-9QXA-4F2P");
    expect(text).toContain("What they wrote (2026-12-24 10:05 UTC): 50% off? click #here");
    expect(text).toContain("What happened:\nThey keep doing it.");
  });

  it("opens as an email to Wisp with everything in it", () => {
    const { url, whole } = reportLink({ who, reason, words: "Line one\nLine two", version: "0.3.4" });
    expect(whole).toBe(true);
    const [to, query] = url.slice("mailto:".length).split("?");
    expect(to).toBe(LEGAL.contact);
    const fields = new Map(query.split("&").map((part) => part.split("=").map(decodeURIComponent) as [string, string]));
    expect(fields.get("subject")).toBe(`Report: ${reason.label}`);
    expect(fields.get("body")).toBe(reportText({ who, reason, words: "Line one\nLine two", version: "0.3.4" }));
  });

  it("asks to paste what's too long for a link", () => {
    const { url, whole } = reportLink({ who, reason, words: "あ".repeat(600), version: "0.3.4" });
    expect(whole).toBe(false);
    expect(url.length).toBeLessThan(400);
  });
});

describe("the policy and the terms", () => {
  it("have what the apps look for", () => {
    for (const id of ["privacy", "terms"] as const) {
      const { sections, short } = legalDocument(id);
      expect(short).toHaveLength(5);
      expect(new Set(sections.map((section) => section.id)).size).toBe(sections.length);
      expect(sections.every((section) => section.blocks.length > 0)).toBe(true);
    }
    expect(CONTACTED.length).toBeGreaterThan(8);
  });

  it("names both documents wherever you agree to them, so they can be opened from there", () => {
    for (const line of Object.values(LEGAL.agree)) {
      expect(line).toContain("terms of service");
      expect(line).toContain("privacy policy");
    }
  });
});

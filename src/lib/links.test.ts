import { describe, expect, it } from "vitest";
import { inviteIn, inviteLink, invitesTo, linkify, siteOf } from "./links";

const urls = (text: string) => linkify(text).flatMap((piece) => (typeof piece === "string" ? [] : [piece.url]));
const back = (text: string) => linkify(text).map((piece) => (typeof piece === "string" ? piece : piece.text)).join("");

describe("invite links", () => {
  it("read back as their code", () => {
    for (const code of ["K7M2-9QXA-4F2P", "WISP-7K2M-9QXA-4F2P"]) {
      expect(inviteIn(inviteLink(code))).toBe(code);
      expect(inviteIn(`wisp://invite/${code.toLowerCase()}/`)).toBe(code);
    }
    expect(invitesTo("WISP-7K2M-9QXA-4F2P")).toBe("server");
    expect(invitesTo("K7M2-9QXA-4F2P")).toBe("friend");
  });

  it("come from Wisp's own page only", () => {
    expect(inviteIn("https://evil.example/invite/#K7M2-9QXA-4F2P")).toBeNull();
    expect(inviteIn("https://wisp-site-ashen.vercel.app.evil.example/invite/#K7M2-9QXA-4F2P")).toBeNull();
    expect(inviteIn("K7M2-9QXA-4F2P")).toBeNull();
  });
});

describe("links in a message", () => {
  it("are found, without the sentence's punctuation", () => {
    expect(urls("look: https://modrinth.com/mod/sodium. nice")).toEqual(["https://modrinth.com/mod/sodium"]);
    expect(urls("(see https://minecraft.wiki/w/Bee_(mob)), or www.example.org!")).toEqual(["https://minecraft.wiki/w/Bee_(mob)", "https://www.example.org/"]);
    expect(urls("join discord.gg/abc123")).toEqual(["https://discord.gg/abc123"]);
    expect(urls("my code is wisp-7k2m-9qxa-4f2p, come")).toEqual([inviteLink("WISP-7K2M-9QXA-4F2P")]);
  });

  it("leave every word as it was", () => {
    for (const text of ["hi", "", "a https://a.example/b?c=d#e, and www.b.example", "https://x@evil.example no", "1234-5678-9012"]) expect(back(text)).toBe(text);
  });

  it("never pretend: other schemes and names in front of the site are just text", () => {
    expect(urls("javascript:alert(1) file:///etc/passwd https://youtube.com@evil.example/x http://localhost/x")).toEqual([]);
    expect(siteOf("https://www.example.org/a")).toBe("example.org");
    // A Cyrillic letter that looks like an "a".
    expect(siteOf(urls("https://ex\u0430mple.org")[0])).toBe("xn--exmple-4nf.org");
  });
});

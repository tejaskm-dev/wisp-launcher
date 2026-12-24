import { describe, expect, it } from "vitest";
import { missingAddress, onPhone, phonesNote, playerLabel, playitWorks, retryIn } from "./describe";

describe("playitWorks", () => {
  it("is off for a link playit.gg forgot, which stays saved", () => {
    expect(playitWorks({ builtIn: true, linked: true, problem: null })).toBe(true);
    expect(playitWorks({ builtIn: true, linked: true, problem: "playit.gg doesn't know this computer any more" })).toBe(false);
    expect(playitWorks({ builtIn: true, linked: false, problem: null })).toBe(false);
    expect(playitWorks({ builtIn: false, linked: true, problem: null })).toBe(false);
    expect(playitWorks(null)).toBe(false);
  });
});

describe("retryIn", () => {
  it("counts down in seconds, then in minutes when it's far", () => {
    expect(retryIn(10_000, 0)).toBe("Trying again in 10 seconds");
    expect(retryIn(10_000, 9_400)).toBe("Trying again in 1 second");
    expect(retryIn(300_000, 0)).toBe("Trying again in 5 minutes");
    // Never a time that has passed.
    expect(retryIn(10_000, 12_000)).toBe("Trying again now…");
  });
});

describe("missingAddress", () => {
  const linked = { builtIn: true, linked: true, problem: null };
  const server = { addressAsking: false, addressProblem: null, accountFull: false };

  it("never says it's on its way once playit turned it down", () => {
    expect(missingAddress({ ...server, addressProblem: "playit.gg answered in a way this Wisp doesn't follow" }, linked)).toBe("stuck");
    // Trying again in the background doesn't hide it.
    expect(missingAddress({ ...server, addressAsking: true, addressProblem: "playit.gg answered in a way this Wisp doesn't follow" }, linked)).toBe("stuck");
    expect(missingAddress({ ...server, addressAsking: true }, linked)).toBe("asking");
  });

  it("sends you to make room when the account is full", () => {
    expect(missingAddress({ ...server, addressAsking: true, addressProblem: "Your playit account has room for 4 addresses", accountFull: true }, linked)).toBe("full");
  });

  it("offers to make one that was never made", () => {
    expect(missingAddress(server, linked)).toBe("missing");
    expect(missingAddress({ ...server, addressWentTo: "Survival" }, linked)).toBe("given");
  });

  it("asks for the link first", () => {
    expect(missingAddress({ ...server, addressProblem: "anything" }, { ...linked, linked: false })).toBe("setup");
    expect(missingAddress(server, null)).toBe("setup");
  });
});

describe("phonesNote", () => {
  const note = (software: "paper" | null, loader: "vanilla" | "fabric" | "neoforge" | "quilt", version: string) => phonesNote({ software, loader, version }, "26.3");
  it("says which servers take phones, and what to pick instead", () => {
    expect(note("paper", "vanilla", "26.4.1")).toContain("up to Minecraft 26.3 for now");
    expect(note("paper", "vanilla", "26.3.1")).toContain("whatever version");
    expect(note("paper", "vanilla", "1.21.11")).toContain("whatever version");
    expect(note("paper", "vanilla", "1.20.4")).toContain("1.20.5");
    expect(note("paper", "vanilla", "1.20.6")).toContain("whatever version");
    expect(note(null, "vanilla", "26.3")).toContain("Paper");
    expect(note(null, "fabric", "26.3")).toContain("can join too on Minecraft 26.3");
    expect(note(null, "fabric", "26.4.1")).toContain("not this one");
    expect(note(null, "quilt", "26.3")).toContain("can't join a Quilt server");
  });
});

describe("playerLabel", () => {
  it("shows phone players by their gamertag", () => {
    expect(playerLabel(".Mr_Fox")).toBe("Mr Fox");
    expect(playerLabel("Mr_Fox")).toBe("Mr_Fox");
    expect([onPhone(".Mr_Fox"), onPhone("Mr_Fox")]).toEqual([true, false]);
  });
});

import { describe, expect, it } from "vitest";
import { bestHome } from "../components/discover/collectionFit";
import type { CollectionProject } from "../data/types";
import { modrinthLink } from "./modrinthLink";

describe("modrinthLink", () => {
  it("reads collections and projects, however they were copied", () => {
    expect(modrinthLink("https://modrinth.com/collection/dUkkAx2x")).toEqual({ kind: "collection", id: "dUkkAx2x" });
    expect(modrinthLink(" modrinth.com/collection/dUkkAx2x/mods?s=1 ")).toEqual({ kind: "collection", id: "dUkkAx2x" });
    expect(modrinthLink("https://www.modrinth.com/mod/sodium/versions#top")).toEqual({ kind: "project", id: "sodium" });
  });
  it("leaves everything else to the search", () => {
    for (const text of ["sodium", "modrinth.com", "https://notmodrinth.com/collection/abc", "https://modrinth.com/user/jellysquid3", "https://modrinth.com/collection/../x"]) {
      expect(modrinthLink(text)).toBeNull();
    }
  });
});

describe("bestHome", () => {
  const mod = (loaders: string[], gameVersions: string[]): CollectionProject => ({ id: Math.random().toString(), title: "", description: "", projectType: "mod", iconUrl: null, downloads: 0, loaders, gameVersions });
  it("picks where most of it runs, and the newest of equals", () => {
    const both = ["fabric", "neoforge"];
    expect(bestHome([mod(both, ["26.3", "26.4"]), mod(["fabric"], ["26.3", "26.4"]), mod(both, ["26.3", "26.4", "26.4-rc-1"])])).toEqual({ loader: "fabric", gameVersion: "26.4", fits: 3 });
    expect(bestHome([mod(both, ["26.3", "26.4"]), mod(both, ["26.3"])])).toEqual({ loader: "fabric", gameVersion: "26.3", fits: 2 });
    expect(bestHome([mod(["fabric"], ["1.21.9", "1.21.10"])])?.gameVersion).toBe("1.21.10");
    expect(bestHome([])).toBeNull();
  });
});

import { describe, expect, it } from "vitest";
import type { ServerSummary } from "../../data/types";
import { askable, toJoin } from "./address";

const server = (address: string, kind: ServerSummary["kind"]): ServerSummary => ({ address, kind, name: address, icon: null, instanceIds: ["one"], lastPlayed: null });

describe("servers in the lists", () => {
  const all = [server("play.example.net", "listed"), server("127.0.0.1:50001", "through-wisp"), server("127.0.0.1:25565", "hosted-here")];

  it("leaves out the ones hosted here, which have a card of their own", () => {
    expect(toJoin(all).map((one) => one.address)).toEqual(["play.example.net", "127.0.0.1:50001"]);
  });

  it("doesn't ask one only Wisp can reach who's online", () => {
    expect(askable(all)).toEqual(["play.example.net", "127.0.0.1:25565"]);
  });
});

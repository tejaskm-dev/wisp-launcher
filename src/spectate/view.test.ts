import { describe, expect, it } from "vitest";
import page from "../../phone/spectate/spectate.html?raw";
// @ts-expect-error A plain script, without types.
import { madeFrom } from "../../scripts/phone-spectate.mjs";
import phone from "./phone.ts?raw";
import { skyAt, visible } from "./view";
import { WorldView } from "./view";
import view from "./view.ts?raw";

describe("the world view", () => {
  it("is light at noon, dim at midnight and never goes dark in one step", () => {
    const bright = (time: number) => skyAt("minecraft:overworld", time).day.reduce((sum, part) => sum + part, 0);
    expect(bright(6000)).toBeGreaterThan(2.8);
    expect(bright(18000)).toBeLessThan(1.3);
    for (let time = 0; time < 24000; time += 100) expect(Math.abs(bright(time) - bright((time + 100) % 24000))).toBeLessThan(0.2);
  });

  it("skips chunks that are behind the one looking", () => {
    // Looking along -z from the middle, as a camera does with nothing turned.
    const lens = new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, -1, -1, 0, 0, -0.2, 0]);
    expect(visible(lens, -8, -10, -60, 20)).toBe(true);
    expect(visible(lens, -8, -10, 40, 20)).toBe(false);
    expect(visible(lens, 400, -10, -60, 20)).toBe(false);
  });

  it("is the one the phone apps carry (pnpm phone:spectate)", () => {
    expect(page).toContain(madeFrom(view, phone));
  });
});

/** Somebody running at 5.6 blocks a second, heard of over a connection that comes and goes. */
function run(late: () => number) {
  const parts = WorldView.prototype as unknown as { keepTime(now: unknown, at: number): void; walk(now: number, dt: number): void };
  const figure = { from: { at: [0, 64, 0], turn: [0, 0] }, to: { at: [0, 64, 0], turn: [0, 0] }, since: 0, at: [0, 64, 0], turn: [0, 0], body: 0, stride: 0, speed: 0, trail: [] as [number, number[], number[]][] };
  const self = { watch: { newest: -1, heard: 0, gap: 120, shown: 0 }, figures: new Map([["Alex", figure]]) };
  const steps: [number, number[], number[]][] = [];
  let answer = 0;
  let clock = 10_000;
  const speeds: number[] = [];
  for (let frame = 0; frame < 60 * 12; frame++) {
    clock += 1000 / 60;
    const server = clock - 7000;
    while (!steps.length || steps.at(-1)![0] + 100 <= server) {
      const when = steps.length ? steps.at(-1)![0] + 100 : server;
      steps.push([when, [(when / 1000) * 5.6, 64, 0], [0, 0]]);
    }
    if (clock >= answer) {
      answer = clock + late();
      const trail = steps.slice(-12);
      figure.trail.push(...trail.filter(([when]) => when > (figure.trail.at(-1)?.[0] ?? -1)));
      figure.trail.splice(0, Math.max(0, figure.trail.length - 60));
      parts.keepTime.call(self, { players: [{ trail }] }, clock);
    }
    const was = figure.at[0];
    parts.walk.call(self, clock, 1 / 60);
    // Once it has found out how slow the way is.
    if (frame > 60 * 6) speeds.push((figure.at[0] - was) * 60);
  }
  return { slowest: Math.min(...speeds), quickest: Math.max(...speeds), behind: (clock - 7000 - self.watch.shown) / 1000 };
}

describe("players on the move", () => {
  it("run evenly, a moment behind", () => {
    let turn = 0;
    const near = run(() => 95 + (turn++ % 4) * 12);
    expect(near.slowest).toBeGreaterThan(4.5);
    expect(near.quickest).toBeLessThan(6.7);
    expect(near.behind).toBeLessThan(0.4);
  });

  it("run evenly over a slow connection too", () => {
    let turn = 0;
    const far = run(() => 250 + (turn++ % 5) * 60);
    expect(far.slowest).toBeGreaterThan(4);
    expect(far.quickest).toBeLessThan(7.2);
    expect(far.behind).toBeLessThan(1.2);
  });
});

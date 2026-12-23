import { describe, expect, it } from "vitest";
import page from "../../phone/spectate/spectate.html?raw";
// @ts-expect-error A plain script, without types.
import { madeFrom } from "../../scripts/phone-spectate.mjs";
import phone from "./phone.ts?raw";
import { skyAt, visible } from "./view";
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

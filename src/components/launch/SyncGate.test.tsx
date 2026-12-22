import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { LaunchCheck } from "../../data/types";
import { NOW, world } from "../../test/sync";
import { SyncGate } from "./SyncGate";

function open(check: Partial<LaunchCheck>, settles = true) {
  const on = { onResolve: vi.fn(), onPlay: vi.fn(), onRetry: vi.fn(), onCancel: vi.fn() };
  const gate = { instanceId: "survival", instanceName: "Survival", folder: "iCloud Drive", check: { conflicts: [], inUse: null, waiting: 0, ...check } } as unknown as Parameters<typeof SyncGate>[0]["gate"];
  render(<SyncGate gate={gate} now={NOW} settles={settles} {...on} />);
  return { user: userEvent.setup(), ...on };
}

const buttons = () => screen.getAllByRole("button").map((button) => button.getAttribute("aria-label") ?? button.textContent);

describe("before you play", () => {
  it("never offers to play a world whose update was cut off", async () => {
    const conflict = world("Frostpeak", { kind: "conflict", hereAt: NOW, choices: [{ commit: "c", device: "Desktop PC", at: NOW }] });
    const { user, onRetry, onPlay } = open({ unfinished: [world("Cherry Hills")], conflicts: [conflict], inUse: "Desktop PC", waiting: 3 });
    expect(screen.getByRole("dialog", { name: "Finishing Cherry Hills" })).toBeTruthy();
    expect(buttons()).toEqual(["Close", "Not now", "Try again"]);
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(onRetry).toHaveBeenCalled();
    expect(onPlay).not.toHaveBeenCalled();
  });

  it("says what kept the newest copy away, and what playing now means", async () => {
    const { user, onRetry, onPlay } = open({ failed: [world("Cherry Hills", { kind: "failed", message: "The disk is full.", advice: "Make some room, then try again." })], inUse: "Desktop PC" });
    expect(screen.getByRole("dialog", { name: "Couldn't bring the newest Cherry Hills" })).toBeTruthy();
    expect(screen.getByText("The disk is full. Make some room, then try again.")).toBeTruthy();
    expect(screen.getByText(/carries on from this computer's older copy\. If the two end up different, Wisp keeps both\. Desktop PC is also playing Survival/)).toBeTruthy();
    expect(buttons()).toEqual(["Close", "Play anyway", "Try again"]);
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(onRetry).toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Play anyway" }));
    expect(onPlay).toHaveBeenCalled();
  });

  it("lists each when several couldn't come, and mentions them beside a choice", () => {
    const failed = [world("Cherry Hills", { kind: "failed", message: "It's locked." }), world("Frostpeak", { kind: "failed", message: "It's damaged." })];
    open({ failed });
    expect(screen.getByRole("dialog", { name: "Couldn't bring the newest Cherry Hills and Frostpeak" })).toBeTruthy();
    expect(screen.getAllByRole("listitem").map((item) => item.textContent)).toEqual(["Cherry HillsIt's locked.", "FrostpeakIt's damaged."]);
  });

  it("still says so when a world has to be chosen first", () => {
    open({ failed: [world("Frostpeak", { kind: "failed", message: "It's locked." })], conflicts: [world("Cherry Hills", { kind: "conflict", hereAt: NOW, choices: [{ commit: "c", device: "Desktop PC", at: NOW }] })] });
    expect(screen.getByRole("dialog", { name: "Choose which Cherry Hills to play" })).toBeTruthy();
    expect(screen.getByText(/Wisp also couldn't bring the newest Frostpeak\./)).toBeTruthy();
  });

  it("makes sense when both computers have the same copy", () => {
    open({ inUse: "Desktop PC" });
    expect(screen.getByText("Desktop PC is playing it right now. If you both play the same world, you'll have two versions of it.")).toBeTruthy();
    expect(buttons()).toEqual(["Close", "Not now", "Play anyway"]);
  });

  it("tells the truth about playing the older copy", async () => {
    const { user, onPlay } = open({ waiting: 3 });
    expect(screen.getByText(/the one played last wins/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Play the older copy" }));
    expect(onPlay).toHaveBeenCalled();
  });

  it("says Wisp will ask, when it's set to", () => {
    open({ inUse: "Desktop PC" }, false);
    expect(screen.getByText(/Wisp asks which copy to keep/)).toBeTruthy();
  });
});

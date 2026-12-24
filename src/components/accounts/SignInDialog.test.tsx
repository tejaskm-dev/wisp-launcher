import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Account, SignInProgress, SignInStopped } from "../../data/types";
import { SignInDialog } from "./SignInDialog";

const app = vi.hoisted(() => ({ start: vi.fn(), cancel: vi.fn(), open: vi.fn() }));
vi.mock("../../data/api", () => ({ signInWithMicrosoft: app.start, cancelSignIn: app.cancel, openExternal: app.open }));

const NOTCH: Account = { id: "1", name: "Notch", uuid: "1", kind: "microsoft" };

/** Opened, with a sign-in the test moves along itself. */
async function begin() {
  const going = {} as { say: (stage: SignInProgress["stage"]) => void; done: (account: Account) => void; stop: (why: SignInStopped) => void };
  app.start.mockImplementation(
    (onProgress: (progress: SignInProgress) => void) =>
      new Promise<Account>((done, stop) => Object.assign(going, { say: (stage: SignInProgress["stage"]) => onProgress({ stage, page: "https://page" }), done, stop })),
  );
  const onClose = vi.fn();
  const onSignedIn = vi.fn();
  const user = userEvent.setup();
  render(<SignInDialog open onClose={onClose} onSignedIn={onSignedIn} />);
  expect(app.start).not.toHaveBeenCalled();
  await user.click(screen.getByRole("button", { name: "Continue in browser" }));
  return { user, going, onClose, onSignedIn };
}

const now = () => document.querySelector("[aria-current=step]")?.textContent;

describe("signing in with Microsoft", () => {
  beforeEach(() => vi.clearAllMocks());

  it("goes through the three doors and hands over the account", async () => {
    const { user, going, onClose, onSignedIn } = await begin();
    act(() => going.say("browser"));
    expect(now()).toBe("Microsoft");
    await user.click(screen.getByRole("button", { name: /Open it again/ }));
    expect(app.open).toHaveBeenCalledWith("https://page");
    act(() => going.say("minecraft"));
    expect(now()).toBe("Minecraft");
    expect(screen.queryByRole("button", { name: /Open it again/ })).toBeNull();
    await act(async () => going.done(NOTCH));
    expect(onSignedIn).toHaveBeenCalledWith(NOTCH);
    expect(onClose).toHaveBeenCalled();
    expect(app.cancel).not.toHaveBeenCalled();
  });

  it("shows which door is shut, and doesn't offer to knock again while Mojang hasn't approved Wisp", async () => {
    const { going, onSignedIn } = await begin();
    act(() => going.say("minecraft"));
    await act(async () => going.stop({ kind: "not-approved", message: "Mojang hasn't approved Wisp yet." }));
    expect(screen.getByRole("alert").textContent).toContain("hasn't approved Wisp");
    expect(screen.getByText("Minecraft").textContent).toContain("stopped here");
    expect(screen.getByText("Xbox").textContent).toContain("done");
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
    expect(onSignedIn).not.toHaveBeenCalled();
  });

  it("sends you where a problem can be put right", async () => {
    const { user, going } = await begin();
    act(() => going.say("minecraft"));
    await act(async () => going.stop({ kind: "no-name", message: "No player name yet." }));
    await user.click(screen.getByRole("button", { name: "Open minecraft.net" }));
    expect(app.open).toHaveBeenCalledWith("https://www.minecraft.net");
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });

  it("stops the sign-in when you cancel", async () => {
    const { user, going, onClose } = await begin();
    act(() => going.say("browser"));
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(app.cancel).toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
  });
});

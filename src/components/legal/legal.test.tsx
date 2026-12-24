import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { LEGAL, legalDocument } from "../../data/legal";
import { closeLegal, closeReport, report } from "../../state/legal";
import { AgreeLine } from "./LegalText";
import LegalWindows from "./LegalWindows";

const app = vi.hoisted(() => ({ open: vi.fn(() => Promise.resolve()), block: vi.fn(() => Promise.resolve()) }));
vi.mock("../../data/api", () => ({ openExternal: app.open, blockFriend: app.block }));

function setup() {
  closeLegal();
  closeReport();
  // After user-event, which puts a clipboard of its own there.
  const user = userEvent.setup();
  render(
    <>
      <AgreeLine to="friends" />
      <LegalWindows />
    </>,
  );
  return user;
}

describe("the policy and the terms", () => {
  beforeEach(() => vi.clearAllMocks());

  it("open from where you agree to them, and lead to each other", async () => {
    const user = setup();
    await user.click(screen.getByRole("button", { name: "terms of service" }));
    const dialog = await screen.findByRole("dialog", { name: "Terms of service" });
    for (const { title } of legalDocument("terms").sections) expect(within(dialog).getByRole("heading", { name: title })).toBeTruthy();
    await user.click(within(dialog).getByRole("radio", { name: "Privacy policy" }));
    expect(await screen.findByRole("dialog", { name: "Privacy policy" })).toBeTruthy();
    await user.click(screen.getAllByRole("button", { name: LEGAL.contact })[0]);
    expect(app.open).toHaveBeenCalledWith(`mailto:${LEGAL.contact}`);
  });
});

describe("reporting someone", () => {
  beforeEach(() => vi.clearAllMocks());

  it("waits for a reason, blocks them and writes the email", async () => {
    const user = setup();
    report({ name: "Mossy", key: "npub1mossy", canBlock: true, message: { text: "give me your password", at: 0 } });
    const write = await screen.findByRole("button", { name: "Write the email" });
    expect(write.hasAttribute("disabled")).toBe(true);
    await user.click(screen.getByRole("radio", { name: "Scam, spam or viruses" }));
    await user.type(screen.getByRole("textbox"), "Third time today");
    await user.click(write);
    expect(app.block).toHaveBeenCalledWith("npub1mossy");
    const [url] = app.open.mock.calls[0] as unknown as [string];
    expect(url.startsWith(`mailto:${LEGAL.contact}?`)).toBe(true);
    expect(decodeURIComponent(url)).toContain("give me your password");
    expect(decodeURIComponent(url)).toContain("Third time today");
    expect(await screen.findByText(/Mossy is blocked/)).toBeTruthy();
  });

  it("leaves them unblocked when asked to, and offers no blocking for a player it can't block", async () => {
    const user = setup();
    report({ name: "Mossy", key: "npub1mossy", canBlock: true });
    await user.click(await screen.findByRole("switch", { name: /Block Mossy too/ }));
    await user.click(screen.getByRole("radio", { name: "Something else" }));
    await user.click(screen.getByRole("button", { name: "Write the email" }));
    expect(app.block).not.toHaveBeenCalled();
    await user.click(await screen.findByRole("button", { name: "Done" }));
    report({ name: "Alex", server: "Afterworld" });
    await screen.findByRole("dialog", { name: "Report Alex" });
    expect(screen.queryByRole("switch")).toBeNull();
  });
});

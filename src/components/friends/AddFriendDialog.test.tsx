import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as preview from "../../data/friendsPreview";
import type { SocialView } from "../../data/types";
import { AddFriendDialog } from "./AddFriendDialog";

vi.mock("../../data/api", async () => {
  const fake = await import("../../data/friendsPreview");
  return { lookUpFriend: (code: string) => fake.lookUp(code), addFriend: (code: string) => fake.add(code), findFriendsByName: (name: string) => fake.findByName(name) };
});

async function open() {
  preview.reset();
  const social: SocialView = await preview.view();
  const onAdded = vi.fn();
  const onClose = vi.fn();
  render(<AddFriendDialog open onClose={onClose} social={social} onAdded={onAdded} />);
  return { user: userEvent.setup(), onAdded, onClose };
}

/** Opened on the friend code side. */
async function setup() {
  const opened = await open();
  await opened.user.click(screen.getByRole("radio", { name: "Friend code" }));
  return { ...opened, input: screen.getByRole("textbox", { name: "Their friend code" }) as HTMLInputElement };
}

const send = () => screen.getByRole("button", { name: /Send request|Accept their request/ }) as HTMLButtonElement;

describe("adding a friend", () => {
  beforeEach(() => preview.reset());

  it("tidies the code as it's typed and counts what's left", async () => {
    const { user, input } = await setup();
    await user.type(input, "k7m29q");
    expect(input.value).toBe("K7M2-9Q");
    expect(screen.getByText("6 more to go.")).toBeTruthy();
    expect(send().disabled).toBe(true);
  });

  it("shows who a code belongs to before sending, then sends with the note", async () => {
    const { user, input, onAdded, onClose } = await setup();
    await user.type(input, "abcdefghjkmn");
    expect(await screen.findByText("Fern")).toBeTruthy();
    expect(send().disabled).toBe(false);
    await user.type(screen.getByRole("textbox", { name: "A note (optional)" }), "from the server");
    await user.click(send());
    expect(onAdded).toHaveBeenCalledWith(expect.objectContaining({ outgoing: expect.arrayContaining([expect.objectContaining({ profile: expect.objectContaining({ name: "Fern" }) })]) }), "Fern");
    expect(onClose).toHaveBeenCalled();
  });

  it("won't send to yourself", async () => {
    const { user, input } = await setup();
    await user.type(input, "K7M2-9QXA-4F2P");
    expect(await screen.findByText("That's your own code.")).toBeTruthy();
    expect(send().disabled).toBe(true);
  });

  it("says plainly when nobody has a code, or it's a server's code", async () => {
    const { user, input } = await setup();
    await user.type(input, "0000AAAABBBB");
    expect(await screen.findByText(/Nobody has 0000-AAAA-BBBB yet/)).toBeTruthy();
    expect(send().disabled).toBe(true);
    await user.clear(input);
    await user.type(input, "WISP-ABCD-EFGH-JKMN");
    expect(screen.getByText(/That's a server's join code/)).toBeTruthy();
  });

  it("copies your own code to share", async () => {
    const { user } = await setup();
    const writeText = vi.spyOn(navigator.clipboard, "writeText");
    await user.click(screen.getByRole("button", { name: "Copy code" }));
    expect(writeText).toHaveBeenCalledWith("K7M2-9QXA-4F2P");
    expect(await screen.findByText("Copied")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Copy link" }));
    expect(writeText).toHaveBeenCalledWith("https://wisp-site-ashen.vercel.app/invite/#K7M2-9QXA-4F2P");
  });
});

describe("finding a friend by Minecraft name", () => {
  beforeEach(() => preview.reset());

  it("opens on the name, and finds who goes by it", async () => {
    const { user, onAdded, onClose } = await open();
    const input = screen.getByRole("textbox", { name: "Their Minecraft name" });
    await user.type(input, "@Fern");
    expect(await screen.findByText("Fern")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Add" }));
    expect(onAdded).toHaveBeenCalledWith(expect.objectContaining({ outgoing: expect.arrayContaining([expect.objectContaining({ code: expect.stringContaining("npub1fern") })]) }), "Fern");
    expect(onClose).toHaveBeenCalled();
  });

  it("calls out two players under one name, each with their friend code", async () => {
    const { user } = await open();
    await user.type(screen.getByRole("textbox", { name: "Their Minecraft name" }), "steve");
    expect(await screen.findByText(/2 players go by steve on Wisp/)).toBeTruthy();
    const people = within(screen.getByRole("list", { name: "Players with that name" })).getAllByRole("listitem");
    expect(people).toHaveLength(2);
    expect(people.every((person) => /[0-9A-Z]{4}-[0-9A-Z]{4}-[0-9A-Z]{4}/.test(person.textContent ?? ""))).toBe(true);
  });

  it("says when nobody goes by it, and that a friend or you can't be added again", async () => {
    const { user } = await open();
    const input = screen.getByRole("textbox", { name: "Their Minecraft name" });
    await user.type(input, "Nobody_here");
    expect(await screen.findByText(/Ask them for their friend code/)).toBeTruthy();
    await user.clear(input);
    await user.type(input, "Juniper");
    expect(await screen.findByText("You're already friends.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Add" })).toBeNull();
    await user.clear(input);
    await user.type(input, "Tess");
    expect(await screen.findByText("That's your own code.")).toBeTruthy();
  });

  it("won't search for what can't be a name, and hands a code to the code side", async () => {
    const { user } = await open();
    const input = screen.getByRole("textbox", { name: "Their Minecraft name" });
    await user.type(input, "no!");
    expect(screen.getByText(/letters, numbers, spaces and underscores/)).toBeTruthy();
    await user.clear(input);
    await user.click(input);
    await user.paste("K7M2-9QXA-4F2P");
    expect((screen.getByRole("textbox", { name: "Their friend code" }) as HTMLInputElement).value).toBe("K7M2-9QXA-4F2P");
  });
});

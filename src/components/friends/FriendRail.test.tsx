import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as preview from "../../data/friendsPreview";
import type { SocialView } from "../../data/types";
import { FriendRail } from "./FriendRail";

vi.mock("../../data/api", async () => {
  const fake = await import("../../data/friendsPreview");
  return {
    setFriendFavorite: (code: string, favorite: boolean) => fake.edit(code, { favorite }),
    setFriendMuted: (code: string, muted: boolean) => fake.edit(code, { muted }),
    removeFriend: (code: string) => fake.remove(code),
    blockFriend: (code: string) => fake.block(code),
    unblockFriend: vi.fn(),
    setAvailability: vi.fn(),
    setStatusText: vi.fn(),
  };
});

const NOW = Date.now();

async function setup(change?: (social: SocialView) => void) {
  preview.reset(NOW);
  const social: SocialView = await preview.view();
  change?.(social);
  const handlers = {
    onSelect: vi.fn(),
    onAddFriend: vi.fn(),
    onNewGroup: vi.fn(),
    onJoin: vi.fn(),
    act: vi.fn(async (_label: string, work: () => Promise<SocialView>) => (await work(), true)),
  };
  render(<FriendRail social={social} selected={{ kind: "home" }} busy={null} now={NOW} joining={false} {...handlers} />);
  return { user: userEvent.setup(), social, ...handlers };
}

const row = (name: string) => screen.getAllByRole("button").find((button) => button.getAttribute("aria-haspopup") === "menu" && button.textContent?.includes(name))!;

describe("the friends list", () => {
  beforeEach(() => preview.reset(NOW));

  it("lets you join a friend's server straight from their row", async () => {
    const { user, social, onJoin, onSelect } = await setup();
    await user.click(screen.getByRole("button", { name: "Join Cozy Isles" }));
    const juniper = social.friends.find((friend) => friend.name === "Juniper")!;
    expect(onJoin).toHaveBeenCalledWith(juniper.code, expect.objectContaining({ id: "cozy-isles" }));
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("lists every group, and always offers a new one", async () => {
    const { user, onSelect, onNewGroup } = await setup((social) => {
      social.groups = [...social.groups, { ...social.groups[0], id: "second", name: "Nether run", picture: null }];
    });
    const groups = within(screen.getByRole("region", { name: "Groups" })).getAllByRole("button");
    expect(groups.map((group) => group.textContent)).toEqual([expect.stringContaining("Sunday builders"), expect.stringContaining("Nether run")]);
    expect(groups[0].textContent).toContain("Juniper: yes!! bringing the tea");
    await user.click(groups[1]);
    expect(onSelect).toHaveBeenCalledWith({ kind: "party", id: "second" });
    await user.click(screen.getByRole("button", { name: "New group" }));
    expect(onNewGroup).toHaveBeenCalledOnce();
  });

  it("opens a menu on right-click with what you can do with them", async () => {
    const { user, act } = await setup();
    fireEvent.contextMenu(row("Arlo"), { clientX: 120, clientY: 200 });
    const menu = screen.getByRole("menu", { name: "Arlo" });
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Message", "Add to favourites", "Mute alerts", "Copy friend code", "Remove friend", "Block", "Report"]);
    await user.click(within(menu).getByRole("menuitem", { name: "Add to favourites" }));
    expect(act).toHaveBeenCalledWith(expect.stringContaining("favorite-"), expect.any(Function), "Couldn't change it");
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("walks the menu with the keyboard and closes on Escape", async () => {
    const { user } = await setup();
    fireEvent.contextMenu(row("Arlo"), { clientX: 120, clientY: 200 });
    expect(document.activeElement?.textContent).toBe("Message");
    await user.keyboard("{ArrowDown}");
    expect(document.activeElement?.textContent).toBe("Add to favourites");
    await user.keyboard("{ArrowUp}{ArrowUp}");
    expect(document.activeElement?.textContent).toBe("Report");
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("asks before removing someone", async () => {
    const { user, act } = await setup();
    fireEvent.contextMenu(row("Arlo"), { clientX: 120, clientY: 200 });
    await user.click(screen.getByRole("menuitem", { name: "Remove friend" }));
    expect(screen.getByText("Remove Arlo?")).toBeTruthy();
    expect(act).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Remove" }));
    expect(act).toHaveBeenCalledWith(expect.stringContaining("remove-"), expect.any(Function), "Couldn't remove them");
  });

  it("answers the keyboard: / searches, Alt+Down steps through chats, the shortcut adds one", async () => {
    const { user, onSelect, onAddFriend } = await setup();
    await user.keyboard("/");
    expect(document.activeElement).toBe(screen.getByPlaceholderText("Search friends"));
    (document.activeElement as HTMLElement).blur();
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    expect(onSelect).toHaveBeenCalledWith({ kind: "party", id: "sunday" });
    await user.keyboard("{Control>}{Shift>}A{/Shift}{/Control}");
    expect(onAddFriend).toHaveBeenCalled();
  });

  it("opens the first match on Enter in the search", async () => {
    const { user, onSelect } = await setup();
    await user.type(screen.getByPlaceholderText("Search friends"), "mik{Enter}");
    expect(onSelect).toHaveBeenCalledWith({ kind: "friend", code: expect.stringContaining("npub1mika") });
  });
});

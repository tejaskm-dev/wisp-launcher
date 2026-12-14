import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as preview from "../../data/friendsPreview";
import type { NotificationList } from "../../data/types";
import * as api from "../../data/api";
import { BellIcon, NotificationCenter, runSocialAction } from "./NotificationCenter";

vi.mock("../../data/api", () => ({ acceptFriend: vi.fn(() => Promise.resolve()), declineFriend: vi.fn(() => Promise.resolve()), joinParty: vi.fn(() => Promise.resolve()) }));

const NOW = new Date(2026, 11, 13, 15, 0).getTime();

function setup(list: NotificationList) {
  const handlers = {
    onOpen: vi.fn(),
    onRead: vi.fn(),
    onReadAll: vi.fn(),
    onDismiss: vi.fn(),
    onClear: vi.fn(),
    onAction: vi.fn(() => Promise.resolve()),
    onSettings: vi.fn(),
  };
  render(<NotificationCenter list={list} now={NOW} {...handlers} />);
  return { user: userEvent.setup(), ...handlers };
}

describe("the notification centre", () => {
  let list: NotificationList;
  beforeEach(async () => {
    preview.reset(NOW);
    list = await preview.notifications();
  });

  it("puts what's new above what's been seen, with how many are new", () => {
    setup(list);
    expect(screen.getByText("3 new")).toBeTruthy();
    const fresh = screen.getByRole("region", { name: "New" });
    const earlier = screen.getByRole("region", { name: "Earlier" });
    expect(within(fresh).getByText("Wren wants to be friends")).toBeTruthy();
    expect(within(fresh).getByText("Juniper (2)")).toBeTruthy();
    expect(within(earlier).getByText("Survival SMP stopped")).toBeTruthy();
  });

  it("shows only unread under Unread, and says when everything's been seen", async () => {
    const { user } = setup(list);
    await user.click(screen.getByRole("tab", { name: "Unread" }));
    expect(screen.queryByText("Survival SMP stopped")).toBeNull();
    expect(screen.getByText("Wren wants to be friends")).toBeTruthy();

    const seen = await preview.markAllRead();
    render(<NotificationCenter list={seen} now={NOW} onOpen={vi.fn()} onRead={vi.fn()} onReadAll={vi.fn()} onDismiss={vi.fn()} onClear={vi.fn()} onAction={vi.fn()} onSettings={vi.fn()} />);
    const [, second] = screen.getAllByRole("tab", { name: "Unread" });
    await user.click(second);
    expect(screen.getByText("All caught up")).toBeTruthy();
  });

  it("answers a request from the panel without opening it", async () => {
    const { user, onAction, onOpen } = setup(list);
    const request = screen.getByText("Wren wants to be friends").closest("li")!;
    await user.click(within(request).getByRole("button", { name: "Accept" }));
    expect(onAction).toHaveBeenCalledWith(expect.objectContaining({ id: "x2" }), { kind: "accept-friend", code: expect.stringContaining("npub1wren") });
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("goes to where it happened on a click or Enter", async () => {
    const { user, onOpen } = setup(list);
    await user.click(screen.getByText("Juniper (2)"));
    expect(onOpen).toHaveBeenLastCalledWith(expect.objectContaining({ id: "x1" }));
    screen.getByText("Survival SMP stopped").closest<HTMLElement>("[role=button]")!.focus();
    await user.keyboard("{Enter}");
    expect(onOpen).toHaveBeenLastCalledWith(expect.objectContaining({ id: "x4" }));
  });

  it("marks one read, dismisses one, marks all read, clears, and opens its settings", async () => {
    const { user, onRead, onDismiss, onReadAll, onClear, onSettings, onOpen } = setup(list);
    const message = screen.getByText("Juniper (2)").closest("li")!;
    await user.click(within(message).getByRole("button", { name: "Mark as read" }));
    expect(onRead).toHaveBeenCalledWith("x1");
    await user.click(within(message).getByRole("button", { name: "Dismiss" }));
    expect(onDismiss).toHaveBeenCalledWith("x1");
    await user.click(screen.getByRole("button", { name: "Mark all as read" }));
    await user.click(screen.getByRole("button", { name: "Clear all" }));
    await user.click(screen.getByRole("button", { name: "Notification settings" }));
    expect([onReadAll, onClear, onSettings].map((handler) => handler.mock.calls.length)).toEqual([1, 1, 1]);
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("is quiet when there's nothing, with nothing to mark or clear", () => {
    setup({ items: [], unread: 0 });
    expect(screen.getByText("All quiet")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Mark all as read" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Clear all" }) as HTMLButtonElement).disabled).toBe(true);
  });
});

describe("the bell", () => {
  it("counts what's new, up to 9+", () => {
    const { rerender, container } = render(<BellIcon unread={0} />);
    expect(container.textContent).toBe("");
    rerender(<BellIcon unread={3} />);
    expect(container.textContent).toBe("3");
    rerender(<BellIcon unread={42} />);
    expect(container.textContent).toBe("9+");
  });
});

describe("answering from a notification", () => {
  it("accepts and declines in place; joins go on to the Friends page", async () => {
    expect(await runSocialAction({ kind: "accept-friend", code: "npub1a" })).toBe("done");
    expect(api.acceptFriend).toHaveBeenCalledWith("npub1a");
    expect(await runSocialAction({ kind: "decline-friend", code: "npub1b" })).toBe("done");
    expect(api.declineFriend).toHaveBeenCalledWith("npub1b");
    expect(await runSocialAction({ kind: "join-party", partyId: "build-night" })).toBe("open-friends");
    expect(api.joinParty).toHaveBeenCalledWith("build-night");
    expect(await runSocialAction({ kind: "join-server", code: "npub1c", serverId: "isles" })).toBe("open-friends");
    expect(await runSocialAction({ kind: "open-chat", conversation: "friend:npub1c" })).toBe("open-friends");
  });
});

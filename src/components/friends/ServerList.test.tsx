import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as preview from "../../data/friendsPreview";
import type { ServerChatSummary } from "../../data/types";
import type { Selection } from "./selection";
import { ServerList, type ServerDoes } from "./ServerList";

async function setup(change: (servers: ServerChatSummary[]) => ServerChatSummary[] = (servers) => servers) {
  const servers = change(await preview.serverChats());
  const does = { setMuted: vi.fn(), forget: vi.fn(), openPage: vi.fn(), joinOf: vi.fn(() => null) } satisfies ServerDoes;
  const onSelect = vi.fn<(selection: Selection) => void>();
  const view = render(<ServerList servers={servers} count={servers.length} expanded onExpand={() => {}} selected={{ kind: "home" }} onSelect={onSelect} does={does} />);
  return { user: userEvent.setup(), servers, does, onSelect, view };
}

const row = (name: string) => screen.getByText(name).closest("li") as HTMLElement;

describe("the servers you're in", () => {
  beforeEach(() => preview.reset(Date.now()));

  it("lists each one with its unread count and what was last said", async () => {
    const { user, onSelect } = await setup();
    expect(within(screen.getByRole("region", { name: "Servers" })).getAllByRole("listitem").length).toBe(8);
    expect(row("Survival SMP").textContent).toContain("3");
    expect(row("Survival SMP").textContent).toContain("Alex: found a stronghold!!");
    expect(row("Creative plots").textContent).toContain("Stopped");
    await user.click(within(row("Cozy Isles")).getByRole("button"));
    expect(onSelect).toHaveBeenCalledWith({ kind: "server", conversation: preview.SERVERS.junipers });
  });

  it("is nothing at all when you're in none", async () => {
    await setup(() => []);
    expect(screen.queryByRole("region", { name: "Servers" })).toBeNull();
  });

  it("asks before removing one, over the whole page", async () => {
    const { user, does, view } = await setup();
    await user.pointer({ keys: "[MouseRight]", target: within(row("Lanternfall")).getByRole("button") });
    await user.click(await screen.findByRole("menuitem", { name: "Remove from the list" }));
    const dialog = await screen.findByRole("dialog", { name: "Remove Lanternfall?" });
    // Inside the list it would be trapped in its column.
    expect(view.container.contains(dialog)).toBe(false);
    expect(does.forget).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));
    expect(does.forget).toHaveBeenCalledWith(expect.objectContaining({ name: "Lanternfall" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("doesn't offer to remove one of your own", async () => {
    const { user, does } = await setup();
    await user.pointer({ keys: "[MouseRight]", target: within(row("Survival SMP")).getByRole("button") });
    expect(await screen.findByRole("menuitem", { name: "Open its page" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "Remove from the list" })).toBeNull();
    await user.click(screen.getByRole("menuitem", { name: "Mute alerts" }));
    expect(does.setMuted).toHaveBeenCalledWith(expect.objectContaining({ name: "Survival SMP" }), true);
  });
});

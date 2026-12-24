import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as preview from "../../data/friendsPreview";
import type { PartyView, SocialView } from "../../data/types";
import { GroupDialog, type Grouping } from "./GroupDialog";
import { InviteDialog, type Inviting } from "./InviteDialog";
import { GroupPane } from "./ProfilePane";
import type { Act } from "./useSocial";

const api = vi.hoisted(() => ({ createParty: vi.fn(), editParty: vi.fn(), inviteToParty: vi.fn(), leaveParty: vi.fn(), putOutOfParty: vi.fn() }));
vi.mock("../../data/api", () => ({ ...api, getHostedServers: vi.fn(async () => []) }));
vi.mock("../../state/AppContext", () => ({ useApp: () => ({ notify: vi.fn() }) }));

const NOW = Date.now();

function Page({ social: first, grouping, inviting, onMade = vi.fn() }: { social: SocialView; grouping?: Grouping; inviting?: Inviting; onMade?: (id: string) => void }) {
  const [social, setSocial] = useState(first);
  const act: Act = async (_label, work) => (setSocial(await work()), true);
  return (
    <>
      <GroupDialog grouping={grouping ?? null} onClose={() => {}} social={social} busy={null} act={act} faceOf={() => null} onMade={onMade} />
      <InviteDialog inviting={inviting ?? null} onClose={() => {}} social={social} act={act} now={NOW} />
    </>
  );
}

const pane = (group: Partial<PartyView>, base: PartyView) =>
  render(<GroupPane group={{ ...base, ...group }} busy={null} act={vi.fn(async (_label, work) => (await work(), true))} faceOf={() => null} onInvite={() => {}} onEdit={() => {}} onLeft={() => {}} />);

describe("groups", () => {
  beforeEach(() => {
    preview.reset(NOW);
    vi.clearAllMocks();
    api.createParty.mockImplementation((name: string) => preview.createParty(name));
    api.editParty.mockImplementation((id: string, name: string, picture: string | null, open: boolean) => preview.change((view) => (view.groups = view.groups.map((group) => (group.id === id ? { ...group, name, picture, open } : group)))));
    for (const same of [api.inviteToParty, api.leaveParty, api.putOutOfParty]) same.mockImplementation(() => preview.view());
  });

  it("makes another one beside the ones you're in, and says which it is", async () => {
    const onMade = vi.fn();
    const user = userEvent.setup();
    render(<Page social={await preview.view()} grouping={{ kind: "new" }} onMade={onMade} />);
    const make = screen.getByRole("button", { name: "Make the group" });
    expect((make as HTMLButtonElement).disabled).toBe(true);
    await user.type(screen.getByLabelText("Name"), "Nether run");
    await user.click(screen.getByRole("button", { name: "Ghost with a map" }));
    await user.click(make);
    const now = await preview.view();
    const made = now.groups.find((group) => group.name === "Nether run")!;
    expect(now.groups).toHaveLength(2);
    expect(made.picture).toBe("map");
    expect(onMade).toHaveBeenCalledWith(made.id);
  });

  it("invites a friend to whichever group, or to a new one", async () => {
    const user = userEvent.setup();
    const social = await preview.view();
    const sable = social.friends.find((friend) => friend.name === "Sable")!;
    render(<Page social={social} inviting={{ kind: "friend", code: sable.code }} />);
    const row = screen.getByText("Sunday builders").closest("li")!;
    await user.click(within(row).getByRole("button", { name: "Invite" }));
    expect(api.inviteToParty).toHaveBeenLastCalledWith(sable.code, "sunday");
    await user.click(screen.getByRole("button", { name: "Make and invite" }));
    expect(api.createParty).toHaveBeenCalledWith("Tess and Sable");
    const made = (await preview.view()).groups.find((group) => group.name === "Tess and Sable")!;
    expect(api.inviteToParty).toHaveBeenLastCalledWith(sable.code, made.id);
  });

  it("only lets who leads it invite, when they've set it so", async () => {
    const social = await preview.view();
    social.groups[0].open = false;
    render(<Page social={social} inviting={{ kind: "party", id: "sunday" }} />);
    expect(screen.getByText("Only Juniper can invite people here. Ask them to bring your friend in.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Invite/ })).toBeNull();
  });

  it("says what happens to it before you leave", async () => {
    const user = userEvent.setup();
    const [group] = (await preview.view()).groups;
    const first = pane({}, group);
    await user.click(screen.getByRole("button", { name: "Leave the group" }));
    expect(screen.getByText(/someone in it has to invite you/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Take .* out/ })).toBeNull();
    first.unmount();

    const second = pane({ leading: true, nextLeader: "Arlo" }, group);
    await user.click(screen.getByRole("button", { name: "Take Mika out of the group" }));
    await user.click(screen.getByRole("button", { name: "Take out" }));
    expect(api.putOutOfParty).toHaveBeenCalledWith("sunday", group.membersShown.find((member) => member.name === "Mika")!.code);
    await user.click(screen.getByRole("button", { name: "Leave the group" }));
    expect(screen.getByText(/Arlo leads it from then on/)).toBeTruthy();
    second.unmount();

    pane({ leading: true, nextLeader: null }, group);
    await user.click(screen.getByRole("button", { name: "Leave the group" }));
    expect(screen.getByText(/It ends for everyone/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Leave" }));
    expect(api.leaveParty).toHaveBeenCalledWith("sunday");
  });
});

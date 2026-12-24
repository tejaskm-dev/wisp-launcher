import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as preview from "../../data/friendsPreview";
import type { Friend } from "../../data/types";
import { ChatView } from "./ChatView";

vi.mock("../../data/api", async () => {
  const fake = await import("../../data/friendsPreview");
  return {
    getChat: (conversation: string) => fake.chat(conversation),
    sendChat: (conversation: string, text: string, replyTo: string | null) => fake.send(conversation, text, replyTo),
    retryChat: async (conversation: string, id: string) => (await fake.chat(conversation)).map((message) => (message.id === id ? { ...message, delivery: "sent" as const } : message)),
    deleteChatMessage: (conversation: string, id: string) => fake.deleteMessage(conversation, id),
    onChat: () => () => {},
    onTyping: () => () => {},
    sendTyping: vi.fn(() => Promise.resolve()),
    setOpenConversation: vi.fn(() => Promise.resolve()),
  };
});

// Noon today: the sample chat's "yesterday" messages sit a day and a few hours back, so near
// midnight a real clock would put them two days back.
const NOW = new Date().setHours(12, 0, 0, 0);

async function setup({ closed = null, unreadAtOpen = 0 }: { closed?: string | null; unreadAtOpen?: number } = {}) {
  preview.reset(NOW);
  const social = await preview.view();
  const juniper = social.friends.find((friend: Friend) => friend.profile.name === "Juniper")!;
  const conversation = `friend:${juniper.code}` as const;
  const handlers = { onJoinServer: vi.fn(), onJoinParty: vi.fn(), onReport: vi.fn(), onFailed: vi.fn() };
  render(
    <ChatView
      conversation={conversation}
      me={preview.ME}
      nameOf={(code) => (code === juniper.code ? "Juniper" : "You")}
      faceOf={() => null}
      closed={closed}
      header={<h2>Juniper</h2>}
      placeholder="Message Juniper"
      now={NOW}
      unreadAtOpen={unreadAtOpen}
      {...handlers}
    />,
  );
  await screen.findByText("bring wood");
  return { user: userEvent.setup(), juniper, box: screen.queryByRole("textbox", { name: "Message" }) as HTMLTextAreaElement, ...handlers };
}

describe("a conversation", () => {
  beforeEach(() => preview.reset(NOW));

  it("shows the day lines, a reply's quote, and the invite as a card that joins", async () => {
    const { user, juniper, onJoinServer } = await setup();
    expect(screen.getByText("Yesterday")).toBeTruthy();
    expect(screen.getByText("Today")).toBeTruthy();
    expect(screen.getAllByText("server's up, the mods download by themselves").length).toBe(2);
    await user.click(screen.getByRole("button", { name: /Join/ }));
    expect(onJoinServer).toHaveBeenCalledWith(juniper.code, expect.objectContaining({ id: "cozy-isles" }));
  });

  it("sends on Enter, and Shift+Enter starts a new line instead", async () => {
    const { user, box } = await setup();
    await user.type(box, "first line{Shift>}{Enter}{/Shift}second");
    expect(box.value).toBe("first line\nsecond");
    expect(screen.queryByText(/first line/, { selector: "div" })).toBeNull();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(box.value).toBe(""));
    expect((await preview.chat(`friend:${(await preview.view()).friends[0].code}`)).at(-1)?.text).toBe("first line\nsecond");
  });

  it("lets a new message rise in, but not the ones already there when it opened", async () => {
    const { user, box } = await setup();
    expect(document.querySelectorAll(".bubble-in").length).toBe(0);
    await user.type(box, "bringing the boat{Enter}");
    const sent = await screen.findByText("bringing the boat");
    expect(sent.closest(".bubble-in")).not.toBeNull();
    expect(screen.getByText("bring wood").closest(".bubble-in")).toBeNull();
  });

  it("won't send nothing, or more than the limit", async () => {
    const { user, box } = await setup();
    const sendButton = screen.getByRole("button", { name: "Send" }) as HTMLButtonElement;
    expect(sendButton.disabled).toBe(true);
    await user.type(box, "   ");
    expect(sendButton.disabled).toBe(true);
    await user.clear(box);
    await user.click(box);
    await user.paste("x".repeat(1001));
    expect(sendButton.disabled).toBe(true);
    expect(screen.getByText("-1")).toBeTruthy();
  });

  it("offers to send again what didn't go", async () => {
    const { user } = await setup();
    expect(screen.getByText("Not sent")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(screen.queryByText("Not sent")).toBeNull());
    expect(screen.getByText("is the nether portal still by spawn?")).toBeTruthy();
  });

  it("drops what didn't go, if you'd rather", async () => {
    const { user } = await setup();
    await user.click(screen.getByRole("button", { name: "Delete it" }));
    await waitFor(() => expect(screen.queryByText("is the nether portal still by spawn?")).toBeNull());
    expect(screen.queryByText("Not sent")).toBeNull();
  });

  it("replies to a message, and Esc drops the reply", async () => {
    const { user, box } = await setup();
    const bubble = screen.getByText("bring wood").closest("div.group\\/bubble") as HTMLElement;
    await user.click(bubble.querySelector<HTMLButtonElement>("button[aria-label=Reply]")!);
    expect(screen.getByText(/Replying to/)).toBeTruthy();
    box.focus();
    await user.keyboard("{Escape}");
    expect(screen.queryByText(/Replying to/)).toBeNull();
  });

  it("marks where the unread messages start", async () => {
    await setup({ unreadAtOpen: 2 });
    const items = screen.getAllByRole("listitem");
    const marker = items.findIndex((item) => item.getAttribute("aria-label") === "New messages");
    expect(marker).toBeGreaterThan(-1);
    expect(items.slice(marker + 1).some((item) => item.textContent?.includes("server's up"))).toBe(true);
    expect(items.slice(0, marker).some((item) => item.textContent?.includes("server's up, the mods download by themselves") && !item.textContent?.includes("on my way"))).toBe(false);
  });

  it("has no marker when everything was read", async () => {
    await setup();
    expect(screen.queryByLabelText("New messages")).toBeNull();
  });

  it("can't be written in when closed, and says why", async () => {
    await setup({ closed: "Turn Friends on to write" });
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.queryByRole("button", { name: "Send" })).toBeNull();
    expect(screen.getByText("Turn Friends on to write")).toBeTruthy();
  });

  it("reports what somebody else wrote, never your own message", async () => {
    const { user, juniper, onReport } = await setup();
    const buttons = screen.getAllByRole("button", { name: "Report" });
    await user.click(buttons[0]);
    expect(onReport).toHaveBeenCalledWith(expect.objectContaining({ from: juniper.code }));
    const theirs = (await preview.chat(`friend:${juniper.code}`)).filter((message) => message.from === juniper.code && !message.kind);
    expect(buttons).toHaveLength(theirs.length);
  });
});

describe("a server's chat", () => {
  beforeEach(() => preview.reset(NOW));

  async function open(conversation: keyof typeof preview.SERVERS, first: string, onSilence?: (from: string) => void) {
    preview.reset(NOW);
    const key = preview.SERVERS[conversation];
    const server = (await preview.serverChats()).find((candidate) => candidate.conversation === key)!;
    const handlers = { onJoinServer: vi.fn(), onJoinParty: vi.fn(), onReport: vi.fn(), onFailed: vi.fn() };
    render(
      <ChatView
        conversation={server.conversation}
        me="me"
        nameOf={(from) => (from === "me" ? "Tess" : from.slice("mc:".length))}
        faceOf={() => null}
        group
        server
        closed={server.canSend ? null : server.why}
        notice={server.notice}
        onSilence={onSilence}
        header={<h2>{server.name}</h2>}
        placeholder={`Message ${server.name}`}
        now={NOW}
        {...handlers}
      />,
    );
    await screen.findByText(first);
    return { user: userEvent.setup(), key, ...handlers };
  }

  it("shows who said what, and what came from Wisp", async () => {
    await open("mine", "wasn't me");
    expect(screen.getAllByText("Steve").length).toBeGreaterThan(0);
    expect(screen.getByText("following along from Wisp, my game's still downloading the mods").closest("li")!.textContent).toContain("from Wisp");
    expect(screen.getByText("wasn't me").closest("li")!.textContent).not.toContain("from Wisp");
    // The game's chat has no replies.
    expect(screen.queryByRole("button", { name: "Reply" })).toBeNull();
  });

  it("puts what you write in it, one line at a time", async () => {
    const { user, key } = await open("mine", "wasn't me");
    const box = screen.getByRole("textbox", { name: "Message" }) as HTMLTextAreaElement;
    await user.type(box, "on my{Shift>}{Enter}{/Shift}way");
    expect(box.value).not.toContain("\n");
    await user.keyboard("{Enter}");
    await waitFor(async () => expect((await preview.chat(key)).at(-1)).toMatchObject({ from: "me", text: "on my way", viaWisp: true }));
  });

  it("takes no more than the game does", async () => {
    const { user } = await open("mine", "wasn't me");
    const box = screen.getByRole("textbox", { name: "Message" });
    await user.click(box);
    await user.paste("x".repeat(257));
    expect((screen.getByRole("button", { name: "Send" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("says why a message didn't go, and offers to send it again", async () => {
    await open("junipers", "is the lighthouse lit yet?");
    expect(screen.getByText(/Juniper's Wisp didn't answer/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Send again" })).toBeTruthy();
  });

  it("can't be written in on a server Wisp doesn't host, and says so", async () => {
    await open("playing", "ty!!");
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.getByText(/only the game can write in it/)).toBeTruthy();
  });

  it("says when the host's Wisp isn't passing the chat on", async () => {
    await open("silent", "the gate's open till ten");
    expect(screen.getAllByRole("status").some((line) => line.textContent?.includes("isn't passing this chat on"))).toBe(true);
  });

  it("lets a host stop someone writing from Wisp, but only on what came from Wisp", async () => {
    const onSilence = vi.fn();
    const { user } = await open("mine", "wasn't me", onSilence);
    const stops = screen.getAllByRole("button", { name: /writing from Wisp/ });
    expect(stops.length).toBe(1);
    await user.click(stops[0]);
    expect(onSilence).toHaveBeenCalledWith("mc:Juniper");
  });
});

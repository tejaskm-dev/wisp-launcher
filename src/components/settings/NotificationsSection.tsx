import { BellRing, MonitorSmartphone, Users } from "lucide-react";
import { useEffect, useState } from "react";
import { getSocial, isDesktop, setFindableByName, setReadReceipts, setShareActivity, setSocialEnabled, testDesktopNotification } from "../../data/api";
import type { NotificationPrefs, SocialView } from "../../data/types";
import { useApp } from "../../state/AppContext";
import { Panel } from "../ui/Page";
import { Toggle } from "../ui/Toggle";
import { Divider, Note, type SectionProps } from "./parts";

const KINDS: { key: keyof NotificationPrefs; label: string; description: string }[] = [
  { key: "friendRequests", label: "Friend requests", description: "Someone asks to be friends, or accepts your request." },
  { key: "messages", label: "Messages", description: "A friend writes, to you or in a group. Muted friends never alert." },
  { key: "invites", label: "Invites", description: "A friend invites you to their server or a group." },
  { key: "servers", label: "Your servers", description: "Someone joins a server you host, or it stops unexpectedly." },
  { key: "friendActivity", label: "Friends coming online", description: "A friend opens Wisp or starts hosting. Off by default: it can get busy." },
];

/** Settings, Notifications: what alerts you, and how it reaches you. Everything still lands in the bell. */
export function NotificationsSection({ settings, update }: SectionProps) {
  const { notify } = useApp();
  const prefs = settings.notifications;
  const set = (key: keyof NotificationPrefs, value: boolean) => update((current) => ({ notifications: { ...current.notifications, [key]: value } }));
  const test = async () => {
    try {
      await testDesktopNotification();
    } catch (failure: unknown) {
      notify({ tone: "info", title: "Couldn't show one", body: failure instanceof Error ? failure.message : String(failure) });
    }
  };

  return (
    <>
      <Panel title="What alerts you" icon={<BellRing size={19} aria-hidden="true" />} description="Turned off, it still waits quietly in the bell: nothing gets lost.">
        {KINDS.map((kind, index) => (
          <div key={kind.key}>
            {index > 0 && <Divider />}
            <Toggle label={kind.label} description={kind.description} checked={prefs[kind.key]} onChange={(value) => set(kind.key, value)} />
          </div>
        ))}
      </Panel>

      <Panel title="How it reaches you" icon={<MonitorSmartphone size={19} aria-hidden="true" />}>
        <Toggle label="Desktop notifications" description="When Wisp is in the background, your system shows them. In front, they pop up inside Wisp." checked={prefs.desktop} onChange={(value) => set("desktop", value)} />
        <Divider />
        <Toggle label="Quiet while playing" description="While Minecraft runs, only invites and messages get through; the rest waits in the bell." checked={prefs.quietWhilePlaying} onChange={(value) => set("quietWhilePlaying", value)} />
        <Divider />
        <Toggle label="Sound" description="Desktop notifications play your system's sound." checked={prefs.sound} onChange={(value) => set("sound", value)} />
        <div className="pt-3">
          <button
            type="button"
            onClick={() => void test()}
            disabled={!isDesktop}
            className="h-9 rounded-full border border-cream/15 px-4 text-[13px] font-bold text-cream-300 transition-colors enabled:hover:border-cream/35 enabled:hover:text-cream disabled:opacity-35"
          >
            Send a test notification
          </button>
          <Note>On macOS the first one asks for permission. If nothing shows, check System Settings, Notifications, Wisp.</Note>
        </div>
      </Panel>

      <FriendsPrivacy />
    </>
  );
}

/** Friends' own switches, which live with the friends state rather than in settings. */
function FriendsPrivacy() {
  const [social, setSocial] = useState<SocialView | null>(null);
  useEffect(() => {
    getSocial().then(setSocial, () => setSocial(null));
  }, []);
  if (!social?.enabled) return null;
  const change = (work: Promise<SocialView>) => work.then(setSocial, () => {});
  return (
    <Panel title="Friends" icon={<Users size={19} aria-hidden="true" />}>
      <Toggle label="Read receipts" description="Friends see when you've read their messages, and you see when they've read yours." checked={social.readReceipts} onChange={(value) => void change(setReadReceipts(value))} />
      <Divider />
      <Toggle
        label="Let people find me by my Minecraft name"
        description={social.minecraftName ? `Anyone who types ${social.minecraftName} in Add a friend finds you and can send a request. Off, only your friend code finds you.` : "Anyone who types your Minecraft name in Add a friend finds you and can send a request. Off, only your friend code finds you."}
        checked={social.findableByName}
        onChange={(value) => void change(setFindableByName(value))}
      />
      <Divider />
      <Toggle label="Share what I'm playing" description="Friends see your instance and world. Off, they only see that you're playing." checked={social.shareActivity} onChange={(value) => void change(setShareActivity(value))} />
      <Divider />
      <Toggle label="Friends" description="Turned off, Wisp stops talking to the relays. Your friends list stays for when you turn it back on." checked={social.enabled} onChange={(value) => void change(setSocialEnabled(value))} />
    </Panel>
  );
}

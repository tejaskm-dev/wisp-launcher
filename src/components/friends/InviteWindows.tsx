import { ExternalLink } from "lucide-react";
import { useEffect, useState } from "react";
import { getSocial, onInvite, openExternal, setSocialEnabled } from "../../data/api";
import type { SocialView } from "../../data/types";
import { invitesTo, siteOf } from "../../lib/links";
import { useApp } from "../../state/AppContext";
import { closeInvite, closeLink, openInvite, useInviteWindows } from "../../state/invites";
import { JoinCodeDialog } from "../hosting/JoinCodeDialog";
import { AgreeLine } from "../legal/LegalText";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { AddFriendDialog } from "./AddFriendDialog";
import { failureText } from "./useSocial";

/**
 * What links open, over any page: who an invite is from or which server it's for (nothing is sent or
 * joined until you say so there), and where a stranger's link goes before the browser gets it.
 */
export default function InviteWindows() {
  const { code, link } = useInviteWindows();
  // The invite Wisp was opened with, and any opened while it runs.
  useEffect(() => onInvite(openInvite), []);
  // They keep what they showed while they close.
  const [shown, setShown] = useState(code);
  if (code && code !== shown) setShown(code);
  const [site, setSite] = useState(link);
  if (link && link !== site) setSite(link);

  return (
    <>
      {shown && invitesTo(shown) === "server" && <JoinCodeDialog key={shown} open={code === shown} onClose={closeInvite} code={shown} />}
      {shown && invitesTo(shown) === "friend" && <FriendInvite key={shown} open={code === shown} onClose={closeInvite} code={shown} />}
      <Dialog
        open={link !== null}
        onClose={closeLink}
        title={`Open ${site ? siteOf(site) : "this link"}?`}
        description="Someone on the server wrote this link. Only open it if you know where it goes."
        footer={
          <>
            <Button variant="secondary" onClick={closeLink}>
              Cancel
            </Button>
            <Button
              icon={ExternalLink}
              onClick={() => {
                if (site) void openExternal(site).catch(() => {});
                closeLink();
              }}
            >
              Open in browser
            </Button>
          </>
        }
      >
        <p className="ui-well max-h-32 overflow-y-auto break-all rounded-2xl bg-ink-900/50 px-4 py-3 font-mono text-[13px] leading-relaxed text-cream-300">{site}</p>
      </Dialog>
    </>
  );
}

/** A friend's link: who they are and a request to send, or turning Friends on first. */
function FriendInvite({ open, onClose, code }: { open: boolean; onClose: () => void; code: string }) {
  const { notify } = useApp();
  const [social, setSocial] = useState<SocialView | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [turning, setTurning] = useState(false);
  useEffect(() => {
    let active = true;
    getSocial().then(
      (found) => active && setSocial(found),
      (failure: unknown) => active && setProblem(failureText(failure)),
    );
    return () => {
      active = false;
    };
  }, []);

  if (social?.enabled) {
    return (
      <AddFriendDialog
        open={open}
        onClose={onClose}
        social={social}
        code={code}
        onAdded={(_, name) => notify({ tone: "success", title: `Request sent to ${name}`, body: "You'll get a note in the bell when they accept." })}
      />
    );
  }
  if (!social && !problem) return null;
  const turnOn = async () => {
    setTurning(true);
    try {
      setSocial(await setSocialEnabled(true));
    } catch (failure: unknown) {
      setProblem(failureText(failure));
    } finally {
      setTurning(false);
    }
  };
  return (
    <Dialog
      open={open}
      onClose={onClose}
      title="Someone wants to be friends"
      description="Friends is off. Turn it on to see who this link is from, chat with them and join their servers."
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            Not now
          </Button>
          {social && (
            <Button disabled={turning} onClick={() => void turnOn()}>
              {turning ? "Turning it on…" : "Turn on Friends"}
            </Button>
          )}
        </>
      }
    >
      {problem ? <p className="rounded-2xl bg-coral/10 px-4 py-3 text-sm leading-relaxed text-cream-300">{problem}</p> : <AgreeLine to="friends" />}
    </Dialog>
  );
}

import { Check, Copy, Smartphone, Sparkles, Users } from "lucide-react";
import { useEffect, useState } from "react";
import { createInstance, getVersions, openExternal, setSocialEnabled } from "../../data/api";
import type { VersionList } from "../../data/types";
import { PHONE_APP_PAGE } from "../../lib/links";
import { useApp } from "../../state/AppContext";
import { AgreeLine } from "../legal/LegalText";
import { useSocial } from "../friends/useSocial";
import { BringOver } from "../launchers/BringOver";
import { useLookArt } from "../modern/art";
import { LinkCode, useCompanion, useLinkCode } from "../settings/PhoneSection";
import { Button } from "../ui/Button";
import { Part, type StepProps } from "./Welcome";

/** What you already have, from every launcher on the computer, or a fresh start. */
export function StuffStep({ next }: StepProps) {
  const { home } = useApp();
  const has = (home?.instances.length ?? 0) > 0;
  return (
    <Part title="Bring your stuff" note="Pick the launchers you used before. Their worlds, mods and settings become instances in Wisp." done={has} next={next}>
      <BringOver canOpen={false} />
      {!has && <Fresh />}
    </Part>
  );
}

/** Nothing to bring: the newest Minecraft, ready to play, in one click. */
function Fresh() {
  const { refreshHome } = useApp();
  const [versions, setVersions] = useState<VersionList | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    getVersions().then(
      (found) => active && setVersions(found),
      () => undefined,
    );
    return () => {
      active = false;
    };
  }, []);
  if (!versions) return null;
  const make = async () => {
    setBusy(true);
    setProblem(null);
    try {
      await createInstance({ name: `Minecraft ${versions.latestRelease}`, gameVersion: versions.latestRelease, loader: "vanilla", loaderVersion: null, icon: null });
      await refreshHome();
    } catch (failure) {
      setProblem(failure instanceof Error ? failure.message : String(failure));
      setBusy(false);
    }
  };
  return (
    <div className="ui-well mt-6 flex items-center gap-4 rounded-2xl bg-cream/4 px-5 py-4">
      <div className="min-w-0 flex-1">
        <p className="text-[15px] font-semibold">Starting fresh?</p>
        <p className={problem ? "text-[13px] leading-relaxed text-coral" : "text-[13px] leading-relaxed text-mute"}>{problem ?? `Get Minecraft ${versions.latestRelease}, the newest one, set up and ready to play.`}</p>
      </div>
      <Button variant="secondary" icon={Sparkles} disabled={busy} onClick={() => void make()}>
        {busy ? "Setting it up…" : "Set it up"}
      </Button>
    </div>
  );
}

/** Friends, and Wisp on a phone: both off until you say so. */
export function TogetherStep({ next }: StepProps) {
  const companion = useCompanion();
  return (
    <Part title="Play together" note="Both are up to you, and both are waiting in Wisp whenever you want them." done last next={next}>
      <div className={companion?.available ? "grid grid-cols-2 gap-4" : "grid"}>
        <FriendsCard />
        {companion?.available && <PhoneCard phones={companion.phones} />}
      </div>
    </Part>
  );
}

const CARD = "ui-well flex min-h-[300px] flex-col items-center justify-center gap-3.5 rounded-2xl bg-cream/4 p-5 text-center";

function FriendsCard() {
  const { social, busy, act } = useSocial();
  const art = useLookArt();
  const [copied, setCopied] = useState(false);
  const on = social?.enabled ?? false;
  const copy = () =>
    void navigator.clipboard.writeText(social?.friendCode ?? "").then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    });
  return (
    <div className={CARD}>
      <img src={on ? art.poses.wave : art.poses.pair} alt="" draggable={false} className="h-24 w-auto" />
      {on ? (
        <>
          <p className="text-[15px] font-semibold">This is your friend code</p>
          <p className="select-all font-mono text-lg font-bold tracking-wide text-cream">{social?.friendCode}</p>
          <Button variant="secondary" icon={copied ? Check : Copy} onClick={copy}>
            {copied ? "Copied" : "Copy it"}
          </Button>
        </>
      ) : (
        <>
          <p className="text-[15px] font-semibold">Friends</p>
          <p className="text-[13px] leading-relaxed text-mute">Chat, see who's on and join their worlds. You get a code to share, with no sign-up. Messages are encrypted and travel through public relays.</p>
          <Button icon={Users} variant="secondary" disabled={!social || busy !== null} onClick={() => void act("enable", () => setSocialEnabled(true), "Couldn't turn friends on")}>
            {busy ? "Connecting…" : "Turn on friends"}
          </Button>
          <AgreeLine to="friends" />
        </>
      )}
    </div>
  );
}

function PhoneCard({ phones }: { phones: Parameters<typeof useLinkCode>[1] }) {
  const [open, setOpen] = useState(false);
  const art = useLookArt();
  const link = useLinkCode(open, phones);
  const here = link.linked ?? (open ? undefined : phones[0]);
  if (open && !here) {
    return (
      <div className={CARD}>
        <LinkCode link={link} size={176} />
        <p className="text-[13px] leading-relaxed text-mute">
          Open Wisp on your phone and point it at this. No Wisp on it yet?{" "}
          <button type="button" onClick={() => void openExternal(PHONE_APP_PAGE)} className="font-bold text-cream underline-offset-4 hover:underline">
            Get the Android app
          </button>
        </p>
      </div>
    );
  }
  return (
    <div className={CARD}>
      <img src={here ? art.poses.tea : art.poses.search} alt="" draggable={false} className="h-24 w-auto" />
      <p className="text-[15px] font-semibold">{here ? `${here.name} is linked` : "Wisp on your phone"}</p>
      <p className="text-[13px] leading-relaxed text-mute">{here ? "Your servers and friends are on it now." : "Run your servers and talk to friends from anywhere, while this computer is on."}</p>
      {!here && (
        <Button icon={Smartphone} variant="secondary" onClick={() => setOpen(true)}>
          Link a phone
        </Button>
      )}
    </div>
  );
}

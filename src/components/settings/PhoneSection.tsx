import { Check, Copy, Download, RefreshCw, Smartphone } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { forgetCompanionCode, getCompanion, newCompanionCode, onCompanion, openExternal, unlinkCompanion } from "../../data/api";
import type { CompanionCode, CompanionView, LinkedPhone } from "../../data/types";
import { timeAgo } from "../../lib/format";
import { PHONE_APP_PAGE } from "../../lib/links";
import { useApp } from "../../state/AppContext";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { Panel } from "../ui/Page";
import { Skeleton } from "../ui/Skeleton";
import { Divider, Note } from "./parts";

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));

/** The linked phones, kept current. Null until known. */
export function useCompanion(): CompanionView | null {
  const [view, setView] = useState<CompanionView | null>(null);
  useEffect(() => {
    let active = true;
    const read = () => void getCompanion().then((found) => active && setView(found), () => undefined);
    read();
    const stop = onCompanion(read);
    return () => {
      active = false;
      stop();
    };
  }, []);
  return view;
}

/** Settings, Phone: link the Wisp phone app with a code, see what's linked, and cut it off. */
export function PhoneSection() {
  const view = useCompanion();
  const [linking, setLinking] = useState(false);
  const [unlinking, setUnlinking] = useState<LinkedPhone | null>(null);
  const { notify } = useApp();
  const phones = view?.phones ?? [];
  const unlink = async (phone: LinkedPhone) => {
    setUnlinking(null);
    try {
      await unlinkCompanion(phone.id);
      notify({ tone: "success", title: `${phone.name} is unlinked`, body: "It can't reach this computer any more." });
    } catch (failure: unknown) {
      notify({ tone: "info", title: `Couldn't unlink ${phone.name}`, body: message(failure) });
    }
  };

  return (
    <Panel
      title="Wisp on your phone"
      icon={<Smartphone size={19} aria-hidden="true" />}
      description="Run your servers and talk to friends from your phone, wherever you are. This computer has to be on, with Wisp open."
    >
      {phones.map((phone) => (
        <div key={phone.id}>
          <div className="flex items-center gap-4 py-3.5">
            <span aria-hidden="true" className={phone.here ? "size-2 shrink-0 rounded-full bg-moss" : "size-2 shrink-0 rounded-full bg-cream/20"} />
            <div className="min-w-0 flex-1">
              <p className="truncate text-[15px] font-semibold">{phone.name}</p>
              <p className="truncate text-[13px] text-mute">
                {[phone.model !== phone.name && phone.model, phone.here ? "Wisp is open on it" : phone.lastSeen ? `Last here ${timeAgo(phone.lastSeen)}` : "Linked"].filter(Boolean).join(", ")}
              </p>
            </div>
            <Button variant="secondary" className="h-9 px-4 text-xs" onClick={() => setUnlinking(phone)}>
              Unlink
            </Button>
          </div>
          <Divider />
        </div>
      ))}
      <div className="flex flex-col items-start pt-3.5">
        <div className="flex flex-wrap gap-2.5">
          <Button icon={Smartphone} onClick={() => setLinking(true)}>
            {phones.length > 0 ? "Link another phone" : "Link a phone"}
          </Button>
          <Button variant="secondary" icon={Download} onClick={() => void openExternal(PHONE_APP_PAGE)}>
            Get the Android app
          </Button>
        </div>
        <Note>A linked phone can do everything with your servers that you can here, and writes to friends as you. Only link your own.</Note>
      </div>
      <LinkDialog open={linking} phones={phones} onClose={() => setLinking(false)} />
      <Dialog
        open={unlinking !== null}
        onClose={() => setUnlinking(null)}
        title={`Unlink ${unlinking?.name ?? "this phone"}?`}
        footer={
          <>
            <Button variant="secondary" onClick={() => setUnlinking(null)}>
              Keep it
            </Button>
            <Button onClick={() => unlinking && void unlink(unlinking)}>Unlink</Button>
          </>
        }
      >
        <p className="text-sm leading-relaxed text-mute">It's cut off right away. To use it again, link it with a new code.</p>
      </Dialog>
    </Panel>
  );
}

/**
 * A fresh code to scan, made while `open` and thrown away after: it works once, and `linked` is the
 * phone that used it.
 */
export function useLinkCode(open: boolean, phones: LinkedPhone[]) {
  const [code, setCode] = useState<CompanionCode | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [expired, setExpired] = useState(false);
  const before = useRef<Set<string>>(new Set());
  const known = useRef(phones);
  known.current = phones;

  const make = useCallback(() => {
    before.current = new Set(known.current.map((phone) => phone.id));
    setCode(null);
    setFailure(null);
    setExpired(false);
    newCompanionCode().then(setCode, (failed: unknown) => setFailure(message(failed)));
  }, []);

  useEffect(() => {
    if (!open) return;
    make();
    // A code nobody used stops working once this closes.
    return () => void forgetCompanionCode().catch(() => undefined);
  }, [open, make]);
  useEffect(() => {
    if (!open || !code) return;
    const timer = window.setTimeout(() => setExpired(true), Math.max(0, code.worksUntil - Date.now()));
    return () => window.clearTimeout(timer);
  }, [open, code]);

  const linked = open && code ? phones.find((phone) => !before.current.has(phone.id)) : undefined;
  return { code, failure, expired, linked, make };
}

/** The code itself, with what to do when it can't be made, has run out, or can't be scanned. */
export function LinkCode({ link, size = 264 }: { link: ReturnType<typeof useLinkCode>; size?: number }) {
  const { code, failure, expired, linked, make } = link;
  const [copied, setCopied] = useState(false);
  if (linked) {
    return (
      <div className="mx-auto grid size-24 place-items-center rounded-full bg-moss/12 text-moss-soft">
        <Check size={40} aria-hidden="true" />
      </div>
    );
  }
  return (
    <div className="flex flex-col items-center gap-4">
      {failure ? (
        <p className="rounded-xl bg-amber/8 p-3 text-sm leading-relaxed text-amber-soft">{failure}</p>
      ) : code ? (
        <div className="relative">
          {/* Dark on light with an empty edge, whatever the look: cameras need that. */}
          <svg role="img" aria-label="Code to scan" viewBox={`-4 -4 ${code.size + 8} ${code.size + 8}`} shapeRendering="crispEdges" className="rounded-2xl bg-[#fbf7ef]" style={{ width: size, height: size, opacity: expired ? 0.12 : 1 }}>
            <path d={code.path} fill="#14110d" />
          </svg>
          {expired && <p className="absolute inset-0 grid place-items-center text-sm font-bold">This code has run out</p>}
        </div>
      ) : (
        <div style={{ width: size, height: size }}>
          <Skeleton className="size-full rounded-2xl" />
        </div>
      )}
      {failure || expired ? (
        <Button icon={RefreshCw} onClick={make}>
          {failure ? "Try again" : "New code"}
        </Button>
      ) : (
        code && (
          <Button
            variant="secondary"
            icon={copied ? Check : Copy}
            onClick={() =>
              void navigator.clipboard.writeText(code.link).then(() => {
                setCopied(true);
                window.setTimeout(() => setCopied(false), 1500);
              })
            }
          >
            {copied ? "Copied" : "Copy as a link instead"}
          </Button>
        )
      )}
    </div>
  );
}

/** The code to scan. It works once: the dialog says so as soon as the phone is in. */
function LinkDialog({ open, phones, onClose }: { open: boolean; phones: LinkedPhone[]; onClose: () => void }) {
  const link = useLinkCode(open, phones);
  const { linked } = link;
  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={linked ? `${linked.name} is linked` : "Link your phone"}
      description={linked ? "Your servers and friends are on it now." : "Open Wisp on your phone and point it at this code. It works once, for ten minutes."}
      footer={linked ? <Button onClick={onClose}>Done</Button> : undefined}
    >
      <LinkCode link={link} />
    </Dialog>
  );
}

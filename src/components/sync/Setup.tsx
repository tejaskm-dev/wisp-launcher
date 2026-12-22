import { ArrowDown, ArrowUp, FolderPlus, HardDrive, History, LogIn, ShieldCheck, TriangleAlert } from "lucide-react";
import { openExternal } from "../../data/api";
import type { CloudFolder, FolderKind } from "../../data/types";
import { cn } from "../../lib/cn";
import { isMac } from "../../lib/platform";
import { Ghost } from "../brand/Ghost";
import { Button } from "../ui/Button";
import { Panel } from "../ui/Page";
import { Loading, Skeleton } from "../ui/Skeleton";
import { describePlan } from "./describe";
import { KIND_ICON, Notice, QuietButton, SURFACE } from "./parts";
import type { SyncSetup } from "./useSyncSetup";

/** The folder it will use and, in one line, what turning it on does (or why it can't). */
export function PlanLine({ setup, bare = false }: { setup: SyncSetup; bare?: boolean }) {
  const { folder, plan } = setup;
  if (!folder) return null;
  const Icon = KIND_ICON[folder.kind];
  const from = folder.existing?.devices ?? [];
  const blocked = plan.state === "ready" ? plan.plan.problem : null;
  return (
    <div className="flex flex-col gap-3">
      <div className={cn("ui-well flex items-center gap-3.5 rounded-[16px] bg-cream/4", bare ? "p-3" : "p-4")}>
        <span className={cn("grid shrink-0 place-items-center rounded-[12px] bg-cream/7 text-cream-300", bare ? "size-9" : "size-11")}>
          <Icon size={bare ? 18 : 21} strokeWidth={1.8} aria-hidden="true" />
        </span>
        <div className="min-w-0 flex-1">
          <p className="truncate text-[15px] font-bold" title={folder.path}>
            {folder.label}
          </p>
          <div aria-live="polite" className="text-[13px] leading-relaxed text-cream-400">
            {plan.state === "looking" ? (
              <span className="text-mute">Looking at what it would move…</span>
            ) : plan.state === "failed" ? (
              `Couldn't work out what it would move: ${plan.message}`
            ) : blocked ? (
              "Can't be used right now."
            ) : (
              describePlan(plan.plan, from)
            )}
          </div>
        </div>
      </div>
      {blocked && (
        <Notice role="alert">
          <span className="flex items-start gap-2.5">
            <TriangleAlert size={16} className="mt-0.5 shrink-0 text-coral" aria-hidden="true" />
            {blocked}
          </span>
        </Notice>
      )}
      {setup.failure && !blocked && (
        <Notice role="alert">
          <span className="font-bold text-cream">Sync didn't turn on.</span> {setup.failure}
        </Notice>
      )}
    </div>
  );
}

/** The one button, or a way to look again when it wouldn't work. */
export function TurnOn({ setup, size }: { setup: SyncSetup; size?: "md" | "lg" }) {
  const { folder, plan } = setup;
  if (!folder) return null;
  if (plan.state === "ready" && plan.plan.problem) {
    return (
      <Button variant="secondary" onClick={setup.lookAgain}>
        Look again
      </Button>
    );
  }
  return (
    <Button size={size} disabled={plan.state === "looking"} onClick={() => void setup.turnOn()}>
      Turn on with {folder.label}
    </Button>
  );
}

/** Signing in to a cloud without its app. Builds that can't do it say nothing about it. */
export function SignIns({ setup }: { setup: SyncSetup }) {
  if (setup.signIns.length === 0) return null;
  return (
    <div className="flex flex-wrap items-center gap-2">
      <span className="text-[13px] text-mute">No app?</span>
      {setup.signIns.map((provider) => (
        <QuietButton key={provider.kind} icon={LogIn} onClick={() => void setup.signIn(provider)}>
          Sign in to {provider.label}
        </QuietButton>
      ))}
    </div>
  );
}

/** Cloud apps Wisp can sync through once they're on this computer, and where to get each. */
const KNOWN_APPS: { kind: FolderKind; label: string; url: string }[] = [
  { kind: "icloud", label: "iCloud Drive", url: isMac ? "https://support.apple.com/guide/mac-help/use-icloud-drive-to-store-documents-mchle5a61431/mac" : "https://support.apple.com/en-us/103232" },
  { kind: "onedrive", label: "OneDrive", url: "https://www.microsoft.com/microsoft-365/onedrive/download" },
  { kind: "google-drive", label: "Google Drive", url: "https://www.google.com/drive/download/" },
  { kind: "dropbox", label: "Dropbox", url: "https://www.dropbox.com/install" },
];

/** No cloud app here: exactly what to do, the shortest way first. */
export function NoCloud({ setup }: { setup: SyncSetup }) {
  const steps = [
    isMac ? "Open System Settings, click your name, then iCloud, and turn on iCloud Drive. Or install one of the apps below." : "Install one of the apps below. Windows often has OneDrive already: open it from the Start menu.",
    "Sign in to it, the same account on each computer you play on.",
    "Come back to Wisp. It finds the folder by itself.",
  ];
  return (
    <div className="flex flex-col gap-4">
      <ol className="flex flex-col gap-2.5">
        {steps.map((step, index) => (
          <li key={step} className="flex items-start gap-3 text-sm leading-relaxed text-cream-300">
            <span aria-hidden="true" className="mt-px grid size-6 shrink-0 place-items-center rounded-full bg-cream/8 text-xs font-bold text-cream">
              {index + 1}
            </span>
            {step}
          </li>
        ))}
      </ol>
      <div className="flex flex-wrap items-center gap-2">
        {KNOWN_APPS.map((app) => (
          <QuietButton key={app.kind} icon={KIND_ICON[app.kind]} onClick={() => void openExternal(app.url)}>
            {isMac && app.kind === "icloud" ? "How to turn on iCloud Drive" : `Get ${app.label}`}
          </QuietButton>
        ))}
      </div>
      <SignIns setup={setup} />
      <div className="flex flex-wrap items-center gap-3 border-t border-cream/8 pt-4">
        <Button variant="secondary" icon={FolderPlus} onClick={() => void setup.pick()}>
          Choose a folder
        </Button>
        <span className="min-w-0 flex-1 basis-52 text-[13px] leading-relaxed text-mute">Any folder something else keeps in step works too: Syncthing, a network drive, a USB stick.</span>
      </div>
    </div>
  );
}

/** The sync page before sync is on: what it does, and one button that does it. */
export function SetupCard({ setup }: { setup: SyncSetup }) {
  const { folders, folder } = setup;
  const other = folder?.existing?.devices[0];
  const none = folders?.length === 0;
  const rest = folders?.filter((candidate) => candidate.path !== folder?.path) ?? [];
  return (
    <section aria-labelledby="sync-setup" className={cn(SURFACE, "relative flex flex-col gap-5")}>
      <div className="flex items-start gap-4">
        <div className="min-w-0 flex-1">
          <h2 id="sync-setup" className="ui-panel-title font-display text-[22px] font-bold tracking-[-0.01em]">
            {none ? "Wisp needs a cloud folder" : other ? `${other} already syncs here` : "Your worlds on every computer"}
          </h2>
          <p className="mt-1 max-w-[62ch] text-sm leading-relaxed text-mute">
            {none
              ? "It keeps your worlds in cloud storage you already have, and there's none on this computer yet."
              : other
                ? "Turn it on here too and both computers stay in step, with nothing to copy by hand."
                : "Wisp keeps them in your own cloud storage. There's no account to make, and you can switch folders later."}
          </p>
        </div>
        <Ghost size={52} floating className="hidden shrink-0 drop-shadow-[0_0_16px_rgba(244,238,228,0.25)] @lg:block" />
      </div>

      {folders === null ? (
        <Loading label="Looking for cloud folders" className="flex flex-col gap-4">
          <Skeleton className="h-[76px] rounded-[16px]" />
          <Skeleton className="h-14 w-64 rounded-full" />
        </Loading>
      ) : none ? (
        <NoCloud setup={setup} />
      ) : (
        <>
          <PlanLine setup={setup} />
          <div className="self-start">
            <TurnOn setup={setup} size="lg" />
          </div>
          <div role="group" aria-label="Other folders" className="flex flex-col gap-3 border-t border-cream/8 pt-4">
            <div className="flex flex-wrap items-center gap-2">
              <span className="mr-1 text-[13px] text-mute">Or keep it in</span>
              {rest.map((candidate) => (
                <FolderChoice key={candidate.path} folder={candidate} onChoose={() => setup.choose(candidate.path)} />
              ))}
              <QuietButton icon={FolderPlus} onClick={() => void setup.pick()}>
                Another folder…
              </QuietButton>
            </div>
            <SignIns setup={setup} />
          </div>
        </>
      )}
    </section>
  );
}

function FolderChoice({ folder, onChoose }: { folder: CloudFolder; onChoose: () => void }) {
  return (
    <QuietButton icon={KIND_ICON[folder.kind]} title={folder.path} onClick={onChoose}>
      {folder.label}
    </QuietButton>
  );
}

const HOW = [
  { icon: ArrowDown, title: "Before you play", text: "The newest copy comes here first, so you carry on where you stopped." },
  { icon: ArrowUp, title: "After you play", text: "What changed goes up by itself. Only the changes, so it's quick." },
  { icon: History, title: "Older versions stay", text: "Bring back how a world was, as a copy or in its place." },
  { icon: ShieldCheck, title: "Two copies never mix", text: "If a world changed on two computers, one is used and the other is kept." },
  { icon: HardDrive, title: "Only in your storage", text: "Nothing goes to Wisp's servers, and turning it off deletes nothing." },
];

/** What sync does, for someone deciding whether to turn it on. */
export function HowItWorks() {
  return (
    <Panel title="How it works" className="sync-surface @container">
      <ul className="mt-3 grid gap-4 @lg:grid-cols-2 @lg:gap-x-8">
        {HOW.map(({ icon: Icon, title, text }) => (
          <li key={title} className="flex items-start gap-3">
            <span className="grid size-8 shrink-0 place-items-center rounded-[10px] bg-cream/7 text-cream-300">
              <Icon size={16} aria-hidden="true" />
            </span>
            <span className="flex min-w-0 flex-col">
              <span className="text-sm font-bold">{title}</span>
              <span className="text-[13px] leading-relaxed text-mute">{text}</span>
            </span>
          </li>
        ))}
      </ul>
    </Panel>
  );
}

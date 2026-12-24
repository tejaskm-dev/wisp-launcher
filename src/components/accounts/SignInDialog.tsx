import { Check, Gamepad2, KeyRound, LoaderCircle, LogIn, Pickaxe, X, type LucideIcon } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { cancelSignIn, openExternal, signInWithMicrosoft } from "../../data/api";
import type { Account, SignInProgress, SignInStopped } from "../../data/types";
import { cn } from "../../lib/cn";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";

type Stage = SignInProgress["stage"];

/** The three who each check an account, in order. */
const DOORS: { stage: Stage; name: string; icon: LucideIcon }[] = [
  { stage: "browser", name: "Microsoft", icon: KeyRound },
  { stage: "xbox", name: "Xbox", icon: Gamepad2 },
  { stage: "minecraft", name: "Minecraft", icon: Pickaxe },
];

const DOING: Record<Stage, string> = {
  browser: "Sign in on the page that opened in your browser. Wisp carries on by itself after that.",
  xbox: "You're signed in. Asking Xbox who you are.",
  minecraft: "Asking Mojang for your game.",
};

/** Where to put right what's wrong with an account. */
const FIX_AT: Partial<Record<NonNullable<SignInStopped["kind"]>, string>> = {
  "no-name": "minecraft.net",
  "no-xbox": "minecraft.net",
  "no-game": "minecraft.net",
  "xbox-terms": "xbox.com",
  age: "xbox.com",
};

const readStop = (failure: unknown): SignInStopped =>
  typeof failure === "object" && failure !== null && "message" in failure ? { kind: null, ...(failure as { message: string }) } : { kind: null, message: String(failure) };

/** Signs in with the Microsoft account that owns Minecraft: in the browser, with how far it is here. */
export function SignInDialog({ open, onClose, onSignedIn }: { open: boolean; onClose: () => void; onSignedIn: (account: Account) => void }) {
  const [progress, setProgress] = useState<SignInProgress | null>(null);
  const [going, setGoing] = useState(false);
  const [stopped, setStopped] = useState<SignInStopped | null>(null);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  const start = async () => {
    setGoing(true);
    setStopped(null);
    setProgress(null);
    try {
      const account = await signInWithMicrosoft((next) => alive.current && setProgress(next));
      onSignedIn(account);
      onClose();
    } catch (failure) {
      const why = readStop(failure);
      if (!alive.current) return;
      if (why.kind === "cancelled") setProgress(null);
      else setStopped(why);
    } finally {
      if (alive.current) setGoing(false);
    }
  };

  const close = useCallback(() => {
    if (going) void cancelSignIn();
    onClose();
  }, [going, onClose]);

  const at = progress ? DOORS.findIndex((door) => door.stage === progress.stage) : -1;
  const fixAt = stopped?.kind ? FIX_AT[stopped.kind] : undefined;
  const waiting = going && (progress === null || progress.stage === "browser");

  return (
    <Dialog
      open={open}
      onClose={close}
      title="Sign in with Microsoft"
      description="Use the account that owns Minecraft: Java Edition."
      footer={
        <>
          <Button variant="secondary" onClick={close}>
            {going ? "Cancel" : "Close"}
          </Button>
          {fixAt && (
            <Button variant="secondary" onClick={() => void openExternal(`https://www.${fixAt}`)}>
              Open {fixAt}
            </Button>
          )}
          {/* Mojang's answer won't change by asking again today. */}
          {stopped?.kind !== "not-approved" && (
            <Button icon={LogIn} disabled={going} onClick={() => void start()}>
              {going ? "Signing in…" : stopped ? "Try again" : "Continue in browser"}
            </Button>
          )}
        </>
      }
    >
      <div className="flex flex-col gap-5">
        <ol aria-label="How far the sign-in is" className="flex items-start pt-1">
          {DOORS.map((door, index) => {
            const state = at < 0 ? "ahead" : index < at ? "passed" : index > at ? "ahead" : stopped ? "stopped" : going ? "now" : "ahead";
            const Icon = state === "passed" ? Check : state === "stopped" ? X : door.icon;
            return (
              <li key={door.stage} aria-current={state === "now" ? "step" : undefined} className="relative flex flex-1 flex-col items-center gap-2.5">
                {index > 0 && (
                  <span aria-hidden="true" className="absolute right-1/2 top-7 mr-9 h-0.5 w-[calc(100%-72px)] overflow-hidden rounded-full bg-cream/12">
                    <span className={cn("block size-full origin-left bg-cream transition-transform duration-500 ease-out-expo", index > at && "scale-x-0")} />
                  </span>
                )}
                <span
                  className={cn(
                    "relative grid size-14 place-items-center rounded-[18px] border transition-colors duration-300",
                    state === "passed" && "border-cream bg-cream text-ink-900",
                    state === "now" && "border-cream/45 bg-cream/8 text-cream",
                    state === "ahead" && "border-cream/12 bg-cream/4 text-mute",
                    state === "stopped" && "border-coral/50 bg-coral/12 text-coral",
                  )}
                >
                  {state === "now" ? <LoaderCircle size={22} className="animate-spin" aria-hidden="true" /> : <Icon size={22} aria-hidden="true" />}
                </span>
                <span className={cn("text-[13px] font-semibold", state === "ahead" ? "text-mute" : "text-cream")}>
                  {door.name}
                  <span className="sr-only">{state === "passed" ? ", done" : state === "stopped" ? ", stopped here" : ""}</span>
                </span>
              </li>
            );
          })}
        </ol>

        {stopped ? (
          <p role="alert" className="rounded-2xl border border-coral/25 bg-coral/10 px-4 py-3 text-sm font-semibold leading-relaxed text-coral">
            {stopped.message}
          </p>
        ) : (
          <p role="status" className="rounded-2xl bg-cream/4 px-4 py-3 text-sm leading-relaxed text-mute">
            {going ? DOING[progress?.stage ?? "browser"] : "You sign in on Microsoft's own page in your browser, so your password goes to Microsoft and never to Wisp. Then Wisp asks Xbox and Minecraft which player you are."}
          </p>
        )}
        {waiting && progress && (
          <button type="button" onClick={() => void openExternal(progress.page)} className="-mt-2 self-start text-[13px] font-semibold text-cream underline decoration-cream/30 underline-offset-4 hover:decoration-cream">
            The page didn't open? Open it again
          </button>
        )}
      </div>
    </Dialog>
  );
}

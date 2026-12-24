import { LogIn } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { addOfflineAccount, addSkin, canAddOfflineAccounts, fetchPlayerSkin, getSkins, setActiveSkin, testerBuild } from "../../data/api";
import { useApp } from "../../state/AppContext";
import { SkinStage } from "../skins/SkinStage";
import { useWorn } from "../skins/useWorn";
import { Button } from "../ui/Button";
import { Part, type StepProps } from "./Welcome";

const USERNAME = /^\w{3,16}$/;
/** How long the player says hello for. */
const HELLO_MS = 2600;

/** Finds the skin that goes with a Minecraft name and wears it. False if there isn't one to be found. */
async function wearSkinOf(name: string): Promise<boolean> {
  try {
    const source = `player:${name}`.toLowerCase();
    const known = (await getSkins()).skins.find((skin) => skin.source?.toLowerCase() === source);
    let id = known?.id;
    if (!id) {
      const found = await fetchPlayerSkin(name);
      id = (await addSkin(found.name, found.model, found.png, `player:${found.name}`)).id;
    }
    await setActiveSkin(id);
    window.dispatchEvent(new Event("wisp:skins-changed"));
    return true;
  } catch {
    return false;
  }
}

/** Who's playing: type a name, and it goes up over the player, who then puts that name's skin on. */
export function PlayerStep({ next }: StepProps) {
  const { home, refreshHome, canSignIn, addAccount } = useApp();
  const account = home?.account ?? null;
  const worn = useWorn();
  const [name, setName] = useState(account?.name ?? "");
  const [busy, setBusy] = useState(false);
  const [settled, setSettled] = useState(account !== null);
  const [note, setNote] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [hello, setHello] = useState(0);
  const trimmed = name.trim();
  const valid = USERNAME.test(trimmed);

  useEffect(() => {
    if (hello === 0) return;
    const timer = window.setTimeout(() => setHello(0), HELLO_MS);
    return () => window.clearTimeout(timer);
  }, [hello]);

  const dressAs = useCallback(async (who: string) => {
    const found = await wearSkinOf(who);
    setNote(found ? null : "Wisp couldn't find a skin for that name, so you're in its own for now. Change it any time under Skins.");
    setSettled(true);
    setHello((current) => current + 1);
  }, []);

  // Signed in with Microsoft from here: Wisp knows the name, so nothing has to be typed.
  const signedIn = account?.kind === "microsoft" ? account.name : null;
  const before = useRef(signedIn);
  useEffect(() => {
    if (!signedIn || signedIn === before.current) return;
    before.current = signedIn;
    setName(signedIn);
    setProblem(null);
    void dressAs(signedIn);
  }, [signedIn, dressAs]);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!valid || busy) return;
    setBusy(true);
    setProblem(null);
    setNote(null);
    try {
      if (canAddOfflineAccounts && account?.name !== trimmed) {
        await addOfflineAccount(trimmed);
        await refreshHome();
      }
      await dressAs(trimmed);
    } catch (failure) {
      setProblem(failure instanceof Error ? failure.message : String(failure));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Part title="Who's playing?" note={canSignIn ? "Sign in and Wisp knows your name and skin. Or just type your name for now." : "Type your Minecraft name and Wisp finds the skin that goes with it."} done={settled} next={next}>
      <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.25fr)] items-center gap-6">
        <div className="ui-stage relative h-[300px] overflow-hidden rounded-[22px] border border-cream/8 bg-[radial-gradient(ellipse_at_50%_85%,rgb(244_238_228/0.13),transparent_65%)]">
          {worn && <SkinStage skin={worn.source} model={worn.model} emote={hello > 0 ? "crouch" : null} replay={hello} nameTag={trimmed || null} zoom={0.74} className="absolute inset-0" />}
        </div>
        <form onSubmit={(event) => void submit(event)} className="flex flex-col gap-4">
          {canSignIn && !signedIn && (
            <Button icon={LogIn} onClick={() => addAccount("microsoft")} className="self-start">
              Sign in with Microsoft
            </Button>
          )}
          <label className="flex flex-col gap-2">
            <span className="text-[13px] font-semibold text-cream-300">Minecraft name</span>
            <input
              value={name}
              onChange={(event) => {
                setName(event.target.value);
                if (event.target.value.trim() !== account?.name) setSettled(false);
              }}
              placeholder="Steve"
              maxLength={16}
              spellCheck={false}
              autoComplete="off"
              className="ui-field h-12 w-full rounded-2xl border border-cream/12 bg-cream/4 px-4 font-display text-xl font-bold text-cream outline-none placeholder:text-cream/30 focus:border-cream/40"
            />
          </label>
          {!settled && (
            <Button type="submit" variant={canSignIn ? "secondary" : "primary"} disabled={!valid || busy} className="self-start">
              {busy ? "Getting dressed…" : "That's me"}
            </Button>
          )}
          {problem ? (
            <p role="alert" className="text-[13px] font-semibold leading-relaxed text-coral">
              {problem}
            </p>
          ) : (
            <p className="text-[13px] leading-relaxed text-mute">
              {trimmed && !valid
                ? "Names are 3 to 16 letters, numbers or underscores."
                : (note ??
                  (canAddOfflineAccounts
                    ? `${testerBuild ? "This is a tester build" : "This is a developer build"}, so this makes an offline account. Use it only if you own Minecraft: Java Edition.`
                    : signedIn
                      ? "Signed in with Microsoft."
                      : canSignIn
                        ? "To play, sign in with the Microsoft account that owns Minecraft: Java Edition."
                        : "Microsoft sign-in is coming soon. You'll play with the account that owns Minecraft."))}
            </p>
          )}
        </form>
      </div>
    </Part>
  );
}

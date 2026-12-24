import { Check, Copy, LoaderCircle, QrCode, Smartphone } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { checkPhones, getPhoneCode, setPhones, setServerPlayer } from "../../data/api";
import type { HostedView, PhoneCodes, PlayerList, ServerPlayers } from "../../data/types";
import { useApp } from "../../state/AppContext";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { Segmented, type SegmentOption } from "../ui/Segmented";
import { Skeleton } from "../ui/Skeleton";
import { Toggle } from "../ui/Toggle";
import { playerLabel } from "./describe";

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));

const listed = (names: string[]) => {
  const shown = names.slice(0, 3);
  const more = names.length - shown.length;
  return more > 0 ? `${shown.join(", ")} and ${more} more` : shown.length > 1 ? `${shown.slice(0, -1).join(", ")} and ${shown[shown.length - 1]}` : (shown[0] ?? "");
};

/** Says what came of adding a phone player: they're on the list, or will be once they knock. */
export function toldAbout(players: ServerPlayers, list: PlayerList, name: string): { tone: "success" | "info"; title: string; body: string } {
  const tag = playerLabel(name);
  const server = name.replace(/ /g, "_").toLowerCase();
  if (players.waiting.some((entry) => entry.list === list && entry.name.toLowerCase() === server)) {
    const then = list === "whitelist" ? "Ask them to join: they're turned away once, and Wisp lets them in from then on." : "It happens by itself when they next join.";
    return { tone: "info", title: `The server doesn't know ${tag} yet`, body: then };
  }
  if (list === "whitelist") return { tone: "success", title: `${tag} can join`, body: "They're on the whitelist." };
  return { tone: "success", title: list === "ops" ? `${tag} is an operator` : `${tag} is banned`, body: "The server has them on its list." };
}

/** Phone players the whitelist turned away, each a click from being let in. */
export function useLetIn(server: HostedView) {
  const { notify } = useApp();
  const [letting, setLetting] = useState<string | null>(null);
  const letIn = async (name: string) => {
    setLetting(name);
    try {
      notify(toldAbout(await setServerPlayer(server.id, "whitelist", name, true), "whitelist", name));
      return true;
    } catch (failure: unknown) {
      notify({ tone: "info", title: `Couldn't let ${playerLabel(name)} in`, body: message(failure) });
      return false;
    } finally {
      setLetting(null);
    }
  };
  return { letting, letIn };
}

/**
 * The one switch that lets phones in: Wisp puts Geyser in the server, gets it an address and
 * keeps both right. Says beforehand when this server's mods would keep phones out.
 */
export function PhonesSwitch({ server, onChange }: { server: HostedView; onChange: (server: HostedView) => void }) {
  const { notify } = useApp();
  const [busy, setBusy] = useState(false);
  const [lacking, setLacking] = useState<string[] | null>(null);
  const on = Boolean(server.phonePlay);

  const turn = async (to: boolean, anyway = false) => {
    setBusy(true);
    setLacking(null);
    try {
      if (to && !anyway) {
        const mods = await checkPhones(server.id);
        if (mods.length > 0) {
          setLacking(mods);
          return;
        }
      }
      const updated = await setPhones(server.id, to);
      onChange(updated);
      if (to) {
        const when = updated.phonePlay?.state === "restart" ? "once the server restarts" : "from the next start";
        notify({ tone: "success", title: "Phones can join", body: `It works ${when}. Their code to scan is at the top of this page.` });
      }
    } catch (failure: unknown) {
      notify({ tone: "info", title: to ? "Couldn't let phones in" : "Couldn't turn phones off", body: message(failure) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div>
      <Toggle
        label="Phones and tablets can join"
        description={
          server.phonesCannot ??
          (busy ? (
            <span className="flex items-center gap-1.5">
              <LoaderCircle size={12} className="animate-spin" aria-hidden="true" />
              {on ? "Turning it off…" : "Setting it up…"}
            </span>
          ) : (
            // On, but Geyser doesn't run on this version yet.
            (on && (server.phonePlay?.state === "broken" ? server.phonePlay.problem : null)) || server.phonesNeed
          ))
        }
        checked={on}
        disabled={busy || (!on && (server.phonesCannot !== null || !server.phonesFit))}
        onChange={(to) => void turn(to)}
      />
      {lacking && (
        <div className="ui-well mb-3 flex flex-col gap-2.5 rounded-xl bg-ink-900/60 p-3">
          <p className="text-xs leading-relaxed text-cream-300">
            Phones can't run mods, and players need {lacking.length === 1 ? "this one" : "these"} to join: {listed(lacking)}.
          </p>
          <div className="flex gap-2">
            <Button className="h-8 px-3.5 text-xs" onClick={() => setLacking(null)}>
              Leave it off
            </Button>
            <Button variant="secondary" className="h-8 px-3.5 text-xs" onClick={() => void turn(true, true)}>
              Turn on anyway
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}

/** Where phones join, beside the server's other ways in, with the code to scan. */
export function PhonesTile({ server }: { server: HostedView }) {
  const [open, setOpen] = useState(false);
  const phones = server.phonePlay;
  if (!phones) return null;
  const host = phones.host ?? phones.lanHost;
  const notYet = phones.state === "broken" || (!server.phonesFit && phones.state !== "ready");
  const says = notYet
    ? `Not on Minecraft ${server.gameVersion} yet`
    : phones.state === "restart"
      ? "Works once the server restarts"
      : phones.state === "starting"
        ? "Getting ready…"
        : phones.host
          ? phones.state === "ready"
            ? `Port ${phones.port}, from anywhere`
            : "Answers while it runs"
          : phones.problem
            ? "This network only for now"
            : "On your network";
  return (
    <>
      <div className="ui-well flex items-center gap-3 rounded-xl bg-ink-900/60 py-2 pl-3.5 pr-2">
        <div className="min-w-0 flex-1">
          <p className="text-[11px] font-bold uppercase tracking-[0.13em] text-mute-2">Phones</p>
          <code className="block truncate font-mono text-sm text-cream-200">{host ?? "No address yet"}</code>
          <p className="mt-0.5 truncate text-xs text-mute">{says}</p>
        </div>
        {!notYet && (
          <button type="button" onClick={() => setOpen(true)} className="flex h-8 shrink-0 items-center gap-1.5 rounded-lg bg-cream px-3 text-xs font-bold text-ink-900">
            <QrCode size={13} aria-hidden="true" />
            Scan
          </button>
        )}
      </div>
      <PhonesDialog server={server} open={open} onClose={() => setOpen(false)} />
    </>
  );
}

function Typed({ label, value }: { label: string; value: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="flex items-center gap-3 py-2">
      <div className="min-w-0 flex-1">
        <p className="text-xs text-mute">{label}</p>
        <code className="block truncate font-mono text-sm text-cream-200">{value}</code>
      </div>
      <button
        type="button"
        aria-label={`Copy ${label.toLowerCase()}`}
        onClick={() =>
          void navigator.clipboard.writeText(value).then(() => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1500);
          })
        }
        className="grid size-8 shrink-0 place-items-center rounded-lg text-cream-300 transition-colors hover:bg-cream/8 hover:text-cream"
      >
        {copied ? <Check size={14} aria-hidden="true" /> : <Copy size={14} aria-hidden="true" />}
      </button>
    </div>
  );
}

type Kind = "apple" | "other";
const KINDS: SegmentOption<Kind>[] = [
  { value: "apple", label: "iPhone or iPad" },
  { value: "other", label: "Android or Windows" },
];

/** The code to scan, and the same to type; and on a whitelisted server, a way to let someone in. */
function PhonesDialog({ server, open, onClose }: { server: HostedView; open: boolean; onClose: () => void }) {
  const phones = server.phonePlay;
  const [kind, setKind] = useState<Kind>("apple");
  const [codes, setCodes] = useState<PhoneCodes | null | undefined>(undefined);
  const [tag, setTag] = useState("");
  const field = useRef<HTMLInputElement>(null);
  const { letting, letIn } = useLetIn(server);
  const at = phones ? `${phones.host}:${phones.port} ${phones.lanHost}:${phones.lanPort}` : "";
  useEffect(() => {
    if (!open) return;
    let active = true;
    getPhoneCode(server.id).then(
      (found) => active && setCodes(found),
      () => active && setCodes(null),
    );
    return () => {
      active = false;
    };
  }, [open, server.id, at]);
  if (!phones) return null;
  const host = phones.host ?? phones.lanHost;
  const port = phones.host ? phones.port : phones.lanPort;
  // Minecraft on iPhones opens an add-server link and adds nothing, so theirs joins instead.
  const code = codes && (kind === "apple" ? codes.play : codes.add);

  const add = async (event: FormEvent) => {
    event.preventDefault();
    if (await letIn(`.${tag.trim().replace(/^\./, "")}`)) setTag("");
    else field.current?.focus();
  };

  return (
    <Dialog open={open} onClose={onClose} title="Join on a phone" description={phones.host ? "Works from anywhere while the server runs." : "For phones on the same Wi-Fi as this computer, while the server runs."}>
      <div className="flex flex-col gap-5">
        <Segmented label="What they play on" value={kind} options={KINDS} onChange={setKind} />
        <div className="grid items-center gap-5 sm:grid-cols-[196px_minmax(0,1fr)]">
          {code === undefined ? (
            <Skeleton className="mx-auto size-[196px] rounded-2xl" />
          ) : code ? (
            // Dark on light with an empty edge, whatever the look: cameras need that.
            <svg role="img" aria-label="Code to scan" viewBox={`-4 -4 ${code.size + 8} ${code.size + 8}`} shapeRendering="crispEdges" className="mx-auto size-[196px] rounded-2xl bg-[#fbf7ef]">
              <path d={code.path} fill="#14110d" />
            </svg>
          ) : (
            <div className="mx-auto grid size-[196px] place-items-center rounded-2xl bg-ink-900/60 text-mute">
              <Smartphone size={30} aria-hidden="true" />
            </div>
          )}
          <div className="flex min-w-0 flex-col gap-3 sm:min-h-[232px]">
            <div>
              <p className="text-sm font-semibold">{kind === "apple" ? "Scan it to join" : "Scan it to add the server"}</p>
              <p className="mt-0.5 text-xs leading-relaxed text-mute">
                {kind === "apple" ? "Point the camera at the code and Minecraft joins. If it stops at the title screen, scan once more." : "Point the camera at the code. Minecraft opens with the server in its list."}
              </p>
            </div>
            <div>
              <p className="text-sm font-semibold">{kind === "apple" ? "Type it in to keep it" : "Or type it in"}</p>
              <p className="mt-0.5 text-xs leading-relaxed text-mute">
                {kind === "apple" ? "Minecraft on iPhone can't save servers from a link right now. In Minecraft: Play, Servers, Add Server." : "In Minecraft: Play, Servers, Add Server."}
              </p>
              <div className="mt-1 flex flex-col divide-y divide-cream/7">
                <Typed label="Server address" value={host ?? "No address yet"} />
                <Typed label="Port" value={String(port)} />
              </div>
            </div>
          </div>
        </div>
        {phones.problem && <p className="text-xs leading-relaxed text-amber-soft">{phones.problem}</p>}
        {!phones.host && !phones.problem && <p className="text-xs leading-relaxed text-mute">For phones that aren't on this Wi-Fi, give the server a public address on Connections. Phones then get one too.</p>}
        {server.whitelist && (
          <div className="flex flex-col gap-2 border-t border-cream/7 pt-4">
            <label htmlFor="phone-gamertag" className="text-sm font-semibold">
              Only whitelisted players can join
            </label>
            {phones.knocks.map((name) => (
              <div key={name} className="flex items-center gap-3 text-sm">
                <p className="min-w-0 flex-1 truncate">
                  <span className="font-semibold">{playerLabel(name)}</span> <span className="text-mute">tried to join</span>
                </p>
                <Button className="h-8 px-3.5 text-xs" disabled={letting !== null} onClick={() => void letIn(name)}>
                  {letting === name ? "Letting them in…" : "Let them in"}
                </Button>
              </div>
            ))}
            <form onSubmit={(event) => void add(event)} className="flex gap-2">
              <input
                ref={field}
                id="phone-gamertag"
                value={tag}
                onChange={(event) => setTag(event.target.value)}
                placeholder="Their gamertag"
                maxLength={20}
                autoComplete="off"
                spellCheck={false}
                className="ui-field h-10 min-w-0 flex-1 rounded-xl border border-cream/12 bg-ink-900/60 px-3.5 text-sm outline-none transition-colors placeholder:text-mute-2 focus:border-cream/35"
              />
              <Button type="submit" variant={phones.knocks.length > 0 ? "secondary" : "primary"} className="h-10 px-4 text-xs" disabled={letting !== null || !tag.trim()}>
                {letting !== null && !phones.knocks.includes(letting) ? "Adding…" : "Add"}
              </Button>
            </form>
          </div>
        )}
        <p className="text-xs leading-relaxed text-mute">
          They need Minecraft kept up to date on the phone, whatever version this server runs, and an Xbox account. They don't need Java Edition. On the server their names start with a dot.
        </p>
      </div>
    </Dialog>
  );
}

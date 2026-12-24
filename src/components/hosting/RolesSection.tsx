import { Plus, ShieldCheck, Smartphone, Trash2, UserCog, Users } from "lucide-react";
import { useEffect, useState } from "react";
import { getSocial, setServerMember, setServerRoles } from "../../data/api";
import type { Friend, HostedView, RolePower, RolesChanged, ServerRole } from "../../data/types";
import { cn } from "../../lib/cn";
import { useApp } from "../../state/AppContext";
import { TextField } from "../servers/TextField";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { Panel } from "../ui/Page";
import { Select } from "../ui/Select";
import { Toggle } from "../ui/Toggle";
import { onPhone, playerLabel } from "./describe";

const message = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure));

const IN_GAME: { power: RolePower; label: string; short: string }[] = [
  { power: "kick", label: "Kick players", short: "Kick" },
  { power: "ban", label: "Ban and unban", short: "Ban" },
  { power: "whitelist", label: "Manage the whitelist", short: "Whitelist" },
  { power: "game-mode", label: "Change game mode", short: "Game mode" },
  { power: "teleport", label: "Teleport", short: "Teleport" },
  { power: "give", label: "Give and clear items", short: "Give" },
  { power: "time-weather", label: "Time and weather", short: "Time" },
];
const FROM_WISP: { power: RolePower; label: string; short: string }[] = [
  { power: "wisp-console", label: "Use the console", short: "Console" },
  { power: "wisp-power", label: "Start, stop and restart it", short: "Start and stop" },
];

/** Short words for what a role can do. */
function powersOf(role: ServerRole): string[] {
  if (role.powers.includes("operator")) return ["Everything", ...FROM_WISP.filter((entry) => role.powers.includes(entry.power)).map((entry) => entry.short)];
  return [...IN_GAME, ...FROM_WISP].filter((entry) => role.powers.includes(entry.power)).map((entry) => entry.short);
}

/** How this server makes roles real, in words. */
function enforcementNote(server: HostedView): string {
  if (server.roles.levelsOnly) {
    return `LuckPerms isn't out for Minecraft ${server.gameVersion} yet, so for now each role gets the lowest operator level that covers it. Kick, ban and whitelist need level 3, which can also make operators, so give those to people you trust. Wisp adds LuckPerms by itself when the server starts after it comes out.`;
  }
  if (server.software) {
    const runs = server.software.replace(/^./, (c) => c.toUpperCase());
    return `On ${runs}, each role is a LuckPerms group with exactly these powers. Wisp adds LuckPerms the first time a role needs it. Admins are operators.`;
  }
  if (server.loader === "fabric" || server.loader === "quilt") {
    return "Each role is a LuckPerms group, and Vanilla Permissions makes the game's commands follow it. Wisp adds both the first time a role needs them. Admins are operators.";
  }
  const runs = server.loader === "vanilla" ? "Plain Minecraft" : server.loader === "neoforge" ? "NeoForge" : "Forge";
  return `${runs} only knows operator levels, so each role gets the lowest level that covers it. Game mode, teleport, give and time need level 2. Kick, ban and whitelist need level 3, which can also make operators, so give those to people you trust.`;
}

/** Says what a change did beyond the obvious. */
function useTell() {
  const { notify } = useApp();
  return (result: RolesChanged, done: string) => {
    if (result.added.length > 0) {
      notify({ tone: "success", title: `Added ${result.added.join(" and ")}`, body: "Roles need it on this server. They work once the server restarts." });
    } else if (result.restart) {
      notify({ tone: "info", title: done, body: "Some of it applies when the server restarts." });
    } else {
      notify({ tone: "success", title: done });
    }
  };
}

/** Roles and the people who have them: on the Players and roles tab. */
export function RolesSection({ server, onChange }: { server: HostedView; onChange: (server: HostedView) => void }) {
  const [editing, setEditing] = useState<ServerRole | "new" | null>(null);
  const roles = server.roles.roles;
  return (
    <div className="flex flex-col gap-5">
      <Panel
        title="Roles"
        icon={<ShieldCheck size={19} aria-hidden="true" />}
        description={enforcementNote(server)}
        action={
          <Button variant="secondary" icon={Plus} className="h-9 px-4 text-xs" onClick={() => setEditing("new")}>
            New role
          </Button>
        }
      >
        <div className="mt-2 grid gap-3 [grid-template-columns:repeat(auto-fill,minmax(220px,1fr))]">
          {roles.map((role) => {
            const count = server.roles.members.filter((member) => member.role === role.id).length;
            return (
              <button
                key={role.id}
                type="button"
                onClick={() => setEditing(role)}
                className="ui-card flex flex-col items-start gap-2 rounded-[18px] border border-cream/10 bg-ink-900/40 p-4 text-left transition-colors hover:border-cream/30"
              >
                <span className="flex w-full items-center gap-2">
                  <span className="min-w-0 flex-1 truncate font-display text-[15px] font-bold">{role.name}</span>
                  <span className="shrink-0 text-xs text-mute">{count === 1 ? "1 person" : `${count} people`}</span>
                </span>
                <span className="flex flex-wrap gap-1.5">
                  {powersOf(role).length === 0 ? (
                    <span className="text-xs text-mute">Nothing yet</span>
                  ) : (
                    powersOf(role).map((power) => (
                      <span key={power} className="rounded-full bg-cream/8 px-2 py-0.5 text-[11px] font-bold text-cream-300">
                        {power}
                      </span>
                    ))
                  )}
                </span>
              </button>
            );
          })}
        </div>
      </Panel>
      <MembersPanel server={server} onChange={onChange} />
      {editing && <RoleDialog server={server} role={editing === "new" ? null : editing} onClose={() => setEditing(null)} onChange={onChange} />}
    </div>
  );
}

/** Who has a role: add someone, change theirs, take it away. */
function MembersPanel({ server, onChange }: { server: HostedView; onChange: (server: HostedView) => void }) {
  const { notify } = useApp();
  const tell = useTell();
  const roles = server.roles.roles;
  const [name, setName] = useState("");
  const [friend, setFriend] = useState<string | null>(null);
  const [plays, setPlays] = useState<"computer" | "phone">("computer");
  const phone = plays === "phone" && server.phonePlay !== null;
  const [role, setRole] = useState(roles.find((candidate) => candidate.id === "moderator")?.id ?? roles[0]?.id ?? "");
  const [busy, setBusy] = useState<string | null>(null);
  const [friends, setFriends] = useState<Friend[]>([]);
  useEffect(() => {
    let active = true;
    getSocial().then((found) => active && found.enabled && setFriends(found.friends), () => undefined);
    return () => {
      active = false;
    };
  }, []);

  const give = async (who: string, to: string | null, code: string | null, done: string, typed = false) => {
    setBusy(who.toLowerCase());
    try {
      const result = await setServerMember(server.id, who, to, code);
      onChange(result.server);
      tell(result, done);
      if (typed) {
        setName("");
        setFriend(null);
      }
    } catch (failure: unknown) {
      notify({ tone: "info", title: "Couldn't change that", body: message(failure) });
    } finally {
      setBusy(null);
    }
  };

  const members = server.roles.members;
  const roleOptions = roles.map((candidate) => ({ value: candidate.id, label: candidate.name }));
  const unlisted = friends.filter((candidate) => !members.some((member) => member.friend === candidate.code || member.name.toLowerCase() === candidate.profile.name.toLowerCase()));
  const roleName = (id: string) => roles.find((candidate) => candidate.id === id)?.name ?? "a role";

  return (
    <Panel title="People with roles" icon={<Users size={19} aria-hidden="true" />} description="Anyone you give a role can join, whitelist or not. Friends with Wisp can use theirs from their own Wisp too: kick, ban and more without joining.">
      <form
        onSubmit={(event) => {
          event.preventDefault();
          const who = phone ? `.${name.trim().replace(/^\./, "")}` : name.trim();
          // Typed or picked, a friend is a friend: their Wisp lists the server.
          const known = friends.filter((candidate) => candidate.profile.name.toLowerCase() === who.toLowerCase());
          if (who && role) void give(who, role, friend ?? (known.length === 1 ? known[0].code : null), `${playerLabel(who)} is a ${roleName(role)} now`, true);
        }}
        className="mt-2 flex flex-wrap gap-2"
      >
        <label className="ui-field flex h-10 min-w-[180px] flex-1 items-center rounded-xl border border-cream/12 bg-ink-900/60 px-3 focus-within:border-cream/35">
          <span className="sr-only">Minecraft name</span>
          <input
            value={name}
            maxLength={phone ? 20 : 16}
            onChange={(event) => {
              setName(event.target.value);
              setFriend(null);
            }}
            placeholder={phone ? "Their gamertag" : "Minecraft name"}
            spellCheck={false}
            className="min-w-0 flex-1 bg-transparent text-sm text-cream outline-none placeholder:text-mute-2"
          />
        </label>
        {server.phonePlay && (
          <div className="w-44">
            <Select
              label="Plays on"
              value={plays}
              options={[
                { value: "computer", label: "On a computer" },
                { value: "phone", label: "On a phone" },
              ]}
              onChange={(on) => setPlays(on as "computer" | "phone")}
            />
          </div>
        )}
        <div className="w-44">
          <Select label="Role" value={role} options={roleOptions} onChange={setRole} />
        </div>
        <Button type="submit" variant="secondary" disabled={!name.trim() || !role || busy !== null}>
          Give role
        </Button>
      </form>
      {unlisted.length > 0 && (
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <span className="text-xs text-mute">Your friends:</span>
          {unlisted.slice(0, 8).map((candidate) => (
            <button
              key={candidate.code}
              type="button"
              onClick={() => {
                setName(candidate.profile.name);
                setPlays("computer");
                setFriend(candidate.code);
              }}
              className={cn(
                "flex h-7 items-center gap-1.5 rounded-full border px-2.5 text-xs font-bold transition-colors",
                friend === candidate.code ? "border-cream/50 text-cream" : "border-cream/12 text-cream-300 hover:border-cream/35 hover:text-cream",
              )}
            >
              {candidate.profile.face && <img src={candidate.profile.face} alt="" className="size-4 rounded [image-rendering:pixelated]" />}
              {candidate.nickname ?? candidate.profile.name}
            </button>
          ))}
        </div>
      )}
      {members.length === 0 ? (
        <p className="mt-3 text-sm text-mute">Nobody has a role yet.</p>
      ) : (
        <ul className="mt-3 flex flex-col divide-y divide-cream/7">
          {members.map((member) => {
            const online = server.players.some((player) => player.toLowerCase() === member.name.toLowerCase());
            return (
              <li key={member.name} className="ui-row flex flex-wrap items-center gap-3 py-2.5">
                <span className="relative grid size-9 shrink-0 place-items-center rounded-xl bg-cream/8 font-display font-bold text-cream-300">
                  {playerLabel(member.name).charAt(0).toUpperCase()}
                  {online && <span aria-hidden="true" className="absolute -bottom-0.5 -right-0.5 size-2.5 rounded-full border-2 border-ink-900 bg-moss" />}
                </span>
                <div className="min-w-0 flex-1">
                  <p className="flex items-center gap-1.5 text-sm font-bold">
                    <span className="truncate">{playerLabel(member.name)}</span>
                    {onPhone(member.name) && <Smartphone size={13} className="shrink-0 text-mute" aria-label="Plays on a phone" />}
                  </p>
                  <p className="truncate text-xs text-mute">{[online ? "Online" : null, member.friend ? "Friend with Wisp" : null].filter(Boolean).join(" · ") || "Not on right now"}</p>
                </div>
                <div className="w-40">
                  <Select label={`${member.name}'s role`} value={member.role} options={roleOptions} onChange={(to) => void give(member.name, to, null, `${playerLabel(member.name)} is a ${roleName(to)} now`)} />
                </div>
                <button
                  type="button"
                  aria-label={`Take ${member.name}'s role away`}
                  onClick={() => void give(member.name, null, null, `${playerLabel(member.name)} has no role now`)}
                  disabled={busy !== null}
                  className="grid size-9 place-items-center rounded-xl border border-cream/12 text-cream-300 transition-colors hover:border-coral/50 hover:text-coral disabled:opacity-50"
                >
                  <Trash2 size={14} aria-hidden="true" />
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </Panel>
  );
}

/** Makes a role, or changes one: its name and powers. */
function RoleDialog({ server, role, onClose, onChange }: { server: HostedView; role: ServerRole | null; onClose: () => void; onChange: (server: HostedView) => void }) {
  const { notify } = useApp();
  const tell = useTell();
  const [name, setName] = useState(role?.name ?? "");
  const [powers, setPowers] = useState<RolePower[]>(role?.powers ?? ["kick"]);
  const [pending, setPending] = useState(false);
  const operator = powers.includes("operator");
  const members = role ? server.roles.members.filter((member) => member.role === role.id).length : 0;
  const toggle = (power: RolePower, on: boolean) => setPowers((current) => (on ? [...current.filter((entry) => entry !== power), power] : current.filter((entry) => entry !== power)));

  const save = async (deleting: boolean) => {
    setPending(true);
    const others = server.roles.roles.filter((candidate) => candidate.id !== role?.id);
    const edited = { id: role?.id, name: name.trim(), powers };
    const sent = deleting ? others : role ? server.roles.roles.map((candidate) => (candidate.id === role.id ? edited : candidate)) : [...server.roles.roles, edited];
    try {
      const result = await setServerRoles(server.id, sent);
      onChange(result.server);
      tell(result, deleting ? `${role?.name} is gone` : role ? `${edited.name} changed` : `${edited.name} is ready`);
      onClose();
    } catch (failure: unknown) {
      notify({ tone: "info", title: "Couldn't save the role", body: message(failure) });
      setPending(false);
    }
  };

  return (
    <Dialog
      open
      onClose={onClose}
      title={role ? `Edit ${role.name}` : "New role"}
      description="What its members may do. It changes for all of them at once."
      footer={
        <>
          {role && (
            <Button variant="secondary" icon={Trash2} disabled={pending} onClick={() => void save(true)} className="mr-auto">
              Delete
            </Button>
          )}
          <Button variant="secondary" onClick={onClose}>
            Cancel
          </Button>
          <Button icon={UserCog} disabled={pending || !name.trim()} onClick={() => void save(false)}>
            {role ? "Save" : "Make it"}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <TextField label="Name" value={name} onChange={setName} placeholder="Event helper" maxLength={32} autoFocus={!role} />
        {role && members > 0 && <p className="-mt-2 text-xs text-mute">{members === 1 ? "1 person has it." : `${members} people have it.`} Deleting it takes it from them.</p>}
        <section className="flex flex-col">
          <h3 className="text-[13px] font-semibold text-mute">In the game</h3>
          <div className="flex flex-col divide-y divide-cream/7">
            <Toggle label="Everything (operator)" description="Every command, including making others operators." checked={operator} onChange={(on) => toggle("operator", on)} />
            {IN_GAME.map((entry) => (
              <Toggle key={entry.power} label={entry.label} checked={operator || powers.includes(entry.power)} disabled={operator} onChange={(on) => toggle(entry.power, on)} />
            ))}
          </div>
        </section>
        <section className="flex flex-col">
          <h3 className="text-[13px] font-semibold text-mute">From their own Wisp</h3>
          <p className="text-xs leading-relaxed text-mute">For friends with Wisp: they find the server under Moderate on their Servers page.</p>
          <div className="flex flex-col divide-y divide-cream/7">
            {FROM_WISP.map((entry) => (
              <Toggle key={entry.power} label={entry.label} checked={powers.includes(entry.power)} onChange={(on) => toggle(entry.power, on)} />
            ))}
          </div>
        </section>
      </div>
    </Dialog>
  );
}

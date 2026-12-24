import { Blocks, Box, ChevronDown, ExternalLink, FileArchive, Globe2, Layers, Puzzle, Server, ShieldCheck, Smartphone, type LucideIcon } from "lucide-react";
import { AnimatePresence, m } from "motion/react";
import { useEffect, useMemo, useState, type FormEvent, type ReactNode } from "react";
import {
  canAddOfflineAccounts,
  createHostedServer,
  createServerFromModpack,
  getPhonesVersion,
  getPlayit,
  getServerSoftwareVersions,
  getVersions,
  inspectImportFiles,
  linkPlayit,
  openExternal,
  pickImportFiles,
  startHostedServer,
} from "../../data/api";
import type { InspectedFile, Loader, PlayitView, ServerSoftware } from "../../data/types";
import { cn } from "../../lib/cn";
import { loaderName } from "../../lib/format";
import { useGameFont } from "../../lib/gameFont";
import { emptyLine, lettersOf, plainText, typeInto, writeMessage, type Message } from "../../lib/motd";
import { useResource } from "../../lib/useResource";
import { useApp } from "../../state/AppContext";
import { DEFAULT_ICONS, builtinIcon } from "../instances/icons";
import { InstancePicker } from "../servers/InstancePicker";
import { TextField } from "../servers/TextField";
import { Button } from "../ui/Button";
import { Chips, type ChipOption } from "../ui/Chips";
import { Dialog } from "../ui/Dialog";
import { Segmented, type SegmentOption } from "../ui/Segmented";
import { Select, type SelectOption } from "../ui/Select";
import { phonesNote, playitWorks } from "./describe";
import { LookEditor, type Look } from "./LookEditor";
import { ServerListPreview } from "./ServerListPreview";
import { builtinServerIcon } from "./serverIcons";

const EULA = "https://aka.ms/MinecraftEULA";
const FORM_ID = "new-server";
const NEW_WORLD = "";

/** What kind of server: the first choice, the way hosting sites ask it. */
type Kind = "vanilla" | "plugins" | "mods" | "modpack";
const KINDS: { value: Kind; label: string; note: string; icon: LucideIcon }[] = [
  { value: "vanilla", label: "Vanilla", note: "Plain Minecraft, any version", icon: Box },
  { value: "plugins", label: "Plugins", note: "Paper and kin, plugins from Modrinth", icon: Puzzle },
  { value: "mods", label: "Mods", note: "Fabric, NeoForge, Forge or Quilt", icon: Blocks },
  { value: "modpack", label: "Modpack", note: "A whole pack, from its file", icon: Layers },
];

const SOFTWARE: ChipOption<ServerSoftware>[] = [
  { value: "paper", label: "Paper" },
  { value: "purpur", label: "Purpur" },
  { value: "folia", label: "Folia" },
  { value: "spigot", label: "Spigot" },
];
const SOFTWARE_NOTE: Record<ServerSoftware, string> = {
  paper: "Runs Bukkit, Spigot and Paper plugins, and runs faster than plain Minecraft. Players join with plain Minecraft.",
  purpur: "Paper with extra settings, and the same plugins. Players join with plain Minecraft.",
  folia: "Spreads a busy server over many processor cores. Only plugins made for Folia run on it.",
  spigot: "Runs Bukkit and Spigot plugins. Wisp builds it from source the first time, which takes a few minutes (and Git, outside Windows). Paper runs the same plugins and starts at once.",
};

type ModLoader = Exclude<Loader, "vanilla">;
const LOADERS: ChipOption<ModLoader>[] = [
  { value: "fabric", label: "Fabric" },
  { value: "neoforge", label: "NeoForge" },
  { value: "forge", label: "Forge" },
  { value: "quilt", label: "Quilt" },
];

type ModsFrom = "instance" | "empty";
const MODS_FROM: SegmentOption<ModsFrom>[] = [
  { value: "instance", label: "One of my instances" },
  { value: "empty", label: "Start empty" },
];

type Difficulty = "peaceful" | "easy" | "normal" | "hard";
const DIFFICULTIES: ChipOption<Difficulty>[] = [
  { value: "peaceful", label: "Peaceful" },
  { value: "easy", label: "Easy" },
  { value: "normal", label: "Normal" },
  { value: "hard", label: "Hard" },
];

type GameMode = "survival" | "creative" | "adventure";
const GAME_MODES: ChipOption<GameMode>[] = [
  { value: "survival", label: "Survival" },
  { value: "creative", label: "Creative" },
  { value: "adventure", label: "Adventure" },
];

type Reach = "friends" | "anyone";
const REACHES: ChipOption<Reach>[] = [
  { value: "friends", label: "Friends with Wisp" },
  { value: "anyone", label: "Anyone with the address" },
];

/** A world picked for a Vanilla server: which instance it's in, and its folder. */
const worldKey = (instanceId: string, folder: string) => `${instanceId}/${folder}`;

/**
 * Makes a server hosted on this computer. First what kind (Vanilla, Plugins, Mods, a modpack),
 * then what goes in it, its world, and who can join. A server made from an instance runs that
 * instance's version, loader and mods (and friends who join get the same). Mount it fresh for each
 * use, so every open starts from a clean form.
 */
export function NewServerDialog({ open, onClose, instanceId: startInstance, world: startWorld }: { open: boolean; onClose: () => void; instanceId?: string | null; world?: string | null }) {
  const { home, notify, openHosted } = useApp();
  const instances = useMemo(() => home?.instances ?? [], [home]);
  const moddedInstances = useMemo(() => instances.filter((candidate) => candidate.loader !== "vanilla"), [instances]);
  const vanillaIds = useMemo(() => new Set(instances.filter((candidate) => candidate.loader === "vanilla").map((candidate) => candidate.id)), [instances]);
  const started = instances.find((candidate) => candidate.id === startInstance) ?? null;

  const [kind, setKind] = useState<Kind>(started ? (started.loader === "vanilla" ? "vanilla" : "mods") : moddedInstances.length > 0 ? "mods" : "vanilla");
  // Mods: from one of your instances, or a loader with nothing in it yet.
  const [modsFrom, setModsFrom] = useState<ModsFrom>(moddedInstances.length > 0 ? "instance" : "empty");
  const [instanceId, setInstanceId] = useState(started && started.loader !== "vanilla" ? started.id : (moddedInstances[0]?.id ?? ""));
  const [modWorld, setModWorld] = useState(started && started.loader !== "vanilla" ? (startWorld ?? NEW_WORLD) : NEW_WORLD);
  const [loader, setLoader] = useState<ModLoader>("fabric");
  const [software, setSoftware] = useState<ServerSoftware>("paper");
  // Vanilla: a new world, or one of yours from a Vanilla instance.
  const [vanillaWorld, setVanillaWorld] = useState(started && started.loader === "vanilla" && startWorld ? worldKey(started.id, startWorld) : NEW_WORLD);

  const [versions] = useResource(getVersions);
  const [version, setVersion] = useState<string | null>(null);
  const [phonesVersion, setPhonesVersion] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    getPhonesVersion().then((found) => active && setPhonesVersion(found), () => undefined);
    return () => {
      active = false;
    };
  }, []);
  // Paper and its kin list the versions they have builds for.
  const [softwareVersions, setSoftwareVersions] = useState<string[] | null>(null);
  useEffect(() => {
    if (kind !== "plugins" || software === "spigot") {
      setSoftwareVersions(null);
      return;
    }
    let active = true;
    setSoftwareVersions(null);
    getServerSoftwareVersions(software).then(
      (found) => active && setSoftwareVersions(found),
      () => active && setSoftwareVersions([]),
    );
    return () => {
      active = false;
    };
  }, [kind, software]);

  const [name, setName] = useState("");
  const [difficulty, setDifficulty] = useState<Difficulty>("normal");
  const [gameMode, setGameMode] = useState<GameMode>("survival");
  const [seed, setSeed] = useState("");
  const [reach, setReach] = useState<Reach>("friends");
  const [eula, setEula] = useState(false);
  const [playit, setPlayit] = useState<PlayitView | null>(null);
  useEffect(() => {
    let active = true;
    getPlayit().then((found) => active && setPlayit(found), () => undefined);
    return () => {
      active = false;
    };
  }, []);

  // From a modpack file: the file, and what it makes.
  const [pack, setPack] = useState<InspectedFile | null>(null);
  const [packError, setPackError] = useState<string | null>(null);
  const choosePack = async () => {
    setPackError(null);
    try {
      const picked = (await pickImportFiles()).filter((path) => /\.(mrpack|zip)$/i.test(path));
      if (picked.length === 0) return;
      const [found] = await inspectImportFiles([picked[0]]);
      if (found?.kind === "modpack" && found.pack) setPack(found);
      else setPackError(found?.problem ?? `${found?.fileName ?? "That file"} isn't a modpack. Pick a .mrpack, or a CurseForge zip.`);
    } catch (failure: unknown) {
      setPackError(failure instanceof Error ? failure.message : String(failure));
    }
  };
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const modInstance = moddedInstances.find((candidate) => candidate.id === instanceId) ?? null;
  const modWorlds = useMemo(() => (home?.worlds ?? []).filter((candidate) => candidate.instanceId === instanceId), [home, instanceId]);
  // A world picked for another instance doesn't carry over.
  useEffect(() => {
    if (modWorld !== NEW_WORLD && !modWorlds.some((candidate) => candidate.folder === modWorld)) setModWorld(NEW_WORLD);
  }, [modWorlds, modWorld]);
  const vanillaWorlds = useMemo(() => (home?.worlds ?? []).filter((candidate) => vanillaIds.has(candidate.instanceId)), [home, vanillaIds]);
  const pickedVanilla = vanillaWorld === NEW_WORLD ? null : (vanillaWorlds.find((candidate) => worldKey(candidate.instanceId, candidate.folder) === vanillaWorld) ?? null);
  const vanillaInstance = pickedVanilla ? (instances.find((candidate) => candidate.id === pickedVanilla.instanceId) ?? null) : null;

  // The instance the server is made from, if any, and the world it starts with.
  const fromInstance = kind === "mods" && modsFrom === "instance" ? modInstance : kind === "vanilla" ? vanillaInstance : null;
  const fromWorld = kind === "mods" && modsFrom === "instance" ? (modWorlds.find((candidate) => candidate.folder === modWorld) ?? null) : kind === "vanilla" ? pickedVanilla : null;

  const releases = versions.status === "ready" ? versions.data.versions.filter((entry) => entry.kind === "release") : [];
  const latestRelease = versions.status === "ready" ? versions.data.latestRelease : null;
  const offered = softwareVersions ?? releases.map((entry) => entry.id);
  const latest = softwareVersions ? (softwareVersions[0] ?? null) : latestRelease;
  const shownVersion = version !== null && offered.includes(version) ? version : latest;
  const versionOptions: SelectOption<string>[] = offered.map((id) => ({ value: id, label: id, note: id === latest ? "Newest" : undefined }));
  const runsName = kind === "plugins" ? (SOFTWARE.find((option) => option.value === software)?.label ?? "Paper") : kind === "mods" ? loaderName(loader) : "Vanilla";

  const packName = kind === "modpack" && pack ? (pack.pack?.name ?? pack.fileName.replace(/\.(mrpack|zip)$/i, "")) : null;
  const suggestedName = packName ?? fromWorld?.name ?? fromInstance?.name ?? (shownVersion ? `${runsName} ${shownVersion} server` : "My server");
  const ready = eula && !pending && (kind === "modpack" ? pack !== null : kind === "mods" && modsFrom === "instance" ? modInstance !== null : fromInstance !== null || shownVersion !== null);
  const newWorld = fromWorld === null;

  // How it looks in the game's server list. Until it's changed it follows the rest: the server's name,
  // and the icon of the instance it's made from (or its kind's). A modpack may bring its own icon.
  const shownName = name.trim() || suggestedName;
  const runsLoader = fromInstance?.loader ?? (kind === "mods" ? loader : kind === "modpack" ? (pack?.pack?.loader ?? "vanilla") : "vanilla");
  const runsVersion = kind === "modpack" ? (pack?.pack?.gameVersion ?? null) : (fromInstance?.gameVersion ?? shownVersion);
  const font = useGameFont(runsVersion);
  const [ownWords, setOwnWords] = useState<{ message: Message; name: string } | null>(null);
  const [ownIcon, setOwnIcon] = useState<{ icon: string | null } | null>(null);
  const [styling, setStyling] = useState(false);
  const [givenIcon, setGivenIcon] = useState<string | null>(null);
  const iconIndex = builtinIcon(fromInstance?.icon) ?? DEFAULT_ICONS[fromInstance?.loader ?? (kind === "mods" ? loader : kind === "modpack" ? (pack?.pack?.loader ?? "vanilla") : "vanilla")];
  useEffect(() => {
    let active = true;
    void builtinServerIcon(iconIndex).then((icon) => active && setGivenIcon(icon), () => undefined);
    return () => {
      active = false;
    };
  }, [iconIndex]);
  const look = useMemo<Look>(() => {
    const icon = ownIcon ? ownIcon.icon : kind === "modpack" ? null : givenIcon;
    if (!ownWords) return { message: [{ letters: lettersOf(shownName), centered: false }, emptyLine()], icon };
    // A first line that's the server's name, coloured, changes with the name.
    const [first, second] = ownWords.message;
    const named = shownName !== ownWords.name && plainText(first) === ownWords.name;
    return { message: named ? [{ ...first, letters: typeInto(first.letters, shownName) }, second] : ownWords.message, icon };
  }, [ownWords, ownIcon, shownName, kind, givenIcon]);
  const changeLook = (next: Look) => {
    if (next.message !== look.message) setOwnWords({ message: next.message, name: shownName });
    if (next.icon !== look.icon) setOwnIcon({ icon: next.icon });
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!ready) return;
    setPending(true);
    setError(null);
    const properties: [string, string][] = [
      ["difficulty", difficulty],
      ["gamemode", gameMode],
    ];
    if (newWorld && seed.trim()) properties.push(["level-seed", seed.trim()]);
    if (ownWords && font) properties.push(["motd", writeMessage(look.message, font.measure)]);
    const isPublic = reach === "anyone";
    try {
      const made =
        kind === "modpack" && pack
          ? await createServerFromModpack({ path: pack.path, name: name.trim() || suggestedName, properties, eula, public: isPublic, listIcon: look.icon })
          : await createHostedServer({
              name: name.trim() || suggestedName,
              gameVersion: fromInstance?.gameVersion ?? shownVersion ?? "",
              loader: fromInstance?.loader ?? (kind === "mods" ? loader : "vanilla"),
              loaderVersion: fromInstance?.loaderVersion ?? null,
              instanceId: fromInstance?.id ?? null,
              world: fromInstance && fromWorld ? { instanceId: fromInstance.id, folder: fromWorld.folder } : null,
              properties,
              eula,
              software: kind === "plugins" ? software : null,
              public: isPublic,
              listIcon: look.icon,
            });
      onClose();
      openHosted(made.id);
      // Anyone with the address: approve playit once in the browser while the server sets up
      // (Wisp gives every server its address the moment it's approved).
      if (isPublic && playit?.builtIn && !playitWorks(playit)) {
        void linkPlayit().catch((failure: unknown) => notify({ tone: "info", title: "Couldn't open playit.gg", body: failure instanceof Error ? failure.message : String(failure) }));
      }
      // Straight on: setting up the first time downloads the server's files.
      await startHostedServer(made.id).catch((failure: unknown) =>
        notify({ tone: "info", title: `Couldn't start ${made.name}`, body: failure instanceof Error ? failure.message : String(failure) }),
      );
    } catch (failure: unknown) {
      setError(failure instanceof Error ? failure.message : String(failure));
      setPending(false);
    }
  };

  const versionPicker = (
    <Field label="Minecraft version">
      <Select
      label="Minecraft version"
      value={shownVersion ?? ""}
      options={versionOptions.length > 0 ? versionOptions : [{ value: "", label: versions.status === "error" || softwareVersions?.length === 0 ? "Couldn't load the versions" : "Loading versions…" }]}
        onChange={setVersion}
        searchable
      />
    </Field>
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      wide
      title="Host a server"
      description="It runs on this computer and costs nothing. Friends with Wisp join with one click, mods and skins included."
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" form={FORM_ID} icon={Server} disabled={!ready}>
            {pending ? "Making it…" : "Create and start"}
          </Button>
        </>
      }
    >
      <form id={FORM_ID} onSubmit={submit} className="flex flex-col gap-5">
        <div className="flex flex-col gap-2">
          <span className="text-[13px] font-semibold text-mute">What kind of server</span>
          <div role="radiogroup" aria-label="What kind of server" className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
            {KINDS.map((option) => {
              const chosen = option.value === kind;
              const Icon = option.icon;
              return (
                <button
                  key={option.value}
                  type="button"
                  role="radio"
                  aria-checked={chosen}
                  aria-pressed={chosen}
                  onClick={() => setKind(option.value)}
                  className={cn(
                    "ui-card flex flex-col items-start gap-2 rounded-[18px] border p-3.5 text-left transition-colors duration-200",
                    chosen ? "border-cream/60 bg-cream/10" : "border-cream/10 bg-ink-900/40 hover:border-cream/30",
                  )}
                >
                  <Icon size={20} className={chosen ? "text-cream" : "text-cream-300"} aria-hidden="true" />
                  <span className="font-display text-[15px] font-bold leading-tight">{option.label}</span>
                  <span className="text-xs leading-snug text-mute">{option.note}</span>
                </button>
              );
            })}
          </div>
        </div>

        {kind === "vanilla" && (
          <div className="flex flex-col gap-4">
            {vanillaWorlds.length > 0 && (
              <Field label="World">
              <Select
                label="World"
                value={vanillaWorld}
                options={[
                  { value: NEW_WORLD, label: "A new world" },
                  ...vanillaWorlds.map((candidate) => ({ value: worldKey(candidate.instanceId, candidate.folder), label: candidate.name, note: instances.find((owner) => owner.id === candidate.instanceId)?.name })),
                ]}
                onChange={setVanillaWorld}
              />
              </Field>
            )}
            {vanillaInstance ? (
              <p className="-mt-2 text-xs leading-relaxed text-mute">
                The server gets a copy of it and runs Minecraft {vanillaInstance.gameVersion}, like {vanillaInstance.name}. Your singleplayer world stays as it is.
              </p>
            ) : (
              versionPicker
            )}
          </div>
        )}

        {kind === "plugins" && (
          <div className="flex flex-col gap-4">
            <div className="flex flex-col gap-2">
              <span className="text-[13px] font-semibold text-mute">Runs</span>
              <Chips label="Runs" value={software} options={SOFTWARE} onChange={setSoftware} />
              <p className="text-xs leading-relaxed text-mute">{SOFTWARE_NOTE[software]} Add plugins on its Plugins tab.</p>
            </div>
            {versionPicker}
          </div>
        )}

        {kind === "mods" && (
          <div className="flex flex-col gap-4">
            {moddedInstances.length > 0 && <Segmented label="Start from" value={modsFrom} options={MODS_FROM} onChange={setModsFrom} />}
            {modsFrom === "instance" && moddedInstances.length > 0 ? (
              <>
                <InstancePicker instances={moddedInstances} value={instanceId} onChange={setInstanceId} label="Play it with" />
                <p className="-mt-2 text-xs leading-relaxed text-mute">
                  The server runs {modInstance ? `${loaderName(modInstance.loader)} ${modInstance.gameVersion}` : "the instance's version"} with the instance's mods. Wisp leaves out the ones that only run in the game, and
                  friends who join get the same mods by themselves.
                </p>
                <Field label="World">
                  <Select label="World" value={modWorld} options={[{ value: NEW_WORLD, label: "A new world" }, ...modWorlds.map((candidate) => ({ value: candidate.folder, label: candidate.name }))]} onChange={setModWorld} />
                </Field>
                {!newWorld && <p className="-mt-2 text-xs leading-relaxed text-mute">The server gets a copy: your singleplayer world stays as it is, and you keep your things when you join.</p>}
              </>
            ) : (
              <>
                <div className="flex flex-col gap-2">
                  <span className="text-[13px] font-semibold text-mute">Mod loader</span>
                  <Chips label="Mod loader" value={loader} options={LOADERS} onChange={setLoader} />
                  <p className="text-xs leading-relaxed text-mute">Add mods on its Mods tab, with what they need. Friends who join through Wisp get the ones they need by themselves.</p>
                </div>
                {versionPicker}
              </>
            )}
          </div>
        )}

        {kind === "modpack" && (
          <div className="flex flex-col gap-3">
            <button
              type="button"
              onClick={() => void choosePack()}
              className="flex items-center gap-3 rounded-[18px] border border-dashed border-cream/20 bg-cream/4 p-4 text-left transition-colors hover:border-cream/40"
            >
              <FileArchive size={22} className="shrink-0 text-ember-soft" aria-hidden="true" />
              <span className="min-w-0 flex-1">
                <span className="block truncate text-sm font-bold">{pack ? (pack.pack?.name ?? pack.fileName) : "Choose a modpack file"}</span>
                <span className="block truncate text-xs text-mute">
                  {pack?.pack ? `${loaderName(pack.pack.loader)} ${pack.pack.gameVersion}${pack.pack.version ? ` · ${pack.pack.version}` : ""}` : "A .mrpack from Modrinth, or a CurseForge zip"}
                </span>
              </span>
              <span className="shrink-0 text-xs font-bold text-cream-300">{pack ? "Change" : "Browse"}</span>
            </button>
            {packError && <p className="rounded-xl bg-coral/10 px-3.5 py-2.5 text-sm text-coral">{packError}</p>}
            <p className="-mt-1 text-xs leading-relaxed text-mute">
              It becomes an instance too, which is what players join with: friends get its mods by themselves. The server runs the ones that work on a server, with the pack's own server files.
            </p>
          </div>
        )}

        {(kind !== "modpack" || pack) && (
          <p className="ui-well flex items-start gap-2.5 rounded-xl bg-ink-900/60 px-3.5 py-2.5 text-xs leading-relaxed text-mute">
            <Smartphone size={14} className="mt-0.5 shrink-0" aria-hidden="true" />
            {phonesNote({ software: kind === "plugins" ? software : null, loader: runsLoader, version: runsVersion }, phonesVersion)}
          </p>
        )}

        <TextField label="Name" value={name} onChange={setName} placeholder={suggestedName} maxLength={48} />

        <div className="flex flex-col gap-2">
          <div className="flex items-center gap-3">
            <span className="min-w-0 flex-1 text-[13px] font-semibold text-mute">How it looks in everyone's server list</span>
            <button type="button" aria-expanded={styling} onClick={() => setStyling((open) => !open)} className="flex items-center gap-1 rounded-full px-2 py-1 text-xs font-bold text-cream-300 transition-colors hover:text-cream">
              {styling ? "Done" : "Make it yours"}
              <ChevronDown size={14} className={cn("transition-transform duration-300", styling && "rotate-180")} aria-hidden="true" />
            </button>
          </div>
          <AnimatePresence mode="popLayout" initial={false}>
            <m.div key={styling ? "edit" : "see"} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.18 }}>
              {styling ? (
                <LookEditor compact name={shownName} version={runsVersion} players={0} maxPlayers={10} value={look} onChange={changeLook} />
              ) : (
                <ServerListPreview compact name={shownName} message={look.message} icon={look.icon} players={0} maxPlayers={10} version={runsVersion} onSpot={() => setStyling(true)} />
              )}
            </m.div>
          </AnimatePresence>
        </div>

        <div className="grid gap-4 sm:grid-cols-2">
          <div className="flex flex-col gap-2">
            <span className="text-[13px] font-semibold text-mute">Difficulty</span>
            <Chips label="Difficulty" value={difficulty} options={DIFFICULTIES} onChange={setDifficulty} />
          </div>
          <div className="flex flex-col gap-2">
            <span className="text-[13px] font-semibold text-mute">Game mode</span>
            <Chips label="Game mode" value={gameMode} options={GAME_MODES} onChange={setGameMode} />
          </div>
        </div>
        {newWorld && <TextField label="Seed (optional)" value={seed} onChange={setSeed} placeholder="Leave empty for a random world" icon={<Globe2 size={15} className="text-mute" aria-hidden="true" />} maxLength={64} />}

        <div className="flex flex-col gap-2">
          <span className="text-[13px] font-semibold text-mute">Who can join</span>
          <Chips label="Who can join" value={reach} options={REACHES} onChange={setReach} />
          <p className="text-xs leading-relaxed text-mute">
            {reach === "friends"
              ? "Friends join from their Friends page or with the server's Wisp code, from anywhere. No address to set up. You can make it public later."
              : !playit?.builtIn
                ? "Its Connections tab walks you through a free address from playit.gg. The whitelist still decides who gets in."
                : playitWorks(playit)
                  ? "Wisp gets it a free playit.gg address when it starts, and keeps it working. The whitelist still decides who gets in."
                  : playit.linked
                    ? "playit.gg doesn't know this computer any more, so Wisp opens it for you to approve once while the server sets up. Sign in there rather than as a guest, so the address lasts. The whitelist still decides who gets in."
                    : "A free playit.gg address, nothing to install: Wisp opens playit.gg so you can approve it once while the server sets up, and keeps every server's address working after that. The whitelist still decides who gets in."}
          </p>
        </div>

        <div className="flex flex-col gap-2 rounded-[18px] bg-cream/4 p-3.5">
          <label className="flex cursor-pointer items-start gap-3">
            <input type="checkbox" checked={eula} onChange={(event) => setEula(event.target.checked)} className="mt-0.5 size-4 shrink-0 accent-[#f4eee4]" />
            <span className="text-sm leading-relaxed text-cream-200">
              I agree to the Minecraft End User License Agreement, which every server needs.{" "}
              <button type="button" onClick={() => void openExternal(EULA)} className="inline-flex items-center gap-1 font-bold text-cream underline-offset-4 hover:underline">
                Read it
                <ExternalLink size={12} aria-hidden="true" />
              </button>
            </span>
          </label>
          <p className="flex items-start gap-2 text-xs leading-relaxed text-mute">
            <ShieldCheck size={14} className="mt-0.5 shrink-0" aria-hidden="true" />
            {canAddOfflineAccounts
              ? "Only people you let in can join: friends you invite, and anyone you add to its whitelist. Until Microsoft sign-in is in, players sign in through Wisp with offline accounts (and their Wisp skins), so share it only with friends."
              : "Only people you let in can join: friends you invite, and anyone you add to its whitelist."}
          </p>
        </div>
        {error && <p className="rounded-xl bg-coral/10 px-3.5 py-2.5 text-sm text-coral">{error}</p>}
      </form>
    </Dialog>
  );
}

/** A visible label over a control (Select names itself only for screen readers). */
function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <span className="text-[13px] font-semibold text-mute">{label}</span>
      {children}
    </div>
  );
}

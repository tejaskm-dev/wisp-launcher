// Every Rust build on this computer goes through here, always with the same options:
//
//   pnpm rust check               does it compile?
//   pnpm rust test [name]         the tests (all, or those with this name)
//   pnpm rust example <name> ...  build and run one of wisp-core's examples
//   pnpm rust tidy [--dry-run]    only clear old copies
//
// Cargo keeps a full copy of Wisp for every different set of options and never deletes one: that's
// how target/ grew to 66 GB. So the options stay the same, and old copies go after every build.
// Other people's libraries stay, since they're what takes long to build.
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, lstatSync, readdirSync, rmSync, statfsSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const OURS = ["wisp", "wisp-core", "wisp-phone"];
const OPTIONS = [...OURS.flatMap((name) => ["-p", name]), "--features", OURS.map((name) => `${name}/playit`).join(",")];

/** Copies kept of each part of Wisp: one for these options, one for `pnpm tauri dev`. */
const KEEP = 2;
/** Saved states can't be told apart as the app's, the tests' or a check's, so a few more stay. */
const KEEP_STATES = 4;
/** Examples are run now and then: the last copy stays this long. */
const EXAMPLE_DAYS = 2;

const list = (folder) => (existsSync(folder) ? readdirSync(folder, { withFileTypes: true }) : []);
const folders = (folder) => list(folder).filter((entry) => entry.isDirectory()).map((entry) => entry.name);
const changed = (path) => lstatSync(path).mtimeMs;

/** Of `copies` ({ path, kind, at, example }), the ones no longer needed. */
export function old(copies, keep, now = Date.now()) {
  const seen = new Map();
  return [...copies]
    .sort((a, b) => b.at - a.at)
    .filter(({ kind, at, example }) => {
      const before = seen.get(kind) ?? 0;
      seen.set(kind, before + 1);
      return example ? before >= 1 || now - at > EXAMPLE_DAYS * 86_400_000 : before >= keep;
    })
    .map(({ path }) => path);
}

/** What can go from one build folder, such as target/debug. */
function leftovers(profile) {
  const parts = [];
  for (const name of OURS) {
    for (const copy of folders(join(profile, "build", name))) {
      const path = join(profile, "build", name, copy);
      const unit = list(join(path, "fingerprint")).find((file) => file.name.endsWith(".json"))?.name.slice(0, -5);
      if (!unit) continue;
      const whole = list(join(path, "out")).some((file) => /\.(rlib|a)$/.test(file.name));
      const example = /^(test-)?(example|integration-test)-/.test(unit);
      parts.push({ path, kind: `${name} ${unit} ${whole}`, at: changed(join(path, "fingerprint")), example });
    }
  }
  const crates = new Set([...OURS.map((name) => name.replace("-", "_")), "build_script_build"]);
  const states = folders(join(profile, "incremental")).map((name) => {
    const path = join(profile, "incremental", name);
    const kind = name.slice(0, name.lastIndexOf("-"));
    return { path, kind, at: changed(path), example: !crates.has(kind) };
  });
  const programs = list(join(profile, "examples")).map(({ name }) => {
    const path = join(profile, "examples", name);
    return { path, kind: name, at: changed(path), example: true };
  });
  return [...old(parts, KEEP), ...old(states, KEEP_STATES), ...old(programs, 1)];
}

function building() {
  try {
    if (process.platform === "win32") return /\b(cargo|rustc)\.exe/i.test(execFileSync("tasklist", { encoding: "utf8" }));
    return ["cargo", "rustc"].some((name) => spawnSync("pgrep", ["-x", name]).status === 0);
  } catch {
    return true;
  }
}

export function tidy({ dry = false } = {}) {
  const target = join(root, "target");
  if (process.env.CI || !existsSync(join(target, "CACHEDIR.TAG"))) return;
  if (!dry && building()) return console.log("Another build is running, so old copies stay until the next one.");
  const profiles = [target, ...folders(target).map((name) => join(target, name))]
    .flatMap((folder) => ["debug", "release"].map((name) => join(folder, name)))
    .filter(existsSync);
  const going = profiles.flatMap(leftovers);
  if (dry) return console.log(going.join("\n") || "Nothing old to clear.");
  if (!going.length) return;
  const free = () => ((disk) => disk.bavail * disk.bsize)(statfsSync(target));
  const before = free();
  for (const path of going) rmSync(path, { recursive: true, force: true });
  console.log(`Cleared ${going.length} old build copies (${Math.max(0, (free() - before) / 1e9).toFixed(1)} GB).`);
}

function cargo(...args) {
  const own = join(homedir(), ".cargo", "bin", process.platform === "win32" ? "cargo.exe" : "cargo");
  const run = spawnSync(existsSync(own) ? own : "cargo", args, { cwd: root, stdio: "inherit" });
  if (run.error) console.error(run.error.message);
  return run.status ?? 1;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [what, ...rest] = process.argv.slice(2);
  let status = 0;
  if (what === "check") status = cargo("check", ...OPTIONS, "--locked", ...rest);
  else if (what === "test") status = cargo("test", ...OPTIONS, "--locked", "--lib", "--bins", ...rest);
  else if (what === "example" && rest[0]) {
    status = cargo("build", ...OPTIONS, "--locked", "--example", rest[0]);
    const program = join(root, "target", "debug", "examples", rest[0] + (process.platform === "win32" ? ".exe" : ""));
    if (!status) status = spawnSync(program, rest.slice(1), { cwd: root, stdio: "inherit" }).status ?? 1;
  } else if (what !== "tidy") {
    console.error("pnpm rust check | test [name] | example <name> ... | tidy [--dry-run]");
    process.exit(2);
  }
  tidy({ dry: what === "tidy" && rest.includes("--dry-run") });
  process.exit(status);
}

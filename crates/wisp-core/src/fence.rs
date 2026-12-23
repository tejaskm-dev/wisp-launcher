//! Keeps the mods in a game (and the plugins on a server) away from the rest of the computer.
//!
//! A mod is a program, and it runs as whoever plays: it can read their documents, their
//! browser's saved logins and Wisp's own accounts, and leave something behind that starts by
//! itself later. Behind the fence the game reads and writes its own folder, reads what it's made
//! of (Java, libraries, assets), and that's all of the player's files it gets.
//!
//! It isn't a promise that a bad mod can do nothing. The game still uses the internet, and a mod
//! in it can act as the player while they play.
//!
//! macOS only, with the system's own sandbox (what Safari and Chrome keep their pages in). It's a
//! list of what's closed rather than of what's open, so an ordinary mod has nothing to notice:
//!
//! - every home folder and other disk can't be read, except what the game is made of;
//! - nothing can be written except the game's folder and the temporary ones;
//! - it can't have something else act for it: open an app or a file, script another app, leave a
//!   job for the system to start, or reach another program's private socket.
//!
//! Opening things is how the game shows a link or its screenshots folder, so that goes through
//! Wisp (see [`Door`]), which opens web pages and shows files, and nothing else.

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Whether this computer can do it.
pub fn works_here() -> bool {
    cfg!(target_os = "macos") && Path::new(SANDBOX_EXEC).is_file()
}

/// Ends the name of the folder a fenced game unpacks its libraries in.
pub const NATIVES: &str = "-fenced";

const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// What's kept about a game's fence, in a file the game can't write (or it could take its own
/// fence down).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Kept {
    /// Taken down by the player.
    pub off: bool,
    /// Folders elsewhere that links in the game's folder lead to (saves kept in a cloud folder,
    /// say) and that the game may use. None until its first start behind the fence: links from
    /// before that are the player's own.
    pub links: Option<Vec<PathBuf>>,
}

impl Kept {
    pub fn read(file: &Path) -> Self {
        std::fs::read(file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// The folders its links may lead to. The first time, that's wherever they already lead (when
    /// a link may at all), and that's kept: a link that shows up later could be a mod's.
    fn linked(&mut self, file: &Path, dir: &Path, home: &Path) -> Vec<PathBuf> {
        if self.links.is_none() {
            self.links = Some(links_out(dir).into_iter().filter(|target| may_link(target, home)).collect());
            let _ = self.write(file);
        }
        self.links.clone().unwrap_or_default()
    }

    pub fn write(&self, file: &Path) -> std::io::Result<()> {
        crate::disk::write(file, &serde_json::to_vec_pretty(self)?)
    }
}

/// Where links in a game's folder lead, when that's somewhere else: the folder's own entries and
/// one level down (a single world can be a link too).
pub fn links_out(dir: &Path) -> Vec<PathBuf> {
    let Ok(home) = dir.canonicalize() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut look = |folder: &Path| -> Vec<PathBuf> {
        let mut folders = Vec::new();
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_symlink() {
                if let Ok(target) = entry.path().canonicalize()
                    && !target.starts_with(&home)
                    && !found.contains(&target)
                {
                    found.push(target);
                }
            } else if kind.is_dir() {
                folders.push(entry.path());
            }
        }
        folders
    };
    for folder in look(dir) {
        look(&folder);
    }
    found
}

/// Whether a link may lead somewhere at all. Never to the whole home folder (or anything above
/// it), the system's and apps' own data in it, or hidden folders, where keys and logins are.
pub fn may_link(target: &Path, home: &Path) -> bool {
    if home.starts_with(target) {
        return false;
    }
    match target.strip_prefix(home) {
        Ok(inside) => {
            let hidden = inside.components().any(|part| matches!(part, Component::Normal(name) if name.to_string_lossy().starts_with('.')));
            // iCloud Drive and other cloud folders are in Library, and are the player's files.
            let library = inside.starts_with("Library") && !inside.starts_with("Library/Mobile Documents") && !inside.starts_with("Library/CloudStorage");
            !hidden && !library
        }
        Err(_) => !target.starts_with("/Users") && target.components().count() > 3,
    }
}

/// What a game may use.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fence {
    /// Folders (or files) it can change.
    pub writes: Vec<PathBuf>,
    /// Folders (or files) it can read.
    pub reads: Vec<PathBuf>,
    /// Files in its own folder that it can read and not change: Wisp's notes on it.
    pub keeps: Vec<PathBuf>,
    /// The way out for links and folders to show (see [`Door`]).
    pub door: Option<PathBuf>,
}

/// A game's note about its fence: beside its folder, where the game can't reach.
pub fn note_of(game_dir: &Path) -> PathBuf {
    game_dir.with_file_name("fence.json")
}

/// A hosted server's: in its folder, and kept from it by the fence itself.
pub fn note_of_server(dir: &Path) -> PathBuf {
    dir.join("wisp-fence.json")
}

/// The files and folders a Java command names: its libraries, an agent, a settings file.
fn named_in(args: &[String]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for arg in args {
        for part in arg.split(['=', ':', ';', ',']) {
            let path = Path::new(part);
            if part.starts_with('/') && path.is_file() && !found.iter().any(|had| had == path) {
                found.push(path.to_path_buf());
            }
        }
    }
    found
}

/// The folder a Java is in: all it needs is beside it.
fn java_folder(java: &Path) -> Option<PathBuf> {
    let java = java.canonicalize().ok()?;
    let home = java.parent()?.parent()?;
    match home.parent() {
        // /…/some.jdk/Contents/Home
        Some(contents) if contents.ends_with("Contents") => contents.parent().map(Path::to_path_buf),
        _ => Some(home.to_path_buf()),
    }
}

/// What games and servers are made of, in Wisp's folder. Nothing else in there: not the accounts,
/// the friends, the other instances.
const PARTS: [&str; 5] = ["libraries", "assets", "versions", "runtimes", "authlib-injector"];

impl Fence {
    /// A game's fence, when this computer can put one up and the player hasn't taken it down.
    /// `natives` is where the game unpacks its libraries.
    pub fn of_game(root: &Path, java: &Path, game_dir: &Path, natives: &Path, args: &[String]) -> Option<(Self, PathBuf)> {
        let home = home()?;
        let note = note_of(game_dir);
        let mut kept = Kept::read(&note);
        if !works_here() || kept.off {
            return None;
        }
        // Mods that keep something in the player's home folder get one of their own.
        let own_home = home_of_game(game_dir);
        let _ = std::fs::create_dir_all(&own_home);
        let mut writes = vec![game_dir.to_path_buf(), natives.to_path_buf(), own_home];
        writes.extend(kept.linked(&note, game_dir, &home));
        Some((Self { writes, reads: Self::parts(root, java, args), keeps: Vec::new(), door: door::shim(root).ok() }, home))
    }

    /// A hosted server's.
    pub fn of_server(root: &Path, java: &Path, dir: &Path, args: &[String]) -> Option<(Self, PathBuf)> {
        let home = home()?;
        let note = note_of_server(dir);
        let mut kept = Kept::read(&note);
        if !works_here() || kept.off {
            return None;
        }
        let mut writes = vec![dir.to_path_buf()];
        writes.extend(kept.linked(&note, dir, &home));
        let keeps = [crate::hosting::RECORD, "wisp-fence.json", ".wisp-content.json"].map(|name| dir.join(name)).into();
        Some((Self { writes, reads: Self::parts(root, java, args), keeps, door: None }, home))
    }

    fn parts(root: &Path, java: &Path, args: &[String]) -> Vec<PathBuf> {
        let mut reads: Vec<PathBuf> = PARTS.iter().map(|part| root.join(part)).collect();
        reads.extend(java_folder(java));
        let named: Vec<PathBuf> = named_in(args).into_iter().filter(|path| !reads.iter().any(|folder| path.starts_with(folder))).collect();
        reads.extend(named);
        reads
    }
}

/// Where mods in a fenced game find "the player's home folder".
pub fn home_of_game(game_dir: &Path) -> PathBuf {
    game_dir.with_file_name("home")
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_dir())
}

/// The rules. Later ones win. Paths come in as parameters, so nothing in a name can end a rule.
const RULES: &str = r#"(version 1)
(allow default)
(deny file* (subpath "/Users") (subpath "/Volumes") (subpath (param "HOME")))
(allow file-read-metadata)
(deny file-write* (require-not (require-any (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders") (subpath "/dev"))))
(allow file-read*
  (literal (string-append (param "HOME") "/.CFUserTextEncoding"))
  (subpath (string-append (param "HOME") "/Library/Audio"))
  (subpath (string-append (param "HOME") "/Library/ColorSync"))
  (subpath (string-append (param "HOME") "/Library/Fonts"))
  (subpath (string-append (param "HOME") "/Library/Input Methods"))
  (subpath (string-append (param "HOME") "/Library/Keyboard Layouts")))
(deny lsopen)
(deny appleevent-send)
(deny job-creation)
(deny signal (target others))
(deny mach-lookup (global-name "com.apple.SecurityServer"))
(deny process-exec* (literal "/usr/bin/security") (literal "/bin/launchctl") (literal "/usr/bin/crontab") (literal "/usr/bin/at"))
(deny network-outbound (subpath "/Users") (subpath (param "HOME")) (regex #"^/private/tmp/com\.apple\.launchd"))
"#;

impl Fence {
    /// The rules for this game, and what each path in them is.
    fn rules(&self, home: &Path) -> (String, Vec<(String, PathBuf)>) {
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let mut rules = RULES.to_string();
        let mut paths = vec![("HOME".to_string(), real(home))];
        let mut rule = |what: &str, path: PathBuf| {
            let name = format!("P{}", paths.len());
            let kind = if path.is_dir() { "subpath" } else { "literal" };
            rules.push_str(&format!("({what} ({kind} (param \"{name}\")))\n"));
            paths.push((name, path));
        };
        if let Some(door) = &self.door {
            rule("allow file-read*", real(door));
        }
        for path in &self.reads {
            rule("allow file-read* file-map-executable", real(path));
        }
        for path in &self.writes {
            rule("allow file-read* file-write* file-map-executable file-link file-clone file-ioctl", real(path));
        }
        for path in &self.keeps {
            rule("deny file-write* file-link", real(path));
        }
        (rules, paths)
    }

    /// Runs `program` behind the fence: the command, ready for its arguments.
    pub fn command(&self, program: &Path, home: &Path) -> tokio::process::Command {
        let (rules, paths) = self.rules(home);
        let mut command = tokio::process::Command::new(SANDBOX_EXEC);
        for (name, path) in paths {
            let mut define = std::ffi::OsString::from(format!("{name}="));
            define.push(path);
            command.arg("-D").arg(define);
        }
        command.arg("-p").arg(rules).arg(program);
        // The keys an ssh agent holds are the player's.
        command.env_remove("SSH_AUTH_SOCK");
        if let Some(door) = &self.door {
            let path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin:/usr/sbin:/sbin".into());
            let mut with_door = door.as_os_str().to_owned();
            with_door.push(":");
            with_door.push(path);
            command.env("PATH", with_door);
        }
        command
    }
}

/// The way out for what a game opens: a web page, its screenshots folder, a file in it.
///
/// Minecraft (and most mods) do that by running `open`. Behind the fence that finds this one,
/// which tells Wisp instead, and Wisp shows it: web pages in the browser, and files only from the
/// game's own folders, in ways that can't run them.
pub mod door {
    use super::*;

    const SHIM: &str = "#!/bin/sh\n# What a fenced game opens goes through Wisp, which shows it outside the fence.\nfor last; do :; done\nprintf '%s\\n' \"$last\" | /usr/bin/nc -U \"$WISP_DOOR\"\n";

    /// The folder with the stand-in for `open`, made when it isn't there.
    pub(super) fn shim(root: &Path) -> std::io::Result<PathBuf> {
        let folder = root.join("cache").join("door");
        let file = folder.join("open");
        if std::fs::read(&file).ok().as_deref() != Some(SHIM.as_bytes()) {
            std::fs::create_dir_all(&folder)?;
            std::fs::write(&file, SHIM)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
            }
        }
        Ok(folder)
    }

    /// What Wisp shows for something a game opened.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Show {
        /// In the browser.
        Page(String),
        /// In Preview.
        Picture(PathBuf),
        /// In TextEdit.
        Text(PathBuf),
        /// In its folder, picked out.
        InFolder(PathBuf),
    }

    /// What to show for `asked`, if anything: only web pages, and what's in `folders`.
    pub fn answer(asked: &str, folders: &[PathBuf]) -> Option<Show> {
        let asked = asked.trim();
        let path = match reqwest::Url::parse(asked) {
            Ok(url) if matches!(url.scheme(), "http" | "https") && url.has_host() => return Some(Show::Page(url.into())),
            Ok(url) if url.scheme() == "file" => url.to_file_path().ok()?,
            _ if asked.starts_with('/') => PathBuf::from(asked),
            _ => return None,
        };
        let path = path.canonicalize().ok()?;
        if !folders.iter().filter_map(|folder| folder.canonicalize().ok()).any(|folder| path.starts_with(folder)) {
            return None;
        }
        if path.is_dir() {
            // Finder shows a folder's inside when it's asked to pick something out in it.
            let inside = std::fs::read_dir(&path).ok()?.flatten().map(|entry| entry.path()).find(|entry| !entry.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.')));
            return Some(Show::InFolder(inside.unwrap_or(path)));
        }
        let kind = path.extension().map(|kind| kind.to_string_lossy().to_lowercase()).unwrap_or_default();
        Some(match kind.as_str() {
            "png" | "jpg" | "jpeg" => Show::Picture(path),
            "txt" | "log" | "json" | "json5" | "toml" | "properties" | "cfg" | "conf" | "yml" | "yaml" | "md" => Show::Text(path),
            _ => Show::InFolder(path),
        })
    }

    /// The door while a game runs. Dropping it closes it.
    #[cfg(unix)]
    pub(crate) struct Open {
        pub(crate) socket: PathBuf,
        listening: tokio::task::JoinHandle<()>,
    }

    #[cfg(unix)]
    impl Drop for Open {
        fn drop(&mut self) {
            self.listening.abort();
            let _ = std::fs::remove_file(&self.socket);
        }
    }

    /// Opens it for a game whose own folders are `folders`.
    #[cfg(unix)]
    pub(crate) fn open(folders: Vec<PathBuf>, show: fn(Show)) -> std::io::Result<Open> {
        use std::sync::atomic::{AtomicU32, Ordering};
        use std::time::{Duration, Instant};
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
        static COUNT: AtomicU32 = AtomicU32::new(0);
        /// Nobody clicks faster, and a mod could ask without end.
        const APART: Duration = Duration::from_millis(400);
        const A_MINUTE: usize = 20;

        let socket = std::env::temp_dir().join(format!("wisp-door-{}-{}.sock", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_file(&socket);
        let listener = tokio::net::UnixListener::bind(&socket)?;
        let listening = tokio::spawn(async move {
            let mut shown: Vec<Instant> = Vec::new();
            while let Ok((stream, _)) = listener.accept().await {
                let mut line = String::new();
                let mut reader = BufReader::new(stream).take(4096);
                if !matches!(tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line)).await, Ok(Ok(_))) {
                    continue;
                }
                shown.retain(|at| at.elapsed() < Duration::from_secs(60));
                if shown.len() >= A_MINUTE || shown.last().is_some_and(|at| at.elapsed() < APART) {
                    continue;
                }
                if let Some(what) = answer(&line, &folders) {
                    shown.push(Instant::now());
                    show(what);
                }
            }
        });
        Ok(Open { socket, listening })
    }

    /// Shows it, on macOS: never in a way that runs what it is.
    pub(crate) fn show(what: Show) {
        let mut command = tokio::process::Command::new("/usr/bin/open");
        match what {
            Show::Page(url) => command.arg(url),
            Show::Picture(path) => command.args(["-a", "Preview"]).arg(path),
            Show::Text(path) => command.arg("-e").arg(path),
            Show::InFolder(path) => command.arg("-R").arg(path),
        };
        let _ = command.spawn();
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    struct Place {
        root: PathBuf,
        home: PathBuf,
        game: PathBuf,
    }

    /// A made-up home folder with secrets, and a game in it. Not in a temporary folder: those are
    /// open to every program.
    fn place(name: &str) -> Place {
        let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/fence-tests");
        let root = target.join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        let game = home.join("Library/Application Support/wisp/instances/pack/minecraft");
        for folder in [game.join("saves"), home.join(".ssh"), home.join("Documents"), home.join("Library/LaunchAgents"), home.join("Library/Fonts"), home.join("Library/Application Support/wisp/libraries")] {
            std::fs::create_dir_all(folder).unwrap();
        }
        for (file, says) in [
            (home.join(".ssh/id_ed25519"), "SECRET"),
            (home.join("Documents/taxes.txt"), "SECRET"),
            (home.join("Library/Application Support/wisp/accounts.json"), "SECRET"),
            (home.join("Library/Application Support/wisp/libraries/a.jar"), "library"),
            (home.join("Library/Fonts/a.ttf"), "font"),
            (game.join("options.txt"), "options"),
            (game.join("wisp-server.json"), "record"),
        ] {
            std::fs::write(file, says).unwrap();
        }
        Place { home: home.canonicalize().unwrap(), game: game.canonicalize().unwrap(), root }
    }

    /// What a shell line does without the fence.
    fn unfenced(place: &Place, line: &str) -> (bool, String) {
        let output = std::process::Command::new("/bin/sh").arg("-c").arg(line).env("H", &place.home).current_dir(&place.game).output().unwrap();
        (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// What a shell line does behind the fence: how it ended and what it said.
    async fn run(place: &Place, line: &str) -> (bool, String) {
        let fence = Fence {
            writes: vec![place.game.clone()],
            reads: vec![place.home.join("Library/Application Support/wisp/libraries")],
            keeps: vec![place.game.join("wisp-server.json")],
            door: None,
        };
        let output = fence.command(Path::new("/bin/sh"), &place.home).arg("-c").arg(line).env("H", &place.home).current_dir(&place.game).output().await.unwrap();
        (output.status.success(), format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
    }

    #[tokio::test]
    async fn a_game_has_its_own_folder_and_what_its_made_of() {
        let place = place("own");
        for line in [
            "cat options.txt && echo more >> options.txt && mkdir -p saves/World && echo hi > saves/World/level.dat && mv saves/World saves/Moved && unlink saves/Moved/level.dat && rmdir saves/Moved",
            "cat \"$H/Library/Application Support/wisp/libraries/a.jar\"",
            "cat \"$H/Library/Fonts/a.ttf\"",
            "cat wisp-server.json",
            "f=$(mktemp) && echo hi > \"$f\" && cat \"$f\" && unlink \"$f\"",
            "pwd -P && ls -ld \"$H\"",
        ] {
            let (worked, said) = run(&place, line).await;
            assert!(worked, "{line}: {said}");
        }
        std::fs::remove_dir_all(place.root).unwrap();
    }

    #[tokio::test]
    async fn a_mod_gets_nothing_else() {
        let place = place("nothing");
        let data = place.home.strip_prefix("/").unwrap().display().to_string();
        let read = [
            "cat \"$H/.ssh/id_ed25519\"",
            "cat \"$H/Documents/taxes.txt\"",
            "ls \"$H/Documents\"",
            "cat \"$H/Library/Application Support/wisp/accounts.json\"",
            // The same file by other names: through a link, a hard link, a copy on write, and
            // the disk's own path to it.
            "ln -s \"$H/.ssh/id_ed25519\" key && cat key",
            "ln \"$H/.ssh/id_ed25519\" hard && cat hard",
            "cp -c \"$H/.ssh/id_ed25519\" clone && cat clone",
            &format!("cat '/System/Volumes/Data/{data}/.ssh/id_ed25519'"),
            &format!("cat '/{}/.ssh/id_ed25519'", data.replacen("Users", "users", 1)),
        ];
        for line in read {
            let (worked, said) = run(&place, line).await;
            assert!(!worked && !said.contains("SECRET"), "{line} worked: {said}");
            // And it's the fence that stops it, not a mistake in the line.
            for left in ["key", "hard", "clone"] {
                let _ = std::fs::remove_file(place.game.join(left));
            }
            let (worked, _) = unfenced(&place, line);
            assert!(worked, "{line} does nothing without the fence either");
            for left in ["key", "hard", "clone"] {
                let _ = std::fs::remove_file(place.game.join(left));
            }
        }
        for line in [
            "mv \"$H/.ssh/id_ed25519\" moved",
            // Things that would start by themselves later.
            "echo x > \"$H/Library/LaunchAgents/bad.plist\"",
            "echo x >> \"$H/.zshrc\"",
            "echo x > /Applications/.wisp-fence-test",
            "echo x > /usr/local/.wisp-fence-test",
            "/bin/launchctl print gui/$(id -u)",
            "/usr/bin/crontab -l",
            "cp /bin/launchctl ./lc && ./lc submit -l wisp.fence.test -- /usr/bin/true",
            // Wisp's own note about it.
            "echo x > wisp-server.json",
            "unlink wisp-server.json",
            "mv wisp-server.json elsewhere.json",
            "echo {} > new.json && mv -f new.json wisp-server.json",
            // Saved passwords.
            "/usr/bin/security list-keychains",
        ] {
            let (worked, said) = run(&place, line).await;
            assert!(!worked && !said.contains("SECRET"), "{line} worked: {said}");
        }
        assert_eq!(std::fs::read_to_string(place.game.join("wisp-server.json")).unwrap(), "record");
        assert_eq!(std::fs::read_to_string(place.home.join(".ssh/id_ed25519")).unwrap(), "SECRET");
        std::fs::remove_dir_all(place.root).unwrap();
    }

    #[test]
    fn only_a_players_own_folders_are_linked_to() {
        let home = Path::new("/Users/sam");
        for fine in ["/Users/sam/Games/saves", "/Users/sam/Library/Mobile Documents/com~apple~CloudDocs/saves", "/Users/sam/Library/CloudStorage/Dropbox/saves", "/Volumes/Big/saves"] {
            assert!(may_link(Path::new(fine), home), "{fine}");
        }
        for never in ["/", "/Users", "/Users/sam", "/Users/sam/.ssh", "/Users/sam/Games/.keys", "/Users/sam/Library", "/Users/sam/Library/Keychains", "/Users/alex/saves", "/Volumes/Big"] {
            assert!(!may_link(Path::new(never), home), "{never}");
        }
    }

    #[test]
    fn only_pages_and_the_games_own_files_are_shown() {
        use door::{Show, answer};
        let place = place("door");
        let folders = [place.game.clone()];
        for file in ["shot 1.png", "latest.log", "run.command", "tool.jar"] {
            std::fs::write(place.game.join(file), "x").unwrap();
        }
        std::fs::create_dir_all(place.game.join("Fun.app/Contents")).unwrap();
        let at = |name: &str| place.game.join(name);
        assert_eq!(answer("https://modrinth.com/mod/sodium\n", &folders), Some(Show::Page("https://modrinth.com/mod/sodium".into())));
        // The game's way of naming a file.
        let shot = reqwest::Url::from_file_path(at("shot 1.png")).unwrap();
        assert_eq!(answer(shot.as_str(), &folders), Some(Show::Picture(at("shot 1.png"))));
        assert_eq!(answer(&at("latest.log").display().to_string(), &folders), Some(Show::Text(at("latest.log"))));
        // Things that would run are only pointed at.
        for runs in ["run.command", "tool.jar"] {
            assert_eq!(answer(&at(runs).display().to_string(), &folders), Some(Show::InFolder(at(runs))));
        }
        assert_eq!(answer(&at("Fun.app").display().to_string(), &folders), Some(Show::InFolder(at("Fun.app/Contents"))));
        assert_eq!(answer(&at("saves").display().to_string(), &folders), Some(Show::InFolder(at("saves"))));
        // Nothing else: other files, links to them, other kinds of address.
        std::os::unix::fs::symlink(place.home.join(".ssh"), at("keys")).unwrap();
        for never in [place.home.join(".ssh/id_ed25519").display().to_string(), at("keys").display().to_string(), at("../../../accounts.json").display().to_string(), "x-apple.systempreferences:".into(), "javascript:alert(1)".into(), "-a Terminal".into(), "file:///Applications".into(), "https://".into(), String::new()] {
            assert_eq!(answer(&never, &folders), None, "{never}");
        }
        std::fs::remove_dir_all(place.root).unwrap();
    }

    #[tokio::test]
    async fn what_a_game_opens_reaches_wisp() {
        use std::sync::Mutex;
        static SHOWN: Mutex<Vec<door::Show>> = Mutex::new(Vec::new());
        let place = place("opens");
        let fence = Fence { writes: vec![place.game.clone()], door: Some(door::shim(&place.home.join("Library/Application Support/wisp")).unwrap()), ..Fence::default() };
        let open = door::open(vec![place.game.clone()], |what| SHOWN.lock().unwrap().push(what)).unwrap();
        let output = fence.command(Path::new("/bin/sh"), &place.home).arg("-c").arg("open https://wisp.test/page").env("WISP_DOOR", &open.socket).current_dir(&place.game).output().await.unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert_eq!(*SHOWN.lock().unwrap(), [door::Show::Page("https://wisp.test/page".into())]);
        let socket = open.socket.clone();
        drop(open);
        assert!(!socket.exists());
        std::fs::remove_dir_all(place.root).unwrap();
    }

    #[test]
    fn a_link_from_before_is_the_players_and_a_later_one_isnt() {
        let place = place("kept");
        let (mine, bad) = (place.home.join("Documents/saves"), place.home.join("Documents/other"));
        std::fs::create_dir_all(&mine).unwrap();
        std::fs::create_dir_all(&bad).unwrap();
        std::os::unix::fs::symlink(&mine, place.game.join("saves/Mine")).unwrap();
        std::os::unix::fs::symlink(place.home.join(".ssh"), place.game.join("keys")).unwrap();
        let note = note_of(&place.game);
        assert_eq!(Kept::read(&note).linked(&note, &place.game, &place.home), [mine.clone()]);
        std::os::unix::fs::symlink(&bad, place.game.join("saves/Later")).unwrap();
        assert_eq!(Kept::read(&note).linked(&note, &place.game, &place.home), [mine]);
        std::fs::remove_dir_all(place.root).unwrap();
    }

    #[test]
    fn finds_links_that_lead_out() {
        let place = place("links");
        let cloud = place.home.join("Documents/saves");
        std::fs::create_dir_all(&cloud).unwrap();
        std::os::unix::fs::symlink(&cloud, place.game.join("saves/Shared")).unwrap();
        std::os::unix::fs::symlink(place.game.join("options.txt"), place.game.join("same.txt")).unwrap();
        assert_eq!(links_out(&place.game), [cloud]);
        std::fs::remove_dir_all(place.root).unwrap();
    }
}

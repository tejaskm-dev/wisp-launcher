//! What Wisp finds of other launchers on this computer, or on a pretend one:
//!   pnpm rust example launchers_check [pretend home] [--bring <new folder>]
//! It only reads, unless told to bring everything into a new folder.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() {
    use std::time::Instant;
    use wisp_core::{instances::InstanceStore, launchers};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let bring = args.iter().position(|arg| arg == "--bring").map(|at| args[at + 1].clone());
    let mut places = launchers::Places::here().expect("no home folder");
    if let Some(home) = args.first().filter(|arg| !arg.starts_with("--")) {
        places = launchers::Places { home: home.into(), data: format!("{home}/data").into(), local: format!("{home}/local").into(), apps: places.apps };
    }
    let start = Instant::now();
    let found = launchers::find(&places);
    println!("looked in {:?}", start.elapsed());
    for launcher in &found {
        println!("{} (icon: {} bytes) {}", launcher.name, launcher.icon.as_ref().map_or(0, String::len), launcher.same_as.as_deref().map(|other| format!("same as {other}")).unwrap_or_default());
        for setup in &launcher.setups {
            let start = Instant::now();
            let sizes = launchers::measure(setup);
            println!("  {}: {:?} {:?} {:?}, {} worlds, {} mods, {} packs, {} bytes of mods, measured in {:?}", setup.name, setup.game_version, setup.loader, setup.loader_version, setup.worlds.len(), setup.mods, setup.packs, sizes.mods, start.elapsed());
        }
    }
    let Some(bring) = bring else { return };
    let store = InstanceStore::new(bring);
    for setup in found.iter().flat_map(|launcher| &launcher.setups) {
        let wish = launchers::Wish { setup: setup.id.clone(), name: None, worlds: None, mods: true, packs: true, screenshots: true, settings: true, servers: true };
        let start = Instant::now();
        let brought = launchers::bring_over(&store, setup, &wish, setup.game_version.clone().unwrap_or_else(|| "26.3".into()), setup.loader_version.clone(), 0, &|_| Ok(()));
        match brought {
            Ok(brought) => println!("brought {} in {:?}, {} worlds, {:?}", brought.instance.name, start.elapsed(), brought.worlds, brought.skipped),
            Err(error) => println!("couldn't bring {}: {error}", setup.name),
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}

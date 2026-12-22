//! A crash, a power cut or a full disk at every single step of a sync.

use std::path::{Path, PathBuf};

use super::computer::*;
use crate::disk::faults::{Trouble, with};
use crate::sync::engine::*;

/// B's instance and world, and A's newer ones, sent and waiting for B to bring.
fn newer_on_a(root: &Path) -> (Pc, Pc) {
    set_clock(1_700_000_000_000);
    let cloud = root.join("cloud/Wisp");
    let (a, b) = (Pc::new(root, "A", &cloud), Pc::new(root, "B", &cloud));
    a.make("Survival");
    a.write("mods/create-1.jar", b"create one");
    a.write("mods/lib.jar", b"lib one");
    a.write("config/x.toml", b"one");
    a.write("options.txt", b"fov:0.1\n");
    a.play("Home", 1, "v1");
    a.write("saves/Home/data/raids.dat", b"raids");
    a.connect();
    b.connect();
    std::fs::remove_file(a.game().join("mods/create-1.jar")).unwrap();
    a.write("mods/create-2.jar", b"create two");
    a.write("mods/lib.jar", b"lib two");
    a.write("config/x.toml", b"two");
    a.play("Home", 1, "v2");
    std::fs::remove_file(a.saves().join("Home/data/raids.dat")).unwrap();
    a.write("saves/Home/region/r.1.0.mca", b"new land");
    (a, b)
}

/// Which version of the world a computer has: whole, or it isn't one.
fn world_version(pc: &Pc) -> Option<u32> {
    let level = std::fs::read(pc.saves().join("Home/level.dat")).unwrap_or_default();
    let has = |path: &str| pc.has(&format!("saves/Home/{path}"));
    match pc.world("Home").as_str() {
        "v1" if level == super::computer::level("Home", 1, "v1") && has("data/raids.dat") && !has("region/r.1.0.mca") => Some(1),
        "v2" if level == super::computer::level("Home", 1, "v2") && !has("data/raids.dat") && has("region/r.1.0.mca") => Some(2),
        _ => None,
    }
}

fn mods_version(pc: &Pc) -> Option<u32> {
    match (ls(&pc.game().join("mods")).join(" ").as_str(), pc.read("mods/lib.jar").as_str(), pc.read("config/x.toml").as_str()) {
        ("create-1.jar lib.jar", "lib one", "one") => Some(1),
        ("create-2.jar lib.jar", "lib two", "two") => Some(2),
        _ => None,
    }
}

/// Runs one computer's sync with trouble at every step in turn, and after each checks that
/// nothing is half done and that it all comes right by itself.
fn at_every_step(name: &str, before: fn(&Path) -> (Pc, Pc), acts: fn(&(Pc, Pc)) -> &Pc, trouble: Trouble, only: Option<&'static str>) {
    let root = fresh(name);
    let steps = {
        let live = root.join("count");
        let pcs = before(&live);
        let counted = with(Trouble::None, 0, only.map(|only| live.join(only)).as_deref(), || acts(&pcs).try_sync());
        counted.result.unwrap();
        counted.steps
    };
    assert!(steps > 10, "only {steps} steps");
    let threads = 4;
    std::thread::scope(|scope| {
        for thread in 0..threads {
            let root: PathBuf = root.join(format!("t{thread}"));
            scope.spawn(move || {
                let (live, saved) = (root.join("live"), root.join("saved"));
                let pcs = before(&live);
                copy_tree(&live, &saved);
                for step in (1..=steps + 2).filter(|step| step % threads == thread) {
                    copy_tree(&saved, &live);
                    set_clock(1_700_000_900_000);
                    let pc = acts(&pcs);
                    let only = only.map(|only| live.join(only));
                    let cut = with(trouble, step, only.as_deref(), || pc.try_sync().map(|_| ()));
                    let place = format!("{trouble:?} at step {step} of {steps}, after {}: {:?}", cut.trail, cut.result);
                    // What Wisp does first when it starts again, and before any launch.
                    let stuck = finish_cut_off(&pc.data, &pc.instances, &|_| false, tick());
                    assert!(stuck.is_empty(), "{place}: {stuck:?}");
                    for pc in [&pcs.0, &pcs.1] {
                        assert!(world_version(pc).is_some(), "{} has half a world. {place}\n{:?}", pc.device.name, files_in(&pc.saves()));
                        assert!(mods_version(pc).is_some(), "{} has half its mods. {place}\n{:?}", pc.device.name, files_in(&pc.game().join("mods")));
                    }
                    // The other computer syncs next, then everything comes right.
                    let (a, b) = &pcs;
                    let other = if std::ptr::eq(pc, a) { b } else { a };
                    other.sync();
                    assert!(world_version(other).is_some() && mods_version(other).is_some(), "the other has half of it. {place}");
                    for _ in 0..3 {
                        a.sync();
                        b.sync();
                    }
                    for pc in [a, b] {
                        assert_eq!((world_version(pc), mods_version(pc)), (Some(2), Some(2)), "{} didn't get there. {place}\n{:#?}", pc.device.name, overview(&pc.data).items);
                        assert_eq!(pc.worlds().len(), 1, "{place}: {:?}", pc.worlds());
                        let state = overview(&pc.data);
                        assert!(state.items.iter().all(|item| matches!(item.state, ItemState::Synced { .. })), "{place}: {:#?}", state.items);
                    }
                }
            });
        }
    });
    done(root);
}

fn sent(root: &Path) -> (Pc, Pc) {
    let pcs = newer_on_a(root);
    pcs.0.sync();
    pcs
}

fn b(pcs: &(Pc, Pc)) -> &Pc {
    &pcs.1
}

fn a(pcs: &(Pc, Pc)) -> &Pc {
    &pcs.0
}

#[test]
fn a_crash_while_bringing() {
    at_every_step("crash-bring", sent, b, Trouble::Crash, None);
}

#[test]
fn a_power_cut_while_bringing() {
    at_every_step("power-bring", sent, b, Trouble::PowerCut { names: false }, None);
}

#[test]
fn a_power_cut_that_forgets_names_while_bringing() {
    at_every_step("power-names-bring", sent, b, Trouble::PowerCut { names: true }, None);
}

#[test]
fn a_full_disk_while_bringing() {
    at_every_step("full-bring", sent, b, Trouble::Full, Some("B"));
}

#[test]
fn a_crash_while_sending() {
    at_every_step("crash-send", newer_on_a, a, Trouble::Crash, None);
}

#[test]
fn a_power_cut_while_sending() {
    at_every_step("power-send", newer_on_a, a, Trouble::PowerCut { names: false }, None);
}

#[test]
fn a_power_cut_that_forgets_names_while_sending() {
    at_every_step("power-names-send", newer_on_a, a, Trouble::PowerCut { names: true }, None);
}

#[test]
fn a_full_disk_while_sending() {
    at_every_step("full-send", newer_on_a, a, Trouble::Full, Some("A"));
}

#[test]
fn a_full_cloud_folder_while_sending() {
    at_every_step("full-folder", newer_on_a, a, Trouble::Full, Some("cloud"));
}

#[test]
fn a_full_sync_folder_is_said_so() {
    let root = fresh("full-said");
    let (a, _b) = newer_on_a(&root);
    let full = with(Trouble::Full, 1, Some(&root.join("cloud")), || a.try_sync());
    let state = full.result.unwrap();
    assert_eq!(state.phase, Phase::Failed);
    assert_eq!(state.trouble.unwrap().kind, TroubleKind::FolderFull);
    a.sync();
    assert!(overview(&a.data).trouble.is_none(), "and it clears once there's room");
    done(root);
}

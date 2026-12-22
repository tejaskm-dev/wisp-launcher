//! What an independent review found in the finished engine: each of these failed once, because of
//! the problem it's named after.

use super::computer::*;
use crate::disk::faults::{Trouble, with};
use crate::sync::engine::*;
use crate::sync::remote::{DeviceRecord, Remote};

fn commit_file(pc: &Pc, key: &str, id: &str) -> std::path::PathBuf {
    pc.cloud.join("items").join(key).join(format!("{id}.json"))
}

fn rename(pc: &Pc, from: &str, to: &str) {
    std::fs::rename(pc.saves().join(from), pc.saves().join(to)).unwrap();
}

/// Home is called Castle for a while, then Home again. A backup copy called Castle made later is
/// taken for it, through the place that was never forgotten.
#[test]
fn stale_place_sends_a_backup_copy_over_the_world() {
    let (root, a, b) = pair("rv-place-copy");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    rename(&a, "Home", "Castle");
    a.sync();
    rename(&a, "Castle", "Home");
    a.sync();
    a.play("Home", 1, "v2");
    a.sync();
    b.sync();
    assert_eq!(b.world("Home"), "v2");
    copy_tree(&a.saves().join("Home"), &a.saves().join("Castle")); // a backup by hand
    a.play("Home", 1, "v3");
    a.sync();
    b.sync();
    println!("A {:?}\nB {:?}\nplaces {:?}", a.worlds(), b.worlds(), a.state().places);
    assert_eq!(b.world("Home"), "v3");
    a.play("Castle", 1, "an experiment in the backup");
    a.sync();
    b.sync();
    println!("A {:?}\nB {:?}", a.worlds(), b.worlds());
    assert_eq!(b.world("Home"), "v3");
    done(root);
}

/// The same with a new world called Castle.
#[test]
fn stale_place_parts_a_world_from_its_history() {
    let (root, a, b) = pair("rv-place-new");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    rename(&a, "Home", "Castle");
    a.sync();
    rename(&a, "Castle", "Home");
    a.sync();
    a.play("Castle", 2, "new castle");
    a.sync();
    a.play("Home", 1, "v2");
    a.sync();
    b.sync();
    println!("A {:?}\nB {:?}\nplaces {:?}", a.worlds(), b.worlds(), a.state().places);
    assert_eq!(b.world("Home"), "v2");
    done(root);
}

/// Over 200 syncs, the newest commit goes missing from the folder: the world is taken back.
#[test]
fn a_long_history_and_a_lost_commit_take_a_world_back() {
    let (root, a, _b) = pair("rv-200");
    a.make("Survival");
    a.play("Home", 1, "v0");
    a.connect();
    for n in 1..=230 {
        a.play("Home", 1, &format!("v{n}"));
        a.sync();
        later(DAY);
    }
    let key = a.key("Home");
    let remote = Remote::new(&a.cloud, "x");
    let last = remote.history(&key).unwrap().commits.pop().unwrap();
    std::fs::remove_file(commit_file(&a, &key, &last.id)).unwrap();
    for _ in 0..3 {
        a.sync();
        println!("{} {:?}", a.world("Home"), state_of(&overview(&a.data), "Home"));
        later(15 * MINUTE);
    }
    println!("kept for good: {}", a.kept("v230"));
    assert_eq!(a.world("Home"), "v230");
    done(root);
}

/// B's evening was put aside, and B was away until that was tidied: its copy isn't kept for good.
#[test]
fn away_until_the_choice_was_tidied_loses_an_evening() {
    let (root, a, b) = apart("rv-away");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    meet(&[&a, &b]);
    b.connect();
    b.play("Home", 1, "B's evening");
    b.sync();
    a.play("Home", 1, "A's evening");
    a.sync();
    meet(&[&a, &b]);
    println!("{:?}", a.sync().settled);
    assert_eq!(a.world("Home"), "A's evening");
    for n in 0..40 {
        later(DAY);
        a.play("Home", 1, &format!("A {n}"));
        a.sync();
    }
    // B's cloud app catches up: its folder is what A's is.
    copy_tree(&a.cloud, &b.cloud);
    b.sync();
    println!("{} {:?}", b.world("Home"), b.sync().settled);
    assert_eq!(b.world("Home"), "A 39");
    let id = b.only().id;
    for n in 0..15 {
        later(DAY);
        b.play("Home", 1, &format!("later {n}"));
        b.sync();
        b.snapshots.prune(&id, "Home", 10).unwrap();
    }
    let anywhere = b.snapshots.has_object(&crate::sync::sha1_of(b"B's evening")) || object(&b.cloud, b"B's evening").exists();
    println!("still anywhere: {anywhere}");
    assert!(b.kept("B's evening"));
    done(root);
}

/// One old commit file cut short for good: the item syncs once a day, and never if it's played.
#[test]
fn one_garbled_commit_stops_a_world() {
    let (root, a, b) = pair("rv-garbled");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    let key = a.key("Home");
    let first = Remote::new(&a.cloud, "x").history(&key).unwrap().commits[0].id.clone();
    a.play("Home", 1, "v2");
    a.sync();
    b.sync();
    // (A test process remembers commits it has read; a new one under the same item hasn't been.)
    let bad = commit_file(&a, &key, &first.chars().rev().collect::<String>());
    std::fs::write(&bad, b"").unwrap();
    let mut went = Vec::new();
    for day in 0..6 {
        a.play("Home", 1, &format!("day {day}"));
        let first = format!("{:?}", state_of(&a.sync(), "Home"));
        // Twice a day a sync looks in while the game is on.
        later(12 * HOUR);
        a.playing.borrow_mut().insert(a.only().id);
        a.sync();
        a.playing.borrow_mut().clear();
        later(12 * HOUR);
        b.sync();
        went.push((first, b.world("Home")));
    }
    println!("{went:#?}");
    assert_eq!(b.world("Home"), "day 5");
    done(root);
}

/// The same without ever playing during a sync: at best once a day.
#[test]
fn one_garbled_commit_waits_a_day_every_time() {
    let (root, a, b) = pair("rv-garbled-daily");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    let key = a.key("Home");
    std::fs::write(commit_file(&a, &key, &"ab".repeat(20)), b"").unwrap();
    a.sync();
    later(DAY + HOUR);
    assert!(matches!(state_of(&a.sync(), "Home"), ItemState::Synced { .. }), "after a day it goes on");
    a.play("Home", 1, "v2");
    later(HOUR);
    let state = a.sync();
    println!("{:?}", state_of(&state, "Home"));
    assert!(matches!(state_of(&state, "Home"), ItemState::Synced { .. }));
    done(root);
}

/// Sync is turned off and on again with the same folder while its cloud app hasn't filled it yet.
#[test]
fn turning_sync_on_with_a_folder_still_empty_undoes_others_configs() {
    let (root, a, b) = apart("rv-reconnect");
    a.make("Survival");
    a.write("config/x.toml", b"old");
    a.write("mods/laggy.jar", b"laggy");
    a.connect();
    meet(&[&a, &b]);
    b.connect();
    meet(&[&a, &b]);
    a.sync();
    b.write("config/x.toml", b"tuned on B for hours");
    std::fs::remove_file(b.game().join("mods/laggy.jar")).unwrap();
    b.sync();
    // A's cloud app is signed out and in; the player turns sync off and on to help it along.
    std::fs::remove_dir_all(&a.cloud).unwrap();
    std::fs::create_dir_all(&a.cloud).unwrap();
    a.with(|ctx| disconnect(ctx).unwrap());
    a.connect();
    for _ in 0..3 {
        meet(&[&a, &b]);
        a.sync();
        meet(&[&a, &b]);
        b.sync();
    }
    println!("{} {} laggy {}", a.read("config/x.toml"), b.read("config/x.toml"), b.has("mods/laggy.jar"));
    assert_eq!(b.read("config/x.toml"), "tuned on B for hours");
    assert!(!b.has("mods/laggy.jar"));
    done(root);
}

/// The clock was years ahead when the folder was first seen with less in it than others say.
#[test]
fn a_clock_put_right_waits_for_the_folder_for_ever() {
    let (root, a, _b) = pair("rv-clock-back");
    a.make("Survival");
    a.connect();
    // An item another computer once counted, and that nobody will ever bring.
    let remote = Remote::new(&a.cloud, "other");
    remote.write_device(&DeviceRecord { id: "other".into(), name: "Old PC".into(), os: "Windows".into(), seen: 1, playing: vec![], wants: vec![], items: 9 }).unwrap();
    later(2000 * DAY);
    a.sync();
    later(-2000 * DAY);
    a.play("New", 1, "v1");
    for _ in 0..30 {
        a.sync();
        later(DAY);
    }
    let state = a.sync();
    println!("{:?}", state_of(&state, "New"));
    assert!(matches!(state_of(&state, "New"), ItemState::Synced { .. }));
    done(root);
}

/// An instance's folder copied by hand: the original gets the new id, over and over.
#[test]
fn a_copied_instance_folder_gives_the_original_another_id() {
    let (root, a, b) = pair("rv-copied-folder");
    let made = a.make("Survival");
    a.write("mods/m.jar", b"m");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    let before = a.only().sync_id;
    let dir = a.instances.dir_of(&made.id).unwrap();
    copy_tree(&dir, &dir.with_file_name("survival-backup"));
    a.sync();
    a.sync();
    b.sync();
    let after = a.instances.get(&made.id).unwrap().sync_id;
    println!("{before:?} {after:?}; on B: {:?}", b.instances.list().iter().map(|i| (&i.name, &i.sync_id)).collect::<Vec<_>>());
    println!("{:#?}", overview(&a.data).items.iter().map(|i| (&i.key, &i.name, &i.instance_id)).collect::<Vec<_>>());
    assert_eq!(before, after);
    assert_eq!(b.instances.list().len(), 1);
    done(root);
}

/// "It's a new world from here on, with a key of its own": not when a deleted one had that name.
#[test]
fn a_version_brought_back_as_a_copy_replaces_another_computers_world() {
    let (root, a, b) = pair("rv-as-copy");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    a.play("Home", 1, "v2");
    a.sync();
    a.play("Home", 1, "v3");
    a.sync();
    let key = a.key("Home");
    let versions = a.with(|ctx| versions(ctx, &key).unwrap());
    a.with(|ctx| restore_version(ctx, &key, &versions[1].commit, true).unwrap());
    let copy = a.worlds().into_iter().find(|(folder, _)| folder != "Home").unwrap().0;
    b.sync();
    // B goes on in it; A has seen that, and deletes its own copy.
    b.play(&copy, 1, "B's weeks in the copy");
    b.sync();
    a.sync();
    std::fs::remove_dir_all(a.saves().join(&copy)).unwrap();
    a.sync();
    let state = a.with(|ctx| restore_version(ctx, &key, &versions[2].commit, true).unwrap());
    println!("{:?}", state.items.iter().map(|i| (&i.name, &i.world, &i.state)).collect::<Vec<_>>());
    b.sync();
    println!("A {:?}\nB {:?} kept {}", a.worlds(), b.worlds(), b.kept("B's weeks in the copy"));
    assert_eq!(b.world(&copy), "B's weeks in the copy");
    done(root);
}

/// Keeping both copies makes a new world: not under a name another world had here before.
#[test]
fn keeping_both_never_takes_an_old_worlds_name() {
    let (root, a, mut b) = pair("rv-both-name");
    b.prefs.settle_conflicts = false;
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    let own = format!("Home ({})", b.device.name);
    b.play(&own, 1, "an older one");
    b.sync();
    a.sync();
    a.play(&own, 1, "A's weeks in it");
    a.sync();
    b.sync();
    std::fs::remove_dir_all(b.saves().join(&own)).unwrap();
    b.sync();
    a.play("Home", 1, "on A");
    b.play("Home", 1, "on B");
    a.sync();
    let ItemState::Conflict { choices, .. } = state_of(&b.sync(), "Home").clone() else { panic!("no conflict") };
    let key = b.key("Home");
    b.with(|ctx| resolve(ctx, &key, Resolution::Both { commit: choices[0].commit.clone() }).unwrap());
    a.sync();
    assert_eq!(a.world(&own), "A's weeks in it");
    assert!(a.worlds().iter().any(|(_, text)| text == "on B"), "{:?}", a.worlds());
    done(root);
}

/// A file that never becomes readable is given up on, but one that's only late is still waited for.
#[test]
fn a_late_version_is_waited_for_even_beside_a_garbled_one() {
    let (root, a, b) = pair("rv-garbled-late");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    let key = a.key("Home");
    std::fs::write(commit_file(&a, &key, &"ab".repeat(20)), b"").unwrap();
    b.sync();
    later(DAY + HOUR);
    assert!(matches!(state_of(&b.sync(), "Home"), ItemState::Synced { .. }), "given up on");
    // Another one arrives by name only.
    let late = commit_file(&a, &key, &"cd".repeat(20));
    std::fs::write(&late, b"").unwrap();
    assert!(matches!(state_of(&b.sync(), "Home"), ItemState::Waiting { .. }), "the next one gets its own day");
    std::fs::remove_file(&late).unwrap();
    assert!(matches!(state_of(&b.sync(), "Home"), ItemState::Synced { .. }));
    done(root);
}

/// The sync folder is full: nothing comes down either, and Play isn't told.
#[test]
fn a_full_folder_stops_bringing_and_play_isnt_told() {
    let (root, a, b) = pair("rv-full-pull");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    a.play("Home", 1, "v2");
    a.sync();
    let id = b.only().id;
    let check = with(Trouble::Full, 1, Some(&b.cloud), || b.with(|ctx| before_launch(ctx, &id))).result.unwrap();
    println!("{check:?} phase {:?} world {}", overview(&b.data).phase, b.world("Home"));
    assert!(b.world("Home") == "v2" || !check.failed.is_empty() || check.waiting > 0);
    done(root);
}

/// One item's folder can't be opened: nothing else syncs.
#[cfg(unix)]
#[test]
fn one_unreadable_item_stops_all_the_others() {
    use std::os::unix::fs::PermissionsExt;
    let (root, a, b) = pair("rv-unreadable-item");
    a.make("Survival");
    a.play("Alpha", 1, "a1");
    a.play("Beta", 2, "b1");
    a.connect();
    b.connect();
    let alpha = a.cloud.join("items").join(a.key("Alpha"));
    for name in ["Alpha", "Beta"] {
        a.play(name, if name == "Alpha" { 1 } else { 2 }, "newer");
    }
    std::fs::set_permissions(&alpha, std::fs::Permissions::from_mode(0o000)).unwrap();
    let mut state = a.sync();
    let mut b_has = Vec::new();
    for _ in 0..3 {
        later(DAY);
        state = a.sync();
        b.sync();
        b_has = b.worlds();
    }
    std::fs::set_permissions(&alpha, std::fs::Permissions::from_mode(0o755)).unwrap();
    println!("{:?} {:?} {b_has:?}", state.phase, state.trouble);
    b.sync();
    assert_eq!(b.world("Beta"), "newer");
    done(root);
}

/// A computer that was only behind sorts out two worlds of one name: its old copy goes on top.
#[test]
fn sorting_out_two_worlds_sends_an_old_copy_over_the_newest() {
    let (root, a, b) = apart("rv-separate");
    let c = Pc::new(&root, "C", &root.join("cc/Wisp"));
    a.make("Survival");
    a.connect();
    meet(&[&a, &b, &c]);
    b.connect();
    c.connect();
    a.play("New World", 1, "castle, day 1");
    a.sync();
    meet(&[&a, &b]);
    b.sync();
    c.play("New World", 2, "another world on C");
    c.sync();
    a.play("New World", 1, "castle, day 2");
    a.sync();
    meet(&[&a, &b, &c]);
    println!("{:?}", b.sync().settled);
    for _ in 0..3 {
        meet(&[&a, &b, &c]);
        for pc in [&a, &b, &c] {
            pc.sync();
        }
    }
    println!("A {:?}\nB {:?}\nC {:?}\nkept {}", a.worlds(), b.worlds(), c.worlds(), a.kept("castle, day 2"));
    assert_eq!(a.world("New World"), "castle, day 2");
    done(root);
}

/// An update cut off halfway, then played: finishing it later would write over what was played, so
/// starting the game always finishes it first (`launch_instance`, sync on or off).
#[test]
fn finishing_an_update_after_playing_writes_over_the_game() {
    let (root, a, b) = pair("rv-unfinished");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    a.play("Home", 1, "v2");
    a.sync();
    let saved = root.join("saved");
    copy_tree(&b.data, &saved);
    for step in 1..400 {
        copy_tree(&saved, &b.data);
        with(Trouble::Crash, step, None, || b.try_sync().map(|_| ()));
        if crate::swap::unfinished(&b.saves()) {
            crate::sync::finish_before_playing(&b.data, &b.instances, &b.only().id, tick()).unwrap();
            assert!(["v1", "v2"].contains(&b.world("Home").as_str()), "one or the other, whole, before the game starts");
            b.play("Home", 1, "an evening in half an update");
            finish_cut_off(&b.data, &b.instances, &|_| false, tick());
            println!("cut off at {step}: {} level.dat is the evening's: {}", b.world("Home"), std::fs::read(b.saves().join("Home/level.dat")).unwrap() == level("Home", 1, "an evening in half an update"));
            assert!(b.world("Home") == "an evening in half an update" || b.kept("an evening in half an update"));
        }
    }
    done(root);
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}

/// Three computers making different worlds with the same few names, renaming and playing them.
fn many_worlds(number: u64, renames: bool, crashes: bool) -> Result<(), String> {
    use std::collections::{BTreeSet, HashMap, HashSet};
    set_clock(1_700_000_000_000);
    let root = fresh(&format!("rv-many-{renames}-{crashes}-{number}"));
    let mut rng = Rng(number.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let pcs: Vec<Pc> = ["A", "B", "C"].iter().map(|name| Pc::new(&root, name, &root.join(format!("c{name}/Wisp")))).collect();
    let all: Vec<&Pc> = pcs.iter().collect();
    for pc in &pcs {
        std::fs::create_dir_all(&pc.cloud).unwrap();
    }
    pcs[0].make("Survival");
    pcs[0].connect();
    meet(&all);
    pcs[1].connect();
    pcs[2].connect();
    meet(&all);
    let names = ["Alpha", "Beta", "Gamma"];
    let mut held: HashMap<String, Vec<usize>> = HashMap::new();
    let (mut plays, mut log) = (0usize, Vec::new());
    for _ in 0..30 {
        let n = rng.below(3);
        let pc = &pcs[n];
        match rng.below(10) {
            0..=2 => {
                let worlds = pc.worlds();
                let fresh = names[rng.below(2)].to_string();
                let new = !worlds.iter().any(|(folder, _)| *folder == fresh) && rng.below(2) == 0;
                if !new && worlds.is_empty() {
                    continue;
                }
                let (folder, seed, mut history) = if new {
                    (fresh, 1000 + plays as i64, Vec::new())
                } else {
                    let (folder, text) = worlds[rng.below(worlds.len())].clone();
                    let history: Vec<usize> = text.split(',').filter_map(|part| part.parse().ok()).collect();
                    (folder, 1000 + history[0] as i64, history)
                };
                history.push(plays);
                plays += 1;
                let text = history.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
                pc.play(&folder, seed, &text);
                held.insert(crate::sync::sha1_of(text.as_bytes()), history);
                log.push(format!("{n} plays {folder}: {text}"));
            }
            3 if renames => {
                let worlds = pc.worlds();
                let to = names[rng.below(3)];
                if worlds.is_empty() || worlds.iter().any(|(folder, _)| folder == to) {
                    continue;
                }
                let from = worlds[rng.below(worlds.len())].0.clone();
                rename(pc, &from, to);
                log.push(format!("{n} renames {from} to {to}"));
            }
            3..=6 => {
                if crashes && rng.below(3) == 0 {
                    let cut = with(Trouble::Crash, 1 + rng.below(150) as u64, None, || pc.try_sync().map(|_| ()));
                    if cut.reached {
                        finish_cut_off(&pc.data, &pc.instances, &|_| false, tick());
                        log.push(format!("{n} is cut off after {} -> {:?}", cut.trail, pc.worlds()));
                        continue;
                    }
                }
                let state = pc.sync();
                log.push(format!("{n} syncs -> {:?} {:?}", pc.worlds(), state.settled));
            }
            _ => {
                let to = &pcs[(n + 1 + rng.below(2)) % 3];
                deliver_some(&pc.cloud, &to.cloud, &mut |_| rng.below(3) > 0);
                log.push(format!("{n}'s files get to {}", to.device.name));
            }
        }
    }
    for round in 0.. {
        meet(&all);
        let look = || (all.iter().map(|pc| pc.worlds()).collect::<Vec<_>>(), files_in(&pcs[0].cloud.join("items")).len());
        let before = look();
        for pc in &pcs {
            let state = pc.sync();
            log.push(format!("{} ends -> {:?} {:?}", pc.device.name, pc.worlds(), state.settled));
            meet(&all);
        }
        for key in ls(&pcs[0].cloud.join("items")).into_iter().filter(|key| key.starts_with("w-")) {
            for commit in Remote::new(&pcs[0].cloud, "x").history(&key).unwrap().commits {
                log.push(format!("  {} {:?} {} at {} by {} content {} parents {:?}", &key[key.len() - 4..], commit.world, &commit.id[..4], commit.at % 10_000_000, commit.device_name, &commit.content[..4], commit.parents.iter().map(|id| &id[..4]).collect::<Vec<_>>()));
            }
        }
        log.push(format!("round {round}: {:?}", all.iter().map(|pc| pc.worlds()).collect::<Vec<_>>()));
        if look() == before {
            break;
        }
        later(11 * MINUTE);
        if round > 15 {
            return Err(format!("never settles\n{}", log.join("\n")));
        }
    }
    let texts = |pc: &Pc| pc.worlds().into_iter().map(|(_, text)| text).collect::<BTreeSet<_>>();
    if !renames && pcs.iter().any(|pc| texts(pc) != texts(&pcs[0])) {
        return Err(format!("ended apart\n{}", log.join("\n")));
    }
    let mut safe: HashSet<usize> = pcs.iter().flat_map(|pc| texts(pc)).flat_map(|text| text.split(',').filter_map(|part| part.parse().ok()).collect::<Vec<usize>>()).collect();
    for pc in &pcs {
        for point in pc.snapshots.list().iter().filter(|point| point.reason == crate::snapshots::SnapshotReason::BeforeRestore) {
            for entry in pc.snapshots.entries(&point.id).unwrap() {
                safe.extend(held.get(&entry.hash).into_iter().flatten());
            }
        }
    }
    let lost: Vec<usize> = (0..plays).filter(|play| !safe.contains(play)).collect();
    if !lost.is_empty() {
        return Err(format!("lost plays {lost:?}\n{}", log.join("\n")));
    }
    done(root);
    Ok(())
}

fn try_worlds(renames: bool, crashes: bool) {
    let seeds: u64 = std::env::var("WISP_REVIEW_SEEDS").ok().and_then(|value| value.parse().ok()).unwrap_or(60);
    if let Some(seed) = std::env::var("WISP_REVIEW_SEED").ok().and_then(|value| value.parse().ok()) {
        return many_worlds(seed, renames, crashes).unwrap_or_else(|error| panic!("{error}"));
    }
    let failed: Vec<(u64, String)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4).map(|n| scope.spawn(move || (1..=seeds).filter(|seed| seed % 4 == n).filter_map(|seed| Some((seed, many_worlds(seed, renames, crashes).err()?))).collect::<Vec<_>>())).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
    });
    if let Some((seed, error)) = failed.iter().min_by_key(|(_, error)| error.len()) {
        panic!("{} of {seeds} failed ({:?}). The shortest, seed {seed}: {error}", failed.len(), failed.iter().map(|(seed, error)| format!("{seed} {}", error.lines().next().unwrap())).collect::<Vec<_>>());
    }
}

#[test]
fn many_worlds_made_apart() {
    try_worlds(false, false);
}

#[test]
fn many_worlds_made_apart_with_crashes() {
    try_worlds(false, true);
}

#[test]
fn many_worlds_renamed_too() {
    try_worlds(true, false);
}

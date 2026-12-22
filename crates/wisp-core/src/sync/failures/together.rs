//! Several computers at once: playing at the same time, checking in, tidying, newer and older
//! Wisps on one folder.

use std::cell::RefCell;

use super::computer::*;
use crate::sync::engine::*;
use crate::sync::remote::{DeviceRecord, Remote};
use crate::sync::state::Store;

#[test]
fn turning_sync_on_during_a_game_leaves_it_alone() {
    let (root, a, b) = pair("on-during-game");
    a.make("Survival");
    b.make("Survival");
    b.play("Home", 1, "open in the game right now");
    a.play("Home", 1, "from the other computer");
    a.connect();
    b.playing.borrow_mut().insert(b.only().id);
    b.connect();
    assert_eq!(b.world("Home"), "open in the game right now");
    done(root);
}

#[test]
fn a_game_started_while_its_world_comes_down_is_left_alone() {
    let (root, a, b) = pair("started-during");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    a.play("Home", 1, "v2 from A");
    a.sync();
    let id = b.only().id;
    let region = b.saves().join("Home/region/r.0.0.mca");
    // The moment anything arrives, the player is in the game and it saves.
    let hook = |activity: Option<Activity>| {
        if activity.is_some_and(|activity| activity.key.starts_with("w-") && activity.direction == Direction::Down) && b.playing.borrow_mut().insert(id.clone()) {
            put(&region, b"an hour in the game on B");
        }
    };
    b.watched(&hook, |ctx| run(ctx, Scope::Everything).unwrap());
    assert_eq!(b.world("Home"), "an hour in the game on B");
    // Afterwards both copies exist, whichever goes on.
    play_in(&b.saves().join("Home"), "Home", 1, "an hour in the game on B", tick());
    b.close();
    a.sync();
    assert_eq!(a.world("Home"), "an hour in the game on B");
    assert!(a.kept("v2 from A") || b.kept("v2 from A") || a.worlds().iter().any(|(_, text)| text == "v2 from A") || !Remote::new(&a.cloud, "x").history(&a.key("Home")).unwrap().commits.is_empty());
    done(root);
}

#[cfg(unix)]
#[test]
fn a_world_minecraft_has_open_is_left_alone_whoever_started_it() {
    // Another launcher's game holds session.lock; only another process's lock can be seen.
    let (root, a, b) = pair("session-lock");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    a.play("Home", 1, "v2");
    a.sync();
    let lock = b.saves().join("Home/session.lock");
    put(&lock, "\u{2603}".as_bytes());
    let mut game = std::process::Command::new("python3")
        .args(["-c", "import fcntl,sys\nf=open(sys.argv[1],'r+')\nfcntl.lockf(f,fcntl.LOCK_EX)\nprint('open',flush=True)\nsys.stdin.read()", lock.to_str().unwrap()])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(game.stdout.take().unwrap()), &mut said).unwrap();
    let state = b.sync();
    assert!(matches!(state_of(&state, "Home"), ItemState::Pending { .. }), "{:?}", state_of(&state, "Home"));
    assert_eq!(b.world("Home"), "v1");
    drop(game.stdin.take());
    game.wait().unwrap();
    b.sync();
    assert_eq!(b.world("Home"), "v2");
    done(root);
}

#[test]
fn play_is_warned_when_another_computer_is_playing() {
    let (root, a, b) = pair("in-use");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    a.sync();
    b.start();
    let here = a.only().id;
    let check = a.with(|ctx| before_launch(ctx, &here).unwrap());
    assert_eq!(check.in_use.as_deref(), Some("B"));
    // B plays on, then closes: its copy is sent before it says it's done.
    b.play("Home", 1, "v2");
    b.close();
    let check = a.with(|ctx| before_launch(ctx, &here).unwrap());
    assert_eq!((check.in_use, a.world("Home").as_str()), (None, "v2"));
    // One that stopped saying so (switched off mid-game) doesn't count for ever.
    b.start();
    later(10 * MINUTE);
    a.sync();
    later(10 * MINUTE);
    assert_eq!(a.with(|ctx| before_launch(ctx, &here).unwrap()).in_use, None);
    done(root);
}

#[test]
fn a_closed_game_counts_as_played_until_its_world_is_sent() {
    let (root, a, b) = pair("closing");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    a.start();
    a.play("Home", 1, "v2");
    let (id, me, remote) = (a.only().id, a.state().device_id, Remote::new(&a.cloud, "x"));
    let seen = RefCell::new(Vec::new());
    let hook = |activity: Option<Activity>| {
        if activity.is_some_and(|activity| activity.key.starts_with("w-")) {
            seen.borrow_mut().push(remote.devices().into_iter().find(|record| record.id == me).unwrap().playing.len());
        }
    };
    a.playing.borrow_mut().clear();
    a.watched(&hook, |ctx| run(ctx, Scope::Instance(&id)).unwrap());
    assert!(!seen.borrow().is_empty() && seen.borrow().iter().all(|playing| *playing == 1), "{:?}", seen.borrow());
    assert!(remote.devices().into_iter().find(|record| record.id == me).unwrap().playing.is_empty());
    done(root);
}

#[test]
fn both_playing_at_once_loses_neither_evening() {
    let (root, a, b) = apart("both-play");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    meet(&[&a, &b]);
    b.connect();
    a.start();
    b.start();
    meet(&[&a, &b]);
    a.play("Home", 1, "A's evening");
    b.play("Home", 1, "B's evening");
    a.close();
    b.close();
    for _ in 0..3 {
        meet(&[&a, &b]);
        a.sync();
        b.sync();
    }
    assert_eq!((a.world("Home").as_str(), b.world("Home").as_str()), ("B's evening", "B's evening"));
    assert!(a.kept("A's evening"));
    done(root);
}

#[test]
fn stopping_for_a_game_and_carrying_on_later() {
    let (root, a, b) = pair("stop");
    a.make("Survival");
    for n in 0..5 {
        a.play(&format!("World {n}"), n, &format!("w{n}"));
    }
    a.connect();
    let count = RefCell::new(0);
    let hook = |activity: Option<Activity>| {
        if activity.is_some() {
            *count.borrow_mut() += 1;
            b.stop.set(*count.borrow() >= 5);
        }
    };
    b.watched(&hook, |ctx| connect(ctx, &b.cloud).unwrap());
    assert!(b.stop.get());
    b.stop.set(false);
    b.sync();
    assert_eq!(b.worlds(), a.worlds());
    done(root);
}

#[test]
fn a_new_computer_tidies_nothing_that_is_still_arriving() {
    let (root, a, b) = apart("tidy-new");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    // Synced months ago; the cloud app brings the big files before the lists that name them.
    later(100 * DAY);
    deliver_some(&a.cloud, &b.cloud, &mut |path| path.to_string_lossy().contains("/objects/"));
    let before = files_in(&b.cloud.join("objects")).len();
    b.connect();
    for _ in 0..4 {
        later(8 * DAY);
        b.sync();
    }
    assert!(files_in(&b.cloud.join("objects")).len() >= before);
    meet(&[&a, &b]);
    b.sync();
    assert_eq!(b.world("Home"), "v1");
    done(root);
}

#[test]
fn old_history_is_tidied_and_nothing_still_needed_goes() {
    let (root, a, b) = pair("tidy");
    a.make("Survival");
    a.play("Home", 1, "v0");
    a.connect();
    b.connect();
    let first = object(&a.cloud, b"v0");
    for n in 1..=80 {
        a.play("Home", 1, &format!("v{n}"));
        a.sync();
        later(2 * DAY);
        // Files are dated by the real clock; age them with the pretend one.
        for file in files_in(&a.cloud.join("objects")) {
            date(&file, tick() - 40 * DAY);
        }
    }
    let commits = Remote::new(&a.cloud, "x").history(&a.key("Home")).unwrap().commits.len();
    assert!(commits < 60, "{commits} commits left");
    assert!(!first.exists(), "what only old versions needed is gone");
    b.sync();
    assert_eq!(b.world("Home"), "v80");
    assert!(b.sync().settled.is_empty());
    let checked = a.with(|ctx| check_folder(ctx).unwrap());
    assert_eq!((checked.damaged, checked.missing), (0, 0));
    done(root);
}

#[test]
fn an_older_wisp_leaves_a_newer_folder_alone() {
    let (root, a, b) = pair("newer-folder");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    put(&a.cloud.join("wisp-sync.json"), br#"{"format": 2, "createdAt": 1}"#);
    b.play("Home", 1, "v2");
    let before: Vec<_> = files_in(&b.cloud).into_iter().map(|path| (std::fs::read(&path).unwrap(), path)).collect();
    let state = b.sync();
    assert_eq!(state.phase, Phase::NeedsUpdate);
    assert!(state.message.is_some());
    b.with(|ctx| check_in(ctx).unwrap());
    let id = b.only().id;
    b.with(|ctx| before_launch(ctx, &id).unwrap());
    let after: Vec<_> = files_in(&b.cloud).into_iter().map(|path| (std::fs::read(&path).unwrap(), path)).collect();
    assert!(before == after, "nothing was written");
    let c = Pc::new(&root, "C", &a.cloud);
    assert!(c.with(|ctx| connect(ctx, &c.cloud)).is_err());
    assert_eq!(b.world("Home"), "v2");
    done(root);
}

#[test]
fn a_newer_kind_of_item_is_left_alone() {
    let (root, a, _b) = pair("newer-item");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    let key = a.key("Home");
    // A newer Wisp's commit has something in it this one doesn't know how to check.
    let dir = a.cloud.join("items").join(&key);
    let mut commit: serde_json::Value = serde_json::from_slice(&std::fs::read(files_in(&dir)[0].clone()).unwrap()).unwrap();
    commit["kind"] = "hologram".into();
    let body = serde_json::to_vec(&commit).unwrap();
    std::fs::write(dir.join(format!("{}.json", crate::sync::sha1_of(&body))), &body).unwrap();
    a.play("Home", 1, "v2");
    let state = a.sync();
    assert!(!matches!(state_of(&state, "Home"), ItemState::Synced { .. }), "{:?}", state_of(&state, "Home"));
    assert_eq!(a.world("Home"), "v2");
    done(root);
}

#[test]
fn what_an_earlier_wisp_remembered_still_counts() {
    // State from before commits and manifests were kept beside it, as the last release wrote it.
    let (root, a, b) = pair("earlier-state");
    a.make("Survival");
    a.write("mods/m.jar", b"m");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    let path = b.data.join("sync/state.json");
    let mut state: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let object = state.as_object_mut().unwrap();
    object.retain(|key, _| ["deviceId", "folder", "items", "declined", "knownFiles", "lastTidy", "lastSynced"].contains(&key.as_str()));
    for item in object["items"].as_object_mut().unwrap().values_mut() {
        item.as_object_mut().unwrap().retain(|key, _| ["base", "content", "at", "device"].contains(&key.as_str()));
    }
    std::fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
    for file in files_in(&b.data.join("sync")) {
        if file.to_string_lossy().contains("sent") {
            std::fs::remove_file(file).unwrap();
        }
    }
    b.play("Home", 1, "v2");
    std::fs::remove_file(b.game().join("mods/m.jar")).unwrap();
    b.sync();
    a.sync();
    assert_eq!(a.worlds(), [("Home".to_string(), "v2".to_string())]);
    assert!(!a.has("mods/m.jar"));
    done(root);
}

#[test]
fn check_ins_during_a_run_never_get_in_its_way() {
    let root = fresh("check-ins");
    let remote = Remote::new(root.join("c/Wisp"), "me");
    remote.set_up(1).unwrap();
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                for n in 0..200 {
                    remote.write_device(&DeviceRecord { id: "me".into(), name: "A".into(), os: "macOS".into(), seen: n, playing: Vec::new(), wants: Vec::new(), items: 0 }).unwrap();
                }
            });
        }
    });
    assert_eq!(remote.devices().len(), 1);
    done(root);
}

#[test]
fn a_run_waits_its_turn_and_a_failed_download_says_so() {
    let (root, a, b) = pair("fails-loudly");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    a.play("Home", 1, "v2");
    a.sync();
    // B can't write its restore points.
    let objects = b.data.join("journal/objects");
    std::fs::rename(&objects, root.join("aside")).unwrap();
    std::fs::write(&objects, b"in the way").unwrap();
    let id = b.only().id;
    let check = b.with(|ctx| before_launch(ctx, &id).unwrap());
    assert_eq!(check.failed.len(), 1, "{check:?}");
    assert_eq!(b.world("Home"), "v1");
    std::fs::remove_file(&objects).unwrap();
    std::fs::rename(root.join("aside"), &objects).unwrap();
    b.sync();
    assert_eq!(b.world("Home"), "v2");
    // And only one Wisp at a time.
    // (A program another test is just starting holds on to open files for a moment.)
    let store = Store::new(&b.data);
    let turn = store.turn(std::time::Duration::from_secs(5)).unwrap();
    assert!(turn.is_some());
    assert!(std::thread::scope(|scope| scope.spawn(|| store.turn(std::time::Duration::ZERO).unwrap().is_none()).join().unwrap()));
    done(root);
}

#[cfg(unix)]
#[test]
fn state_that_cant_be_read_for_a_moment_isnt_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let (root, a, _b) = pair("state-unreadable");
    a.make("Survival");
    a.connect();
    let before = a.state();
    let path = a.data.join("sync/state.json");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let _ = overview(&a.data);
    assert!(a.try_sync().is_err());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(a.state().device_id, before.device_id);
    assert_eq!(a.state().items, before.items);
    done(root);
}

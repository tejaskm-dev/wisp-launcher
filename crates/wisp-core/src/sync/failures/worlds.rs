//! Worlds: deleted, renamed, made again, played in two places, and turning up late.

use super::computer::*;
use crate::sync::engine::*;
use crate::sync::remote::{Commit, Remote};

#[test]
fn a_new_world_with_a_deleted_ones_name_leaves_the_old_one_alone() {
    let (root, a, b) = pair("same-name");
    a.make("Survival");
    a.play("New World", 1, "the castle, 200 hours");
    a.connect();
    b.connect();
    std::fs::remove_dir_all(a.saves().join("New World")).unwrap();
    assert!(matches!(state_of(&a.sync(), "New World"), ItemState::CloudOnly { .. }));
    a.play("New World", 2, "one minute old");
    a.sync();
    b.sync();
    a.sync();
    assert_eq!(b.world("New World"), "the castle, 200 hours");
    assert!(b.worlds().iter().any(|(_, text)| text == "one minute old"), "{:?}", b.worlds());
    assert_eq!(a.world("New World"), "one minute old");
    done(root);
}

#[test]
fn a_new_world_named_like_one_taken_out_syncs_as_its_own() {
    let (root, a, b) = pair("taken-out");
    a.make("Survival");
    a.play("New World", 1, "old");
    a.connect();
    b.connect();
    let key = a.key("New World");
    a.with(|ctx| take_out(ctx, &key).unwrap());
    std::fs::remove_dir_all(a.saves().join("New World")).unwrap();
    a.sync();
    a.play("New World", 2, "different");
    a.sync();
    assert!(a.sync().items.iter().any(|item| item.world.as_deref() == Some("New World") && matches!(item.state, ItemState::Synced { .. })));
    b.sync();
    assert_eq!(b.world("New World"), "old");
    assert!(b.worlds().iter().any(|(_, text)| text == "different"));
    done(root);
}

#[test]
fn different_worlds_with_one_name_are_both_kept() {
    // "New World" made on both before they ever synced, and then again while apart.
    let (root, a, b) = apart("two-worlds");
    a.make("Survival");
    b.make("Survival");
    a.play("New World", 1, "made on A");
    b.play("New World", 2, "made on B");
    a.connect();
    meet(&[&a, &b]);
    b.connect();
    meet(&[&a, &b]);
    a.sync();
    a.play("Second", 3, "second on A");
    b.play("Second", 4, "second on B");
    a.sync();
    b.sync();
    for _ in 0..4 {
        meet(&[&a, &b]);
        a.sync();
        b.sync();
    }
    for pc in [&a, &b] {
        let mut texts: Vec<String> = pc.worlds().into_iter().map(|(_, text)| text).collect();
        texts.sort();
        assert_eq!(texts, ["made on A", "made on B", "second on A", "second on B"], "{:?}", pc.worlds());
    }
    // And each keeps its own where the player left it.
    assert_eq!((a.world("New World"), b.world("New World")), ("made on A".into(), "made on B".into()));
    done(root);
}

#[test]
fn a_renamed_world_stays_the_same_world() {
    let (root, a, b) = pair("renamed");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    std::fs::rename(a.saves().join("Home"), a.saves().join("Castle")).unwrap();
    a.sync();
    a.play("Castle", 1, "v2");
    a.sync();
    b.sync();
    assert_eq!(b.worlds(), [("Home".to_string(), "v2".to_string())]);
    b.play("Home", 1, "v3");
    b.sync();
    a.sync();
    assert_eq!(a.worlds(), [("Castle".to_string(), "v3".to_string())]);
    done(root);
}

#[test]
fn names_spelled_differently_are_one_world_where_the_disk_says_so() {
    let (root, a, b) = pair("spelling");
    a.make("Survival");
    b.make("Survival");
    a.play("Ma\u{e9}lle", 1, "v1"); // é as one letter, as Windows writes it
    a.play("home", 2, "h1");
    let blind = std::fs::metadata(a.saves().join("HOME")).is_ok();
    a.connect();
    // The same two worlds were copied to B by hand, under names spelled its own way.
    b.play("Mae\u{301}lle", 1, "v1"); // e and an accent, as macOS may
    b.play("Home", 2, "h1");
    b.connect();
    b.sync();
    if blind {
        assert_eq!(b.worlds().len(), 2, "{:?}", b.worlds());
        b.play("Home", 2, "h2");
        b.sync();
        a.sync();
        assert_eq!(a.world("home"), "h2");
        assert_eq!(a.worlds().len(), 2);
    }
    done(root);
}

#[test]
fn a_world_deleted_here_stays_deleted_when_others_fork_it() {
    let (root, a, b) = apart("stays-deleted");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    meet(&[&a, &b]);
    b.connect();
    a.play("Home", 1, "v2 A");
    a.sync();
    b.play("Home", 1, "v2 B");
    b.sync();
    std::fs::remove_dir_all(a.saves().join("Home")).unwrap();
    a.sync();
    meet(&[&a, &b]);
    a.sync();
    assert!(!a.has("saves/Home"));
    // It's still there for the asking.
    let key = overview(&a.data).items.into_iter().find(|item| item.name == "Home").unwrap().key;
    b.sync();
    meet(&[&a, &b]);
    a.with(|ctx| fetch_item(ctx, &key).unwrap());
    assert_eq!(a.world("Home"), "v2 B");
    done(root);
}

#[test]
fn the_copy_played_last_goes_on_not_the_one_sent_last() {
    let (root, a, b) = apart("played-last");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    meet(&[&a, &b]);
    b.connect();
    a.play("Home", 1, "played first, on A"); // then its lid closes
    b.play("Home", 1, "played last, on B");
    b.sync();
    a.sync(); // the lid opens; B's hasn't arrived yet
    meet(&[&a, &b]);
    let settled = b.sync();
    assert_eq!(b.world("Home"), "played last, on B", "{:?}", settled.settled);
    meet(&[&a, &b]);
    a.sync();
    assert_eq!(a.world("Home"), "played last, on B");
    assert!(a.kept("played first, on A"), "the other copy is a restore point where it was played");
    done(root);
}

#[test]
fn a_copy_that_lost_is_never_tidied_away() {
    let (root, a, b) = pair("lost-copy");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    b.play("Home", 1, "B's evening");
    b.sync();
    a.play("Home", 1, "A's evening");
    a.sync();
    b.sync();
    assert_eq!(b.world("Home"), "A's evening");
    let id = b.only().id;
    for n in 0..15 {
        b.play("Home", 1, &format!("later {n}"));
        b.sync();
        b.snapshots.prune(&id, "Home", 3).unwrap();
    }
    assert!(b.kept("B's evening"));
    done(root);
}

#[test]
fn wrong_clocks_keep_both_copies() {
    for (name, off_by) in [("ahead", 3 * DAY), ("behind", -3 * DAY), ("years-ahead", 5000 * DAY)] {
        let (root, a, mut b) = pair(&format!("clock-{name}"));
        b.off_by = off_by;
        a.make("Survival");
        a.play("Home", 1, "v1");
        a.connect();
        b.connect();
        a.sync();
        b.sync();
        a.sync();
        a.play("Home", 1, "evening on A");
        b.play("Home", 1, "evening on B");
        a.sync();
        b.sync();
        for _ in 0..3 {
            a.sync();
            b.sync();
        }
        for pc in [&a, &b] {
            let texts: Vec<String> = pc.worlds().into_iter().map(|(_, text)| text).collect();
            assert!(texts.contains(&"evening on A".to_string()) && texts.contains(&"evening on B".to_string()) || a.kept("evening on A") || b.kept("evening on B"), "{name}: {texts:?}");
        }
        done(root);
    }
}

#[test]
fn asked_to_choose_nothing_moves_until_the_player_does() {
    for (name, how) in [("here", 0), ("cloud", 1), ("both", 2)] {
        let (root, mut a, mut b) = pair(&format!("choose-{name}"));
        (a.prefs.settle_conflicts, b.prefs.settle_conflicts) = (false, false);
        a.make("Survival");
        a.play("Home", 1, "v1");
        a.connect();
        b.connect();
        a.play("Home", 1, "on A");
        b.play("Home", 1, "on B");
        a.sync();
        let ItemState::Conflict { choices, .. } = state_of(&b.sync(), "Home").clone() else { panic!("no conflict") };
        assert_eq!(b.world("Home"), "on B");
        let key = b.key("Home");
        let commit = choices[0].commit.clone();
        let resolution = match how {
            0 => Resolution::Here,
            1 => Resolution::Cloud { commit },
            _ => Resolution::Both { commit },
        };
        b.with(|ctx| resolve(ctx, &key, resolution).unwrap());
        a.sync();
        b.sync();
        match how {
            0 => {
                assert_eq!((a.world("Home").as_str(), b.world("Home").as_str()), ("on B", "on B"));
                assert!(a.kept("on A"));
            }
            1 => {
                assert_eq!((a.world("Home").as_str(), b.world("Home").as_str()), ("on A", "on A"));
                assert!(b.kept("on B"));
            }
            _ => {
                assert_eq!(b.world("Home"), "on A");
                assert_eq!(a.worlds().len(), 2, "{:?}", a.worlds());
                assert!(a.worlds().iter().any(|(_, text)| text == "on B"));
            }
        }
        done(root);
    }
}

#[test]
fn history_not_here_yet_never_puts_an_old_copy_on_top() {
    let (root, a, b) = apart("empty-folder");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    meet(&[&a, &b]);
    b.connect();
    meet(&[&a, &b]);
    a.sync();
    b.play("Home", 1, "v2 played on B");
    b.sync();
    // A's cloud app was signed in again: the folder is there, and nothing's in it yet.
    std::fs::remove_dir_all(&a.cloud).unwrap();
    std::fs::create_dir_all(&a.cloud).unwrap();
    a.sync();
    later(20 * MINUTE);
    a.sync();
    a.sync();
    meet(&[&a, &b]);
    a.sync();
    meet(&[&a, &b]);
    b.sync();
    assert_eq!((a.world("Home").as_str(), b.world("Home").as_str()), ("v2 played on B", "v2 played on B"));
    done(root);
}

#[test]
fn newest_commits_going_missing_dont_take_a_world_back() {
    let (root, a, b) = pair("missing-newest");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    a.play("Home", 1, "v2");
    a.sync();
    a.play("Home", 1, "v3");
    a.sync();
    b.sync();
    // Everything after the first commit is gone from the folder, for good.
    let key = a.key("Home");
    let remote = Remote::new(&a.cloud, "x");
    let commits = remote.history(&key).unwrap().commits;
    for commit in &commits[1..] {
        std::fs::remove_file(a.cloud.join("items").join(&key).join(format!("{}.json", commit.id))).unwrap();
    }
    for _ in 0..4 {
        a.sync();
        assert_eq!(a.world("Home"), "v3");
        b.sync();
        assert_eq!(b.world("Home"), "v3");
        later(15 * MINUTE);
    }
    assert!(remote.history(&key).unwrap().commits.iter().any(|commit| commit.id == commits[2].id), "the newest was put back");
    done(root);
}

#[test]
fn a_damaged_or_missing_file_is_asked_for_and_sent_again() {
    for damaged in [true, false] {
        let (root, a, b) = pair(&format!("damaged-{damaged}"));
        a.make("Survival");
        a.write("config/x.toml", b"old");
        a.play("Home", 1, "v1");
        a.connect();
        b.connect();
        a.play("Home", 1, "v2");
        a.write("config/x.toml", b"tuned");
        a.sync();
        for text in [&b"v2"[..], b"tuned"] {
            let file = object(&a.cloud, text);
            if damaged { std::fs::write(&file, b"not what it was").unwrap() } else { std::fs::remove_file(&file).unwrap() }
        }
        let waits = b.sync();
        assert!(matches!(state_of(&waits, "Home"), ItemState::Waiting { .. }), "{:?}", state_of(&waits, "Home"));
        assert_eq!((b.world("Home").as_str(), b.read("config/x.toml").as_str()), ("v1", "old"), "nothing half done");
        a.sync();
        b.sync();
        assert_eq!((b.world("Home").as_str(), b.read("config/x.toml").as_str()), ("v2", "tuned"));
        done(root);
    }
}

#[test]
fn checking_the_folder_finds_and_repairs_damage() {
    let (root, a, _b) = pair("check");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.write("config/x.toml", b"mine");
    a.connect();
    assert_eq!(a.with(|ctx| check_folder(ctx).unwrap()).damaged, 0);
    std::fs::write(object(&a.cloud, b"v1"), b"garbage").unwrap();
    std::fs::remove_file(object(&a.cloud, b"mine")).unwrap();
    let checked = a.with(|ctx| check_folder(ctx).unwrap());
    assert_eq!((checked.damaged, checked.missing, checked.repaired), (1, 1, 2), "{checked:?}");
    let again = a.with(|ctx| check_folder(ctx).unwrap());
    assert_eq!((again.damaged, again.missing), (0, 0));
    done(root);
}

#[test]
fn a_commit_cant_name_a_folder_outside_the_worlds() {
    let (root, a, b) = pair("any-folder");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    b.play("Precious", 2, "only on B");
    let key = a.key("Home");
    let remote = Remote::new(&a.cloud, "x");
    let good = remote.history(&key).unwrap().commits.pop().unwrap();
    let sync_id = a.only().sync_id.unwrap();
    for world in ["", "..", ".", "/tmp/elsewhere", "../../mods", "a/b"] {
        for item in [crate::sync::worlds::world_key(&sync_id, world), format!("{}0", &key[..key.len() - 1])] {
            remote.write_commit(&Commit { item, world: Some(world.into()), ..good.clone() }.named()).unwrap();
        }
    }
    b.sync();
    b.sync();
    assert_eq!(b.world("Precious"), "only on B");
    assert_eq!(ls(&b.game()), ls(&a.game()), "nothing new outside saves");
    assert!(!std::path::Path::new("/tmp/elsewhere").exists());
    done(root);
}

#[cfg(unix)]
#[test]
fn a_world_with_a_linked_folder_is_left_alone_and_says_why() {
    let (root, a, b) = pair("linked");
    a.make("Survival");
    a.play("Home", 1, "years of building");
    let elsewhere = root.join("BigDrive/region");
    std::fs::create_dir_all(elsewhere.parent().unwrap()).unwrap();
    std::fs::rename(a.saves().join("Home/region"), &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, a.saves().join("Home/region")).unwrap();
    let on = a.connect();
    assert!(matches!(state_of(&on, "Home"), ItemState::Failed { message, .. } if message.contains("link")), "{:?}", state_of(&on, "Home"));
    b.connect();
    assert!(!b.has("saves/Home"), "half a world isn't sent");
    a.sync();
    assert_eq!(std::fs::read_to_string(elsewhere.join("r.0.0.mca")).unwrap(), "years of building");
    done(root);
}

#[test]
fn looking_at_a_world_in_finder_isnt_playing_it() {
    let (root, a, b) = pair("finder");
    a.make("Survival");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    b.play("Home", 1, "v2");
    b.sync();
    a.write("saves/Home/.DS_Store", b"finder");
    let state = a.sync();
    assert!(state.settled.is_empty() && matches!(state_of(&state, "Home"), ItemState::Synced { .. }));
    assert_eq!(a.world("Home"), "v2");
    done(root);
}

#[test]
fn going_back_to_an_older_version() {
    let (root, a, b) = pair("go-back");
    a.make("Survival");
    a.write("config/x.toml", b"one");
    a.write("mods/m.jar", b"m");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    a.play("Home", 1, "v2, a mistake");
    a.write("config/x.toml", b"two");
    std::fs::remove_file(a.game().join("mods/m.jar")).unwrap();
    a.sync();
    b.sync();
    let key = b.key("Home");
    let versions = b.with(|ctx| versions(ctx, &key).unwrap());
    assert_eq!(versions.len(), 2);
    assert!(versions[0].newest && versions[0].current && !versions[1].newest && versions[1].missing == 0);
    // As a copy first: nothing else changes.
    b.with(|ctx| restore_version(ctx, &key, &versions[1].commit, true).unwrap());
    assert_eq!(b.world("Home"), "v2, a mistake");
    assert!(b.worlds().iter().any(|(folder, text)| folder != "Home" && text == "v1"));
    // Then for good, everywhere; what was there is a restore point.
    b.with(|ctx| restore_version(ctx, &key, &versions[1].commit, false).unwrap());
    a.sync();
    assert_eq!((a.world("Home").as_str(), b.world("Home").as_str()), ("v1", "v1"));
    assert!(b.kept("v2, a mistake"));
    // An instance too.
    let own = format!("i-{}", b.only().sync_id.unwrap());
    let versions = b.with(|ctx| crate::sync::engine::versions(ctx, &own).unwrap());
    let first = versions.last().unwrap().commit.clone();
    b.with(|ctx| restore_version(ctx, &own, &first, false).unwrap());
    a.sync();
    for pc in [&a, &b] {
        assert_eq!((pc.read("config/x.toml").as_str(), pc.has("mods/m.jar")), ("one", true), "{}", pc.device.name);
    }
    done(root);
}

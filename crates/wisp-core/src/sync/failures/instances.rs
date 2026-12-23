//! Instances: mods, configs, options and servers changed in several places, or half arrived.

use super::computer::*;
use crate::content::{ContentIndex, InstalledContent};
use crate::modrinth::ProjectType;
use crate::sync::engine::*;
use crate::sync::instances::{InstanceManifest, SyncedFile};
use crate::sync::remote::{Commit, Remote};
use crate::sync::sha1_of;

#[test]
fn switching_screenshots_on_later_deletes_nobodys() {
    let (root, mut a, mut b) = pair("screenshots");
    a.make("Survival");
    a.connect();
    b.prefs.screenshots = true;
    b.connect();
    b.write("screenshots/b1.png", b"b1");
    b.sync();
    a.sync();
    a.write("screenshots/a1.png", b"a1");
    a.prefs.screenshots = true;
    a.sync();
    b.sync();
    for pc in [&a, &b] {
        assert_eq!(ls(&pc.game().join("screenshots")), ["a1.png", "b1.png"], "{}", pc.device.name);
    }
    done(root);
}

#[test]
fn switching_instances_off_and_on_keeps_what_others_added() {
    let (root, mut a, b) = pair("instances-off-on");
    a.make("Survival");
    a.write("mods/base.jar", b"base");
    a.connect();
    b.connect();
    a.prefs.instances = false;
    a.sync();
    b.write("mods/new-on-b.jar", b"new");
    b.write("config/new-on-b.toml", b"x = 1");
    b.sync();
    a.sync();
    a.prefs.instances = true;
    a.sync();
    b.sync();
    for pc in [&a, &b] {
        assert!(pc.has("mods/new-on-b.jar") && pc.has("config/new-on-b.toml") && pc.has("mods/base.jar"), "{}", pc.device.name);
    }
    done(root);
}

#[test]
fn both_sides_additions_survive_changing_an_instance_at_once() {
    let (root, a, b) = apart("both-add");
    a.make("Survival");
    a.write("mods/base.jar", b"base");
    a.write("options.txt", b"fov:0.0\n");
    a.connect();
    meet(&[&a, &b]);
    b.connect();
    meet(&[&a, &b]);
    a.sync();
    a.write("mods/a.jar", b"a");
    a.write("config/a.toml", b"a");
    a.write("options.txt", b"fov:0.1\n");
    b.write("mods/b.jar", b"b");
    b.write("config/b.toml", b"b");
    b.write("options.txt", b"fov:0.2\n");
    std::fs::remove_file(b.game().join("mods/base.jar")).unwrap();
    // Both on the same timer, with files crossing in between: they must still settle down.
    for _ in 0..5 {
        a.sync();
        b.sync();
        meet(&[&a, &b]);
    }
    for pc in [&a, &b] {
        assert_eq!(ls(&pc.game().join("mods")), ["a.jar", "b.jar"], "{}", pc.device.name);
        assert_eq!(ls(&pc.game().join("config")), ["a.toml", "b.toml"], "{}", pc.device.name);
    }
    assert_eq!(a.read("options.txt"), b.read("options.txt"));
    let before = files_in(&a.cloud.join("items")).len();
    for _ in 0..4 {
        a.sync();
        b.sync();
        meet(&[&a, &b]);
    }
    assert_eq!(files_in(&a.cloud.join("items")).len(), before, "nothing left to say");
    done(root);
}

#[test]
fn making_a_deleted_instance_again_empties_nobodys() {
    let (root, a, b) = pair("made-again");
    let made = a.make("Survival");
    a.write("mods/m.jar", b"m");
    a.write("config/c.toml", b"c");
    a.connect();
    b.connect();
    b.write("config/c.toml", b"tuned on B for hours");
    b.sync();
    a.sync();
    a.instances.delete(&made.id).unwrap();
    a.sync();
    a.make("Survival"); // same name, version and loader
    a.sync();
    b.sync();
    a.sync();
    let mine: Vec<_> = b.instances.list().into_iter().filter(|instance| b.instances.game_dir(&instance.id).unwrap().join("mods/m.jar").exists()).collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(std::fs::read_to_string(b.instances.game_dir(&mine[0].id).unwrap().join("config/c.toml")).unwrap(), "tuned on B for hours");
    done(root);
}

#[test]
fn deleting_an_instance_deletes_it_nowhere_else() {
    let (root, a, b) = pair("deleted-instance");
    let made = a.make("Survival");
    a.write("mods/m.jar", b"m");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    a.instances.delete(&made.id).unwrap();
    for _ in 0..2 {
        a.sync();
        b.sync();
    }
    assert!(a.instances.list().is_empty(), "it doesn't come back by itself");
    assert!(b.has("mods/m.jar") && b.world("Home") == "v1");
    done(root);
}

#[test]
fn deleting_an_instance_while_it_syncs_never_sends_the_deletion() {
    for wait in 0..5 {
        let (root, a, b) = pair(&format!("delete-race-{wait}"));
        a.make("Survival");
        for n in 0..120 {
            a.write(&format!("config/c{n}.toml"), format!("c{n}").as_bytes());
        }
        a.connect();
        b.connect();
        let id = a.only().id;
        let data = a.data.clone();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(4 * wait));
                let _ = crate::instances::InstanceStore::new(data.join("instances")).delete(&id);
            });
            for _ in 0..3 {
                let _ = a.try_sync();
            }
        });
        b.sync();
        assert_eq!(ls(&b.game().join("config")).len(), 120, "after {} ms", 4 * wait);
        done(root);
    }
}

#[test]
fn an_update_still_arriving_changes_nothing_yet() {
    let (root, a, b) = pair("arriving-mod");
    a.make("Survival");
    a.write("mods/create-1.jar", b"create one");
    a.connect();
    b.connect();
    std::fs::remove_file(a.game().join("mods/create-1.jar")).unwrap();
    a.write("mods/create-2.jar", b"create two");
    a.sync();
    let file = object(&a.cloud, b"create two");
    std::fs::rename(&file, root.join("held")).unwrap();
    assert!(matches!(state_of(&b.sync(), "Survival"), ItemState::Waiting { .. }));
    assert_eq!(ls(&b.game().join("mods")), ["create-1.jar"]);
    std::fs::rename(root.join("held"), &file).unwrap();
    b.sync();
    assert_eq!(ls(&b.game().join("mods")), ["create-2.jar"]);
    done(root);
}

#[test]
fn a_first_sync_before_everything_arrives_doubles_nothing() {
    let (root, a, b) = apart("doubles");
    a.make("Survival");
    b.make("Survival");
    b.write("mods/on-b.jar", b"b");
    a.play("Home", 1, "v1");
    a.connect();
    // The commits (tiny) are here; what they point to isn't yet.
    deliver_some(&a.cloud, &b.cloud, &mut |path| path.to_string_lossy().contains("/items/"));
    b.connect();
    b.sync();
    for _ in 0..3 {
        meet(&[&a, &b]);
        b.sync();
        meet(&[&a, &b]);
        a.sync();
    }
    assert_eq!((a.instances.list().len(), b.instances.list().len()), (1, 1));
    assert_eq!(b.world("Home"), "v1");
    assert!(a.has("mods/on-b.jar"));
    done(root);
}

#[cfg(unix)]
#[test]
fn a_folder_that_cant_be_read_isnt_taken_for_empty() {
    use std::os::unix::fs::PermissionsExt;
    let (root, a, b) = pair("unreadable");
    a.make("Survival");
    a.write("mods/m.jar", b"m");
    a.write("config/deep/c.toml", b"c");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    let mode = |path: &str, mode: u32| std::fs::set_permissions(a.game().join(path), std::fs::Permissions::from_mode(mode)).unwrap();
    for path in ["config/deep", "mods", "saves"] {
        mode(path, 0o000);
        let went = a.sync();
        mode(path, 0o755);
        if path != "saves" {
            assert!(matches!(state_of(&went, "Survival"), ItemState::Failed { .. }), "{path}: {:?}", state_of(&went, "Survival"));
        }
        b.sync();
        assert!(b.has("mods/m.jar") && b.has("config/deep/c.toml") && b.world("Home") == "v1", "{path}");
    }
    a.play("Home", 1, "v2");
    a.sync();
    b.sync();
    assert_eq!(b.world("Home"), "v2", "and it goes on once it can be read");
    done(root);
}

#[test]
fn records_of_packs_and_shaders_stay() {
    let (root, a, b) = pair("records");
    let made = a.make("Survival");
    let record = |file: &str, project_type| InstalledContent { project_id: format!("p-{file}"), version_id: "v".into(), title: file.into(), version_number: "1".into(), project_type, file: file.into(), icon_url: None, explicit: true, world: None };
    for file in ["mods/m.jar", "resourcepacks/faithful.zip", "shaderpacks/bsl.zip"] {
        a.write(file, file.as_bytes());
    }
    let index = ContentIndex::new(a.instances.dir_of(&made.id).unwrap());
    index.save(&[record("mods/m.jar", ProjectType::Mod), record("resourcepacks/faithful.zip", ProjectType::Resourcepack), record("shaderpacks/bsl.zip", ProjectType::Shader)]).unwrap();
    a.connect();
    b.connect();
    for _ in 0..3 {
        a.sync();
        b.sync();
    }
    assert_eq!(index.list().len(), 3);
    done(root);
}

#[test]
fn what_one_computer_skips_doesnt_hold_up_or_delete_anything() {
    let (root, mut a, b) = pair("skips");
    a.prefs.screenshots = true;
    a.make("Survival");
    a.write("screenshots/big.png", b"a big picture");
    a.write("resourcepacks/huge.zip", b"small for now");
    a.connect();
    b.connect();
    // B doesn't sync screenshots: one that's away is none of its business.
    std::fs::rename(object(&a.cloud, b"a big picture"), root.join("held")).unwrap();
    b.write("options.txt", b"fov:0.9\n");
    assert!(matches!(state_of(&b.sync(), "Survival"), ItemState::Synced { .. }));
    std::fs::rename(root.join("held"), object(&a.cloud, b"a big picture")).unwrap();
    a.sync();
    assert!(a.has("screenshots/big.png"));
    // A pack that outgrew what Wisp sends isn't one that was deleted.
    std::fs::File::create(a.game().join("resourcepacks/huge.zip")).unwrap().set_len(257 * 1024 * 1024).unwrap();
    a.sync();
    b.sync();
    a.sync();
    assert!(b.has("resourcepacks/huge.zip"));
    assert_eq!(std::fs::metadata(a.game().join("resourcepacks/huge.zip")).unwrap().len(), 257 * 1024 * 1024);
    done(root);
}

#[test]
fn what_an_older_wisp_sent_and_this_one_keeps_to_itself_is_left_alone() {
    let (root, a, _b) = pair("older-sent");
    a.make("Survival");
    a.write("config/x.toml", b"x");
    a.connect();
    let key = format!("i-{}", a.only().sync_id.unwrap());
    let remote = Remote::new(&a.cloud, "old");
    let head = remote.history(&key).unwrap().commits.pop().unwrap();
    let mut manifest: InstanceManifest = remote.get_json(&head.manifest).unwrap();
    let text = b"the other computer's graphics";
    let hash = remote.put_bytes(text).unwrap();
    assert_eq!(hash, sha1_of(text));
    manifest.files.as_mut().unwrap().insert("config/sodium-options.json".into(), SyncedFile { hash, size: text.len() as u64, url: None });
    let object = remote.put_bytes(&serde_json::to_vec(&manifest).unwrap()).unwrap();
    remote.write_commit(&Commit { parents: vec![head.id.clone()], manifest: object, content: manifest.content_hash(), at: tick(), device: "old".into(), ..head }.named()).unwrap();
    a.write("config/sodium-options.json", b"this computer's own graphics");
    a.sync();
    a.write("config/x.toml", b"xx");
    a.sync();
    assert_eq!(a.read("config/sodium-options.json"), "this computer's own graphics");
    let last = remote.history(&key).unwrap().commits.pop().unwrap();
    let manifest: InstanceManifest = remote.get_json(&last.manifest).unwrap();
    assert!(manifest.files.unwrap().contains_key("config/sodium-options.json"), "the other computer still has its own");
    done(root);
}

#[test]
fn turning_sync_off_and_on_keeps_what_changed_in_between() {
    let (root, a, b) = pair("off-on");
    a.make("Survival");
    a.write("mods/laggy.jar", b"laggy");
    a.write("config/x.toml", b"old");
    a.write("options.txt", b"fov:0.1\n");
    a.play("Home", 1, "v1");
    a.connect();
    b.connect();
    a.with(|ctx| disconnect(ctx).unwrap());
    std::fs::remove_file(a.game().join("mods/laggy.jar")).unwrap();
    a.write("config/x.toml", b"tuned while sync was off");
    a.write("options.txt", b"fov:0.9\n");
    a.play("Home", 1, "v2");
    a.connect();
    b.sync();
    for pc in [&a, &b] {
        assert!(!pc.has("mods/laggy.jar"), "{}", pc.device.name);
        assert_eq!(pc.read("config/x.toml"), "tuned while sync was off");
        assert!(pc.read("options.txt").contains("0.9"));
        assert_eq!(pc.worlds(), [("Home".to_string(), "v2".to_string())]);
    }
    done(root);
}

#[test]
fn a_different_folder_starts_afresh_and_loses_nothing() {
    let (root, mut a, _b) = pair("other-folder");
    a.make("Survival");
    a.write("mods/m.jar", b"m");
    a.play("Home", 1, "v1");
    a.connect();
    a.play("Home", 1, "v2");
    a.cloud = root.join("Dropbox/Wisp");
    let on = a.connect();
    assert!(matches!(state_of(&on, "Home"), ItemState::Synced { .. }));
    assert_eq!(a.world("Home"), "v2");
    let c = Pc::new(&root, "C", &a.cloud);
    c.connect();
    assert!(c.world("Home") == "v2" && c.has("mods/m.jar"));
    done(root);
}

#[test]
fn an_instance_deleted_before_it_finished_arriving_stays_deleted() {
    let (root, a, b) = pair("deleted-arriving");
    a.make("Survival");
    a.write("mods/m.jar", b"m");
    a.connect();
    let file = object(&a.cloud, b"m");
    std::fs::rename(&file, root.join("held")).unwrap();
    b.connect();
    assert!(b.instances.list().is_empty(), "it isn't there until all of it is");
    std::fs::rename(root.join("held"), &file).unwrap();
    b.sync();
    b.instances.delete(&b.only().id).unwrap();
    b.sync();
    assert!(b.instances.list().is_empty());
    done(root);
}

#[test]
fn a_resting_instance_takes_nobodys_mods_away() {
    let (root, a, b) = pair("resting");
    a.make("Survival");
    a.write("mods/sodium.jar", b"sodium");
    a.write("config/sodium.toml", b"x = 1");
    a.connect();
    b.connect();
    // Its mods are put away here, the way resting does it: the list first, then the files.
    let dir = a.game().parent().unwrap().to_path_buf();
    std::fs::write(dir.join("resting.json"), b"{\"files\":[]}").unwrap();
    std::fs::remove_file(a.game().join("mods/sodium.jar")).unwrap();
    a.sync();
    b.sync();
    assert!(b.has("mods/sodium.jar"), "resting on one computer removed it from the other");
    // What the other one changes meanwhile waits...
    b.write("mods/lithium.jar", b"lithium");
    b.sync();
    a.sync();
    assert!(!a.has("mods/lithium.jar") && !a.has("mods/sodium.jar"));
    // ...until it's back.
    a.write("mods/sodium.jar", b"sodium");
    std::fs::remove_file(dir.join("resting.json")).unwrap();
    a.sync();
    b.sync();
    for pc in [&a, &b] {
        assert!(pc.has("mods/sodium.jar") && pc.has("mods/lithium.jar") && pc.has("config/sodium.toml"), "{}", pc.device.name);
    }
    done(root);
}

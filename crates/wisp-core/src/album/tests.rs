use super::*;
use crate::snapshots::SnapshotReason;

const ME: &str = "9a439d5f-cb53-3739-aca3-f8e1ccb9148b";
const FRIEND: &str = "00000000-0000-0000-0000-000000000001";

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wisp-album-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn stats(world: &Path, base: &str, who: &str, play: u64, stone: u64, walked: u64, deaths: u64) {
    let dir = world.join(base);
    std::fs::create_dir_all(&dir).unwrap();
    let text = format!(
        r#"{{"stats":{{"minecraft:custom":{{"minecraft:play_time":{play},"minecraft:walk_one_cm":{walked},"minecraft:fall_one_cm":99999,"minecraft:deaths":{deaths}}},"minecraft:mined":{{"minecraft:stone":{stone},"minecraft:dirt":3}}}},"DataVersion":4903}}"#
    );
    std::fs::write(dir.join(format!("{who}.json")), text).unwrap();
}

fn made(world: &Path, who: &str, ids: &[&str]) {
    let dir = world.join("players/advancements");
    std::fs::create_dir_all(&dir).unwrap();
    let list: Vec<String> = ids.iter().map(|id| format!(r#""{id}":{{"criteria":{{}},"done":true}}"#)).collect();
    std::fs::write(dir.join(format!("{who}.json")), format!(r#"{{{},"minecraft:story/not_yet":{{"done":false}},"DataVersion":4903}}"#, list.join(","))).unwrap();
}

#[test]
fn counts_only_what_a_session_added() {
    let world = folder("tally");
    stats(&world, "players/stats", ME, 1_000, 10, 50_000, 1);
    stats(&world, "players/stats", FRIEND, 90_000, 900, 9_000_000, 40);
    made(&world, ME, &["minecraft:story/root", "minecraft:story/mine_stone"]);
    let before = Before::of([world.clone()]);
    assert_eq!(since(&before, std::slice::from_ref(&world), None), None, "nobody played");
    stats(&world, "players/stats", ME, 9_000, 422, 230_000, 4);
    stats(&world, "players/stats", FRIEND, 91_000, 901, 9_000_100, 40);
    made(&world, ME, &["minecraft:story/root", "minecraft:story/mine_stone", "minecraft:story/iron_tools", "minecraft:recipes/misc/torch"]);
    let tally = since(&before, std::slice::from_ref(&world), None).unwrap();
    assert_eq!((tally.mined, tally.most_mined.as_deref(), tally.travelled, tally.deaths), (412, Some("minecraft:stone"), 1_800, 3));
    assert_eq!(tally.advancements, ["minecraft:story/iron_tools"]);
    // On a server it's the player who asked, however much the others did.
    let friend = since(&before, &[world.clone()], Some(FRIEND)).unwrap();
    assert_eq!((friend.mined, friend.deaths), (1, 0));
    // A world from before it was kept in one folder, made during the session.
    let old = folder("tally-old");
    stats(&old, "stats", ME, 500, 7, 1_000, 0);
    assert_eq!(since(&before, &[old.clone()], None).unwrap().mined, 10);
    let _ = (std::fs::remove_dir_all(world), std::fs::remove_dir_all(old));
}

#[test]
fn names_what_the_game_has_no_words_for() {
    let mut ids = vec!["minecraft:story/mine_stone".to_string(), "somemod:deep/big_bad_boss".to_string()];
    name_advancements(&mut ids, Path::new("/nowhere.jar"));
    assert_eq!(ids, ["Mine stone", "Big bad boss"]);
}

#[test]
fn takes_only_the_land_near_a_spot() {
    let here = [Spot { dimension: "minecraft:overworld".into(), at: [500, 70, -10] }];
    for (path, near) in [
        ("region/r.0.-1.mca", true),
        ("region/r.1.0.mca", true),
        ("region/r.3.0.mca", false),
        ("entities/r.0.-1.mca", false),
        ("DIM-1/region/r.0.-1.mca", false),
        ("dimensions/minecraft/overworld/region/r.0.0.mca", true),
        ("dimensions/minecraft/the_nether/region/r.0.0.mca", false),
        ("level.dat", false),
    ] {
        assert_eq!(land_near(path, &here, 200), near, "{path}");
    }
}

fn session(id: &str, at: i64, world: Option<&str>, hosted: Option<&str>) -> Entry {
    Entry {
        id: id.into(),
        at,
        instance_id: Some("vanilla".into()),
        world: world.map(str::to_string),
        event: Event::Session {
            started_at: at - 60_000,
            ended_at: at,
            crashed: false,
            worlds: world.map(str::to_string).into_iter().collect(),
            new_worlds: vec![],
            screenshots: vec![],
            servers: vec![],
            device: "Mac".into(),
            label: "Vanilla".into(),
            tally: None,
            left_at: None,
            hosted: hosted.map(str::to_string),
        },
    }
}

fn point(id: &str, world: &str, at: i64) -> Summary {
    Summary { id: id.into(), instance_id: "vanilla".into(), world: world.into(), name: world.into(), created_at: at, reason: SnapshotReason::Auto, label: None, files: 1, total_bytes: 1, added_bytes: 1 }
}

#[test]
fn draws_a_session_only_from_the_world_as_it_was_then() {
    let hour = 3_600_000;
    let sessions = [
        session("e6", 60 * hour, None, None),
        session("e5", 50 * hour, None, Some("mine")),
        session("e4", 40 * hour, Some("Home"), None),
        session("e3", 30 * hour, Some("Home"), None),
        session("e2", 20 * hour, Some("Home"), None),
        session("e1", 10 * hour, None, Some("mine")),
    ];
    let points = [point("p3", "Home", 30 * hour + 5_000), point("px", "Other", 20 * hour + 5_000)];
    let found = |drawn: &[&str], servers: &[&str]| {
        let set = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<HashSet<_>>();
        due(&sessions, &points, &set(drawn), &set(servers)).into_iter().map(|due| (due.entry, due.source)).collect::<Vec<_>>()
    };
    // The newest as the world is now, an older one from its restore point, one without any not at
    // all; and nothing of a server nobody said yes to.
    assert_eq!(found(&[], &[]), [("e4".to_string(), Source::Now), ("e3".to_string(), Source::Point("p3".into()))]);
    // The newest is drawn already: that doesn't make the world as it is now an older one's.
    assert_eq!(found(&["e4"], &["mine"]), [("e5".to_string(), Source::Server("mine".into())), ("e3".to_string(), Source::Point("p3".into()))]);
    assert_eq!(found(&["e4", "e3", "e5"], &["mine"]), []);
}

#[test]
fn keeps_pictures_and_where_home_is_seen_from() {
    let journal = folder("pictures");
    let album = Album::new(&journal);
    let id = crate::journal::new_id(1_766_000_000_000);
    let picture = [0xff, 0xd8, 0xff, 0xe0, 1, 2, 3];
    album.keep(&id, "spot", &picture).unwrap();
    assert!(album.keep("../../elsewhere", "spot", &picture).is_err());
    assert!(album.keep(&id, "other", &picture).is_err());
    assert!(album.keep(&id, "home", b"<html>").is_err());
    let kept = &album.pictures()[&id];
    assert!(kept.spot.as_ref().is_some_and(|path| path.is_file()) && kept.home.is_none());
    let home = Spot { dimension: "minecraft:overworld".into(), at: [100, 70, 100] };
    let view = Outlook { dimension: home.dimension.clone(), from: [120.0, 90.0, 80.0], around: 0.6, down: 0.4 };
    album.settle_view("vanilla/Home", &home, &view).unwrap();
    // A bed moved to the other side of the room is the same home; another valley isn't.
    assert_eq!(album.view_of("vanilla/Home", &Spot { at: [108, 70, 95], ..home.clone() }), Some(view));
    assert_eq!(album.view_of("vanilla/Home", &Spot { at: [900, 70, 95], ..home.clone() }), None);
    assert_eq!(album.view_of("vanilla/Other", &home), None);
    album.forget().unwrap();
    album.forget().unwrap();
    assert!(album.pictures().is_empty() && journal.is_dir());
    let _ = std::fs::remove_dir_all(journal);
}

//! Three computers doing things in random order, with a cloud app that brings files when and in
//! whatever order it likes, and Wisp crashing now and then. Whatever happens, no play may be
//! lost, and once everything has arrived all three must have the same worlds.
//!
//! `WISP_SYNC_SEEDS=2000` tries more (`WISP_SYNC_FROM=60` skips the first ones); `WISP_SYNC_SEED=17` tries just that one and says what
//! happened.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::computer::*;
use crate::disk::faults::{Trouble, with};
use crate::snapshots::SnapshotReason;
use crate::sync::engine::*;
use crate::sync::sha1_of;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 11) as usize % n
    }
}

#[derive(Clone, Copy, Debug)]
struct Rules {
    settle: bool,
    /// Files arrive in the order they were made, all or nothing.
    in_order: bool,
    crashes: bool,
}

fn model(seed: u64, rules: Rules, say: bool) -> Result<(), String> {
    set_clock(1_700_000_000_000);
    let root = fresh(&format!("random-{}-{}-{}-{seed}", rules.settle, rules.in_order, rules.crashes));
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let pcs: Vec<Pc> = ["A", "B", "C"]
        .iter()
        .map(|name| {
            let mut pc = Pc::new(&root, name, &root.join(format!("cloud-{name}/Wisp")));
            pc.prefs.settle_conflicts = rules.settle;
            std::fs::create_dir_all(&pc.cloud).unwrap();
            pc
        })
        .collect();
    let all: Vec<&Pc> = pcs.iter().collect();
    pcs[0].make("Survival");
    // Each play adds its number to what the world holds, so any copy tells which plays are in it.
    let mut held: HashMap<String, Vec<usize>> = HashMap::new();
    let mut plays = 0;
    let mut play = |pc: &Pc, world: &str, plays: &mut usize| {
        let before = pc.world(world);
        let mut history: Vec<usize> = before.split(',').filter_map(|part| part.parse().ok()).collect();
        history.push(*plays);
        *plays += 1;
        let text = history.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
        pc.play(world, 7, &text);
        held.insert(sha1_of(text.as_bytes()), history);
        text
    };
    play(&pcs[0], "Home", &mut plays);
    pcs[0].write("config/start.toml", b"start");
    pcs[0].connect();
    meet(&all);
    pcs[1].connect();
    pcs[2].connect();
    meet(&all);
    let mut log: Vec<String> = Vec::new();
    let mut made: BTreeSet<String> = BTreeSet::from(["start.toml".to_string()]);
    let choose = |pc: &Pc, state: &Overview, rng: &mut Rng| {
        for item in &state.items {
            if let ItemState::Conflict { choices, .. } = &item.state {
                let commit = choices[rng.below(choices.len())].commit.clone();
                let how = match rng.below(3) {
                    0 => Resolution::Here,
                    1 => Resolution::Cloud { commit },
                    _ => Resolution::Both { commit },
                };
                let _ = pc.with(|ctx| resolve(ctx, &item.key, how));
            }
        }
    };
    for _ in 0..26 {
        let n = rng.below(3);
        let pc = &pcs[n];
        match rng.below(12) {
            0..=2 => {
                let worlds = pc.worlds();
                if worlds.is_empty() {
                    continue;
                }
                let world = worlds[rng.below(worlds.len())].0.clone();
                log.push(format!("{n} plays {world}: {}", play(pc, &world, &mut plays)));
            }
            3 => {
                let name = format!("{n}-{}.toml", log.len());
                pc.write(&format!("config/{name}"), name.as_bytes());
                made.insert(name.clone());
                log.push(format!("{n} adds {name}"));
            }
            4..=7 => {
                if rules.crashes && rng.below(3) == 0 {
                    let step = 1 + rng.below(120) as u64;
                    let trouble = [Trouble::Crash, Trouble::PowerCut { names: false }, Trouble::PowerCut { names: true }][rng.below(3)];
                    let cut = with(trouble, step, None, || pc.try_sync().map(|_| ()));
                    if cut.reached {
                        finish_cut_off(&pc.data, &pc.instances, &|_| false, tick());
                        log.push(format!("{n} is cut off ({trouble:?}) after {} -> {:?}", cut.trail, pc.worlds()));
                        continue;
                    }
                }
                let state = pc.sync();
                log.push(format!("{n} syncs -> {:?} {:?}", pc.worlds(), state.settled));
                if let Some(failed) = state.items.iter().find(|item| matches!(item.state, ItemState::Failed { .. })) {
                    return Err(format!("failed: {failed:?}\n{}", log.join("\n")));
                }
                choose(pc, &state, &mut rng);
            }
            _ => {
                let to = &pcs[(n + 1 + rng.below(2)) % 3];
                if rules.in_order {
                    deliver_some(&pc.cloud, &to.cloud, &mut |_| true);
                } else {
                    deliver_some(&pc.cloud, &to.cloud, &mut |_| rng.below(2) == 0);
                }
                log.push(format!("{n}'s files get to {}", to.device.name));
            }
        }
    }
    // Everything arrives; they take turns until there's nothing left to do.
    let mut rounds = 0;
    loop {
        rounds += 1;
        meet(&all);
        let look = || (all.iter().map(|pc| pc.worlds()).collect::<Vec<_>>(), files_in(&pcs[0].cloud.join("items")).len());
        let before = look();
        for pc in &pcs {
            let state = pc.sync();
            choose(pc, &state, &mut rng);
            meet(&all);
        }
        log.push(format!("round {rounds}: {:?}", all.iter().map(|pc| pc.worlds()).collect::<Vec<_>>()));
        if look() == before {
            break;
        }
        later(11 * MINUTE);
        if rounds > 15 {
            return Err(format!("never settles\n{}", log.join("\n")));
        }
    }
    let texts = |pc: &Pc| pc.worlds().into_iter().map(|(_, text)| text).collect::<BTreeSet<_>>();
    let configs = |pc: &Pc| ls(&pc.game().join("config")).into_iter().collect::<BTreeSet<_>>();
    if pcs.iter().any(|pc| texts(pc) != texts(&pcs[0])) {
        return Err(format!("ended apart\n{}", log.join("\n")));
    }
    if pcs.iter().any(|pc| configs(pc) != made) {
        return Err(format!("configs lost: {made:?} but {:?}\n{}", all.iter().map(|pc| configs(pc)).collect::<Vec<_>>(), log.join("\n")));
    }
    let mut safe: HashSet<usize> = HashSet::new();
    for pc in &pcs {
        for text in texts(pc) {
            safe.extend(text.split(',').filter_map(|part| part.parse::<usize>().ok()));
        }
        for point in pc.snapshots.list().iter().filter(|point| matches!(point.reason, SnapshotReason::BeforeRestore | SnapshotReason::Manual)) {
            for entry in pc.snapshots.entries(&point.id).unwrap() {
                if let Some(history) = held.get(&entry.hash).filter(|_| pc.snapshots.has_object(&entry.hash)) {
                    safe.extend(history);
                }
            }
        }
    }
    let lost: Vec<usize> = (0..plays).filter(|play| !safe.contains(play)).collect();
    if !lost.is_empty() {
        return Err(format!("lost plays {lost:?}\n{}", log.join("\n")));
    }
    if say {
        println!("{}", log.join("\n"));
    }
    done(root);
    Ok(())
}

fn try_many(rules: Rules) {
    let number = |name: &str| std::env::var(name).ok().and_then(|value| value.parse::<u64>().ok());
    if let Some(seed) = number("WISP_SYNC_SEED") {
        return model(seed, rules, true).unwrap_or_else(|error| panic!("{rules:?} seed {seed}: {error}"));
    }
    let seeds = number("WISP_SYNC_SEEDS").unwrap_or(60);
    let from = number("WISP_SYNC_FROM").unwrap_or(0) + 1;
    let failed: Vec<(u64, String)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4).map(|n| scope.spawn(move || (from..=seeds).filter(|seed| seed % 4 == n).filter_map(|seed| Some((seed, model(seed, rules, false).err()?))).collect::<Vec<_>>())).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
    });
    if let Some((seed, error)) = failed.iter().min_by_key(|(_, error)| error.len()) {
        panic!("{} of {seeds} failed ({:?}). The shortest, seed {seed}: {error}", failed.len(), failed.iter().map(|(seed, _)| seed).collect::<Vec<_>>());
    }
}

#[test]
fn anything_in_order() {
    try_many(Rules { settle: true, in_order: true, crashes: false });
}

#[test]
fn anything_in_any_order() {
    try_many(Rules { settle: true, in_order: false, crashes: false });
}

#[test]
fn anything_with_crashes() {
    try_many(Rules { settle: true, in_order: false, crashes: true });
}

#[test]
fn anything_when_the_player_chooses() {
    try_many(Rules { settle: false, in_order: false, crashes: true });
}

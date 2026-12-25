//! How quickly Spectate hears of things from a running server that `rcon::prepare` was run for:
//!
//!   cargo run -p wisp-core --example spectate_live -- <server folder> <game .jar> [prepare]
//!
//! Changes blocks at the spawn, so only for a copy of a world.

use std::path::Path;
use std::time::{Duration, Instant};

use wisp_core::hosting::rcon::{self, Rcon};
use wisp_core::spectate::live::Live;
use wisp_core::spectate::{Wanted, World};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let given: Vec<String> = std::env::args().skip(1).collect();
    let dir = Path::new(&given[0]);
    if given.get(2).is_some() {
        return rcon::prepare(dir);
    }
    let mut rcon = Rcon::to(dir).await?;
    let mut world = World::open(&dir.join("world"), Path::new(&given[1]), &[])?;
    let ([x, _, z], _) = world.start();
    println!("{}", rcon.run(&format!("forceload add {x} {z}")).await?);
    for name in ["Alex", "Steve"] {
        rcon.run(&format!("summon armor_stand {x} 200 {z} {{NoGravity:1b,Tags:[\"wisp\"],CustomName:\"{name}\"}}")).await?;
    }
    let mut live = Live::default();
    let begun = Instant::now();
    for _ in 0..100 {
        for what in ["Pos", "Rotation"] {
            let answer = rcon.run(&format!("execute as @e[tag=wisp] run data get entity @s {what}")).await?;
            live.hear_all(&answer);
        }
        live.step();
    }
    println!("asking once takes {:?}; heard {:?}", begun.elapsed() / 100, live.players(&["Alex".into(), "Steve".into()]).iter().map(|player| (&player.name, player.at, player.trail.len())).collect::<Vec<_>>());
    let want = |stamp| [Wanted { x: x >> 4, z: z >> 4, stamp, under: None }];
    rcon.run("save-all flush").await?;
    let mut stamp = world.draw("minecraft:overworld", &want(0))[0].stamp;
    for round in 0..8 {
        rcon.run(&format!("setblock {x} 190 {z} {}", if round % 2 == 0 { "stone" } else { "air" })).await?;
        let begun = Instant::now();
        rcon.run("save-all flush").await?;
        let saved = begun.elapsed();
        while begun.elapsed() < Duration::from_secs(10) {
            let drawn = world.draw("minecraft:overworld", &want(stamp));
            if drawn[0].mesh.is_some() && drawn[0].stamp != stamp {
                stamp = drawn[0].stamp;
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        println!("round {round}: saving took {saved:?}, drawn after {:?}, {:?}", begun.elapsed(), world.changes().last());
    }
    rcon.run("kill @e[tag=wisp]").await?;
    rcon.run(&format!("forceload remove {x} {z}")).await?;
    Ok(())
}

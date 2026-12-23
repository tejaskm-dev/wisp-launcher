//! Serves one world the way Spectate's page asks for it, to work on the page in a browser:
//!
//!   cargo run --release -p wisp-core --example spectate_serve -- <world folder> <game .jar>
//!
//! then open the preview with `?spectate=4620`. Players walk in circles. With
//! `WALK=minecraft:the_nether` they stand about in the Nether.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::time::Instant;

use wisp_core::spectate::{Wanted, World, pack};

fn main() {
    let given: Vec<String> = std::env::args().skip(1).collect();
    let begun = Instant::now();
    let mut world = World::open(Path::new(&given[0]), Path::new(&given[1]), &[]).expect("the world and the game");
    let (spawn, time) = world.start();
    let mut stood = None;
    println!("opened in {:?}; begins at {spawn:?}, time {time}; places {:?}; sheet {:?}", begun.elapsed(), world.dimensions(), world.sheet_size());
    for mut stream in TcpListener::bind(format!("127.0.0.1:{}", given.get(2).map_or("4620", String::as_str))).expect("a free port").incoming().flatten() {
        let mut reader = BufReader::new(stream.try_clone().expect("the connection"));
        let (mut first, mut length) = (String::new(), 0);
        let _ = reader.read_line(&mut first);
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0; length];
        let _ = reader.read_exact(&mut body);
        let asked: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
        let dimension = asked["dimension"].as_str().unwrap_or("minecraft:overworld").to_string();
        let answer: Vec<u8> = if first.contains("/open") {
            use base64::Engine as _;
            let begins = world.begin(&dimension);
            let sheet = base64::engine::general_purpose::STANDARD.encode(world.sheet().expect("the sheet"));
            serde_json::json!({ "sheet": sheet, "size": world.sheet_size(), "places": world.dimensions(), "start": begins, "time": time }).to_string().into_bytes()
        } else if first.contains("/chunks") {
            let wanted: Vec<Wanted> = asked["chunks"].as_array().into_iter().flatten().map(|one| Wanted { x: one[0].as_i64().unwrap_or(0) as i32, z: one[1].as_i64().unwrap_or(0) as i32, stamp: one[2].as_u64().unwrap_or(0) as u32, under: one[3].as_i64().zip(one[4].as_i64()).map(|(from, to)| (from as i32, to as i32)) }).collect();
            let begun = Instant::now();
            let packed = pack(&world.draw(&dimension, &wanted));
            println!("{} chunks, {} KB, {:?}", wanted.len(), packed.len() / 1024, begun.elapsed());
            packed
        } else {
            let t = begun.elapsed().as_secs_f64() / 6.0;
            let walk = |name: &str, off: f64, wide: f64, world: &mut World| {
                let (x, z) = (spawn[0] as f64 + (t + off).cos() * wide, spawn[2] as f64 + (t + off).sin() * wide);
                let y = world.ground("minecraft:overworld", x.floor() as i32, z.floor() as i32).unwrap_or(spawn[1]) + 1;
                serde_json::json!({ "name": name, "at": [x, y, z], "turn": [(t + off).to_degrees() % 360.0, 8.0], "dimension": "minecraft:overworld" })
            };
            let mut players = [walk("Alex", 0.0, 9.0, &mut world), walk("Steve", 2.0, 16.0, &mut world)];
            if let Ok(place) = std::env::var("WALK") {
                let [x, y, z] = *stood.get_or_insert_with(|| world.begin(&place));
                for (index, player) in players.iter_mut().enumerate() {
                    player["dimension"] = place.as_str().into();
                    player["at"] = serde_json::json!([f64::from(x) + 0.5 + index as f64 * 2.0, y + 1, f64::from(z) + 0.5]);
                    player["under"] = true.into();
                }
            }
            serde_json::json!({ "players": players, "time": time, "running": true }).to_string().into_bytes()
        };
        let _ = write!(stream, "HTTP/1.1 200 OK\r\naccess-control-allow-origin: *\r\naccess-control-allow-headers: *\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", answer.len());
        let _ = stream.write_all(&answer);
    }
}

//! The phone's engine without the phone: links to a computer and asks it things, one per line on
//! stdin (`method {"params":…}`), printing each answer. Keeps its link in the given folder.
//!   cargo run -p wisp-phone --example ask -- <folder> [wisp://link/…]
use std::{io::BufRead, sync::Arc, time::{Duration, Instant}};
use serde_json::{Value, json};

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("a folder");
    std::fs::create_dir_all(&dir).unwrap();
    let engine = wisp_phone::Engine::new(&dir, "Test phone", "ask", None, Arc::new(|_| {})).unwrap();
    if let Some(code) = args.next() {
        engine.clone().call("link".into(), json!({ "code": code })).await.expect("linking");
    }
    engine.clone().call("wake".into(), json!({})).await.unwrap();
    let mut computer = Value::Null;
    for _ in 0..80 {
        let found = engine.clone().call("computers".into(), json!({})).await.unwrap();
        if let Some(on) = found.as_array().and_then(|all| all.iter().find(|one| one["way"] == "direct" || one["way"] == "relayed")) {
            println!("linked: {}", on["way"]);
            computer = on["id"].clone();
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    for line in std::io::stdin().lock().lines().map_while(Result::ok).filter(|line| !line.trim().is_empty()) {
        let (method, params) = line.split_once(' ').unwrap_or((&line, "{}"));
        let started = Instant::now();
        let params: Value = serde_json::from_str(params).expect("params in JSON");
        let answer = engine.clone().call("ask".into(), json!({ "computer": computer, "method": method, "params": params })).await;
        let words = match answer { Ok(value) => value.to_string(), Err(why) => format!("PROBLEM {why}") };
        println!("{method} ({} ms): {}", started.elapsed().as_millis(), words.chars().take(1500).collect::<String>());
    }
}

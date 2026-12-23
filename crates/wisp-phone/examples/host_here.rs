//! Runs a server the way the phone app does, on this computer, to try it without a phone:
//! `cargo run -p wisp-phone --example host_here -- <folder> <java> <method> [params as JSON] …`
//! Every method is asked in turn; `wait:running` waits for a server to come up, `sleep:5` waits.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use wisp_phone::Engine;
use wisp_phone::host::Place;

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let (dir, java) = (args.next().expect("a folder"), args.next().expect("a java"));
    let quiet = std::env::var("QUIET").is_ok();
    let engine = Engine::new(&dir, "Trial", "Trial", Some(Place { starter: java.into() }), Arc::new(move |event: Value| if !quiet { println!("  told {}", cut(&event.to_string(), 260)) })).expect("an engine");
    let ask = |method: String, params: Value| engine.clone().call("ask".into(), json!({ "computer": "phone", "method": method, "params": params }));
    let steps: Vec<String> = args.collect();
    let mut at = 0;
    while let Some(step) = steps.get(at) {
        at += 1;
        if let Some(seconds) = step.strip_prefix("sleep:") {
            tokio::time::sleep(Duration::from_secs(seconds.parse().expect("seconds"))).await;
            continue;
        }
        if let Some(state) = step.strip_prefix("wait:") {
            for _ in 0..600 {
                let servers = ask("get_hosted_servers".into(), json!({})).await.unwrap_or_default();
                if servers.as_array().is_some_and(|servers| servers.iter().any(|server| server["state"] == state)) {
                    println!("{state}");
                    break;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            continue;
        }
        let mut params = json!({});
        if let Some(next) = steps.get(at).filter(|next| next.starts_with('{')) {
            // `$id` is the first server's.
            let first = ask("get_hosted_servers".into(), json!({})).await.ok().and_then(|servers| servers[0]["id"].as_str().map(str::to_string)).unwrap_or_default();
            params = serde_json::from_str(&next.replace("$id", &first)).expect("JSON");
            at += 1;
        }
        match ask(step.clone(), params).await {
            Ok(answer) => println!("{step}: {}", cut(&answer.to_string(), 1500)),
            Err(error) => println!("{step} FAILED: {error}"),
        }
    }
}

fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

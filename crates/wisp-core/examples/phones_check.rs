//! Lets phones into a server that's in a data folder already, starts it, types what's given into
//! its console and says what came of it.
//!   WISP_DATA=<folder> WISP_SERVER=<id> pnpm rust example phones_check "fwhitelist add Notch" ...
//! Use a copy of the data folder: it changes the server.

use std::sync::Arc;
use std::time::Duration;

use wisp_core::hosting::install::{self, PrepareOptions};
use wisp_core::hosting::process::{self, RunState, ServerEvent};
use wisp_core::hosting::{ServerStore, phones, players};
use wisp_core::launch::GameFiles;

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as i64).unwrap_or_default()
}

#[tokio::main]
async fn main() {
    let data = std::path::PathBuf::from(std::env::var("WISP_DATA").expect("WISP_DATA"));
    let store = ServerStore::new(data.join("servers"));
    let server = store.get(&std::env::var("WISP_SERVER").expect("WISP_SERVER")).expect("that server");
    let dir = store.dir_of(&server.id).expect("its folder");
    let client = wisp_core::download_client().expect("client");
    let mut on = server.phones.clone().unwrap_or_default();
    on.port = std::env::var("WISP_PHONES").ok().and_then(|port| port.parse().ok()).unwrap_or(19177);
    println!("cannot: {:?}", phones::cannot(&server));
    println!("installed: {:?}", phones::install(&client, &server, &dir, &mut on).await);
    phones::write_config(&server, &dir, on.port, phones::Way::Here).expect("settings");
    let server = store.update(&server.id, |server| server.phones = Some(on)).expect("saved");
    let java_paths = Default::default();
    let options = PrepareOptions { memory_mb: 2048, java_major: None, java_paths: &java_paths, jvm_args: Vec::new(), concurrency: 16 };
    let mut plan = install::prepare(&client, &GameFiles::new(&data), &server, &dir, &options, &|_| {}).await.expect("prepare");
    let inner = std::env::var("WISP_INNER").ok().and_then(|port| port.parse().ok());
    plan.listen_on(inner.unwrap_or_else(|| std::net::TcpListener::bind(("127.0.0.1", 0)).and_then(|listener| listener.local_addr()).expect("a free port").port()));
    let events = Arc::new(|event: ServerEvent| {
        if let ServerEvent::Lines { lines } = event {
            for line in lines {
                let text = line.text.to_lowercase();
                if ["whitelist", "geyser", "floodgate", "player", "error", "via", "operator", "unknown", "disconnect", "lost connection", "uuid"].iter().any(|word| text.contains(word)) {
                    println!("  | {}", line.text.chars().take(220).collect::<String>());
                }
            }
        }
    });
    let running = process::start(&plan, now_ms, events).expect("start");
    for _ in 0..200 {
        if running.state().is_over() || running.state() == RunState::Running {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    println!("state: {:?}", running.state());
    tokio::time::sleep(Duration::from_secs(3)).await;
    for command in std::env::args().skip(1) {
        println!("> {command}");
        if let Some((name, uuid)) = command.strip_prefix("let-in ").and_then(|rest| rest.split_once(' ')) {
            players::add(&dir, players::List::Whitelist, name, uuid, now_ms()).expect("added");
            running.send("whitelist reload").await.expect("send");
        } else {
            running.send(&command).await.expect("send");
        }
        tokio::time::sleep(Duration::from_millis(2500)).await;
        println!("  whitelist: {:?}", players::read(&dir, players::List::Whitelist).iter().map(|entry| format!("{} {}", entry.name, entry.uuid)).collect::<Vec<_>>());
    }
    println!("exit: {:?}", running.stop().await);
}

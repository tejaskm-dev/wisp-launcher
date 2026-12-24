//! How long each of Wisp's relays takes to connect, to take a message, and to let go; and all of
//! them together, the way Wisp uses them.
//!   pnpm rust example relay_times
use std::time::{Duration, Instant};
use wisp_core::social::{DEFAULT_RELAYS, Message, Net, SocialData};

async fn try_it(name: String, relays: Vec<String>) {
    let mut line = format!("{name}:");
    for _ in 0..2 {
        let keys = SocialData::default().keys();
        let mut last = Instant::now();
        let mut took = || format!("{:.2} s", std::mem::replace(&mut last, Instant::now()).elapsed().as_secs_f32());
        let Ok((net, _)) = Net::connect(keys.clone(), &relays).await else { continue };
        let (connected, on) = (took(), net.connected().await);
        let sent = net.send(&keys.public_key(), &Message::Typing { party_id: None }).await.is_ok();
        let sending = took();
        net.shutdown().await;
        line += &format!("  connect {connected} ({on} on), send {sending}{}, let go {}", if sent { "" } else { " (NO)" }, took());
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    println!("{line}");
}

#[tokio::main]
async fn main() {
    let all: Vec<String> = DEFAULT_RELAYS.iter().map(|relay| relay.to_string()).collect();
    let mut tries: Vec<_> = all.iter().map(|relay| tokio::spawn(try_it(relay.clone(), vec![relay.clone()]))).collect();
    tries.push(tokio::spawn(try_it("all together".into(), all)));
    for one in tries {
        let _ = one.await;
    }
}

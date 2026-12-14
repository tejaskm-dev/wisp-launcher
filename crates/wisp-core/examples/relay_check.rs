//! Which relays take and hand back Wisp's messages: sends a gift wrap from one throwaway key to
//! another through each relay on its own, then asks the same relay for it.
//!
//! `cargo run -p wisp-core --example relay_check -- [wss://relay …]` (no arguments: Wisp's own list
//! and a few candidates).

use std::time::{Duration, Instant};

use nostr::prelude::*;
use wisp_core::social::{self, Message, Profile};

const CANDIDATES: [&str; 6] = ["wss://relay.0xchat.com", "wss://nostr.mom", "wss://relay.nostr.net", "wss://offchain.pub", "wss://nostr.oxtr.dev", "wss://relay.snort.social"];

#[tokio::main]
async fn main() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let mut relays: Vec<String> = std::env::args().skip(1).collect();
    if relays.is_empty() {
        relays = social::DEFAULT_RELAYS.iter().chain(CANDIDATES.iter()).map(|relay| relay.to_string()).collect();
        relays.dedup();
    }
    for relay in relays {
        let started = Instant::now();
        let verdict = check(&relay).await;
        println!("{relay:<32} {:<60} {:>5} ms", verdict, started.elapsed().as_millis());
    }
}

async fn check(relay: &str) -> String {
    let (alice, bob) = (Keys::generate(), Keys::generate());
    let message = Message::Request { profile: Profile { name: "relay check".into(), face: None }, note: None };
    let Ok(event) = social::wrap(&alice, &bob.public_key(), &message) else {
        return "couldn't wrap".into();
    };
    let client = nostr_sdk::prelude::Client::new();
    if client.add_relay(relay).await.is_err() {
        return "bad address".into();
    }
    client.connect().and_wait(Duration::from_secs(6)).await;
    let sent = match tokio::time::timeout(Duration::from_secs(8), client.send_event(&event)).await {
        Ok(Ok(output)) if !output.success.is_empty() => "took it".to_string(),
        Ok(Ok(output)) => format!("refused: {}", output.failed.values().next().cloned().unwrap_or_default()),
        Ok(Err(error)) => format!("error: {error}"),
        Err(_) => "timed out sending".into(),
    };
    if sent != "took it" {
        client.shutdown().await;
        return sent;
    }
    let filter = Filter::new().kind(Kind::GiftWrap).pubkey(bob.public_key()).since(Timestamp::from_secs(Timestamp::now().as_secs().saturating_sub(3 * 24 * 3600)));
    let found = client.fetch_events(filter).timeout(Duration::from_secs(8)).await;
    client.shutdown().await;
    match found {
        Ok(events) if events.iter().any(|found| found.id == event.id) => "took it, handed it back".into(),
        Ok(_) => "took it, but didn't hand it back".into(),
        Err(error) => format!("took it; fetching failed: {error}"),
    }
}

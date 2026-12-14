//! How Wisp's chat does over the real public relays: two throwaway identities trade messages,
//! a typing note and read receipts, each in an encrypted gift wrap, and every step is timed from
//! the send to the moment the other side has it. Nothing here touches your own friends key.
//!
//!   cargo run -p wisp-core --example chat_check [rounds]

use std::collections::HashSet;
use std::time::{Duration, Instant};

use nostr::prelude::Keys;
use wisp_core::social::{self, ClientNotification, Message, Net, Received, StreamExt};

/// Waits for Wisp messages until `want` says it has what it waited for.
async fn wait_for(keys: &Keys, events: &mut social::Notifications, seen: &mut HashSet<String>, within: Duration, mut want: impl FnMut(&Received) -> bool) -> bool {
    tokio::time::timeout(within, async {
        while let Some(notification) = events.next().await {
            if let ClientNotification::Event { event, .. } = notification
                && let Some(received) = social::unwrap(keys, &event)
                // The same wrap arrives from several relays: once is enough.
                && seen.insert(received.id.clone())
                && want(&received)
            {
                return true;
            }
        }
        false
    })
    .await
    .unwrap_or(false)
}

fn summary(label: &str, times: &[Duration]) {
    if times.is_empty() {
        println!("{label:<28} nothing arrived");
        return;
    }
    let mut sorted = times.to_vec();
    sorted.sort();
    let ms = |duration: Duration| duration.as_millis();
    println!("{label:<28} n={:<3} fastest {:>5} ms  median {:>5} ms  slowest {:>5} ms", sorted.len(), ms(sorted[0]), ms(sorted[sorted.len() / 2]), ms(sorted[sorted.len() - 1]));
}

#[tokio::main]
async fn main() {
    let rounds: usize = std::env::args().nth(1).and_then(|text| text.parse().ok()).unwrap_or(8);
    let relays: Vec<String> = social::DEFAULT_RELAYS.iter().map(|relay| relay.to_string()).collect();
    let (alice, bob) = (Keys::generate(), Keys::generate());

    let started = Instant::now();
    let ((a, mut a_events), (b, mut b_events)) = tokio::join!(async { Net::connect(alice.clone(), &relays).await.expect("alice connects") }, async { Net::connect(bob.clone(), &relays).await.expect("bob connects") });
    println!("connected in {} ms: alice {} of {} relays, bob {}", started.elapsed().as_millis(), a.connected().await, relays.len(), b.connected().await);
    // Subscriptions settle on the relays before the first send counts.
    tokio::time::sleep(Duration::from_secs(2)).await;

    let (mut a_seen, mut b_seen) = (HashSet::new(), HashSet::new());
    let mut sent_ack = Vec::new();
    let mut arrived = Vec::new();
    let mut missing = 0;
    let mut out_of_order = 0;

    // Messages one after another, the way someone types: each timed until Bob has it.
    let mut last_index = None;
    for round in 0..rounds {
        let id = format!("m{round}");
        let text = format!("message {round} from the chat check");
        let start = Instant::now();
        a.send(&bob.public_key(), &Message::Chat { id: Some(id.clone()), party_id: None, text: text.clone(), reply_to: None, sent: None }).await.expect("a relay took it");
        sent_ack.push(start.elapsed());
        let got = wait_for(&bob, &mut b_events, &mut b_seen, Duration::from_secs(20), |received| {
            if let Message::Chat { id: Some(got), text: got_text, .. } = &received.message {
                let index: usize = got.trim_start_matches('m').parse().unwrap_or(usize::MAX);
                if last_index.is_some_and(|last| index < last) {
                    out_of_order += 1;
                }
                last_index = Some(index);
                return got == &id && got_text == &text;
            }
            false
        })
        .await;
        if got {
            arrived.push(start.elapsed());
        } else {
            missing += 1;
        }
    }

    // A burst: five sent at once, the way Wisp sends quick messages (each on its own). All must
    // arrive, and read in the order they were written.
    let burst: Vec<String> = (0..5).map(|index| format!("b{index}")).collect();
    let start = Instant::now();
    let base = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let to = bob.public_key();
    let wires: Vec<Message> = burst.iter().enumerate().map(|(index, id)| Message::Chat { id: Some(id.clone()), party_id: None, text: format!("burst {id}"), reply_to: None, sent: Some(base + index as i64 * 40) }).collect();
    let sends = wires.iter().map(|wire| a.send(&to, wire));
    for sent in futures_util::future::join_all(sends).await {
        sent.expect("a relay took it");
    }
    let mut burst_left: HashSet<String> = burst.iter().cloned().collect();
    let mut burst_order = Vec::new();
    wait_for(&bob, &mut b_events, &mut b_seen, Duration::from_secs(30), |received| {
        if let Message::Chat { id: Some(id), sent, .. } = &received.message
            && burst_left.remove(id)
        {
            burst_order.push((id.clone(), social::chat_time(received.at, *sent)));
        }
        burst_left.is_empty()
    })
    .await;
    let burst_time = start.elapsed();

    // Typing, then a read receipt back the other way.
    let start = Instant::now();
    a.send(&bob.public_key(), &Message::Typing { party_id: None }).await.expect("a relay took it");
    let typing = wait_for(&bob, &mut b_events, &mut b_seen, Duration::from_secs(20), |received| matches!(received.message, Message::Typing { .. })).await.then(|| start.elapsed());

    let start = Instant::now();
    b.send(&alice.public_key(), &Message::Receipt { ids: vec!["m0".into()], party_id: None, read: true }).await.expect("a relay took it");
    let receipt = wait_for(&alice, &mut a_events, &mut a_seen, Duration::from_secs(20), |received| matches!(&received.message, Message::Receipt { read: true, .. })).await.then(|| start.elapsed());

    println!();
    summary("a relay took it (send)", &sent_ack);
    summary("message reached the friend", &arrived);
    println!("{:<28} {} of {} arrived{}", "", rounds - missing, rounds, if out_of_order > 0 { format!(", {out_of_order} out of order") } else { String::new() });
    if burst_left.is_empty() {
        let arrival: Vec<String> = burst_order.iter().map(|(id, _)| id.clone()).collect();
        let mut shown = burst_order.clone();
        shown.sort_by_key(|(_, at)| *at);
        let shown: Vec<String> = shown.into_iter().map(|(id, _)| id).collect();
        println!("{:<28} all 5 in {} ms, arrived as {}, shown as {}{}", "burst of five", burst_time.as_millis(), arrival.join(" "), shown.join(" "), if shown == burst { " (in order)" } else { " (OUT OF ORDER)" });
    } else {
        println!("{:<28} {} of 5 missing after 30 s", "burst of five", burst_left.len());
    }
    println!("{:<28} {}", "typing note", typing.map_or("didn't arrive".into(), |time| format!("{} ms", time.as_millis())));
    println!("{:<28} {}", "read receipt back", receipt.map_or("didn't arrive".into(), |time| format!("{} ms", time.as_millis())));
}

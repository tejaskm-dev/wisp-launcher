//! Who's found by a Minecraft name right now, as Add a friend would.
//!   pnpm rust example name_check <name>
use nostr::prelude::Keys;
use wisp_core::{friend_names, social};

#[tokio::main]
async fn main() {
    let name = std::env::args().nth(1).expect("a Minecraft name");
    let relays = social::DEFAULT_RELAYS.map(String::from);
    let (net, _listening) = social::Net::connect(Keys::generate(), &relays).await.expect("the relays");
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    println!("{} of {} relays", net.connected().await, relays.len());
    let cards = friend_names::resolve(net.client(), &name).await.expect("an answer");
    println!("found {}", cards.len());
    for card in cards {
        println!("  {:?} in Wisp, plays as {}, {}..., filed {} min ago", card.name, card.minecraft, &card.key[..12], (nostr::prelude::Timestamp::now().as_secs() as i64 - card.at / 1000) / 60);
    }
    net.shutdown().await;
}

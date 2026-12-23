//! A pretend friend, for trying out friends and chats by hand: asks to be friends with a code, then
//! says hello, answers what it's told, and asks you into a group with it.
//!
//!   cargo run -p wisp-core --example friend_bot -- <friend code> [seconds]

use std::time::{Duration, Instant};

use nostr::prelude::Keys;
use wisp_core::social::{self, ClientNotification, Message, Net, Party, Profile, Status, StreamExt};

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let you = social::parse_code(&args.next().expect("a friend code")).expect("a friend code");
    let until = Instant::now() + Duration::from_secs(args.next().and_then(|text| text.parse().ok()).unwrap_or(120));
    let relays: Vec<String> = social::DEFAULT_RELAYS.iter().map(|relay| relay.to_string()).collect();
    let keys = Keys::generate();
    let me = social::code_of(&keys.public_key());
    let (net, mut events) = Net::connect(keys.clone(), &relays).await.expect("connects");
    tokio::time::sleep(Duration::from_secs(3)).await;
    let profile = Profile { name: "MapleFox".into(), face: None };
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let chat = |party: Option<&str>, text: &str| Message::Chat { id: Some(format!("bot{}", now())), party_id: party.map(Into::into), text: text.into(), reply_to: None, sent: Some(now()) };
    net.send(&you, &Message::Request { profile: profile.clone(), note: Some("we built the lighthouse".into()) }).await.expect("asks");
    println!("asked");
    let party = Party { id: format!("bot-party-{}", now()), name: "Lantern crew".into(), leader: me.clone(), members: vec![me], created: now() };
    let mut members = party.members.clone();
    while Instant::now() < until {
        let Ok(Some(event)) = tokio::time::timeout(Duration::from_secs(5), events.next()).await else { continue };
        let ClientNotification::Event { event, .. } = event else { continue };
        let Some(got) = social::unwrap(&keys, &event).filter(|got| got.from == you) else { continue };
        println!("got {:?}", got.message);
        match got.message {
            Message::Accept { .. } => {
                let here = Message::Presence { profile: profile.clone(), status: Status::Playing { label: Some("Fabric 26.3".into()), world: Some("Lighthouse".into()), since: now() }, hosting: vec![], hello: true, availability: Default::default(), note: None };
                net.send(&you, &here).await.unwrap();
                net.send(&you, &chat(None, "hey, are you on your phone?")).await.unwrap();
            }
            Message::Chat { party_id: None, .. } => {
                net.send(&you, &chat(None, "got it. come to the group")).await.unwrap();
                net.send(&you, &Message::PartyInvite { party: party.clone() }).await.unwrap();
            }
            Message::Chat { party_id: Some(id), .. } => {
                net.send(&you, &Message::Typing { party_id: Some(id.clone()) }).await.unwrap();
                tokio::time::sleep(Duration::from_secs(3)).await;
                net.send(&you, &chat(Some(&id), "the lanterns look great tonight")).await.unwrap();
            }
            Message::PartyJoin { party_id } => {
                members.push(social::code_of(&you));
                net.send(&you, &Message::PartyUpdate { party: Party { members: members.clone(), ..party.clone() } }).await.unwrap();
                net.send(&you, &chat(Some(&party_id), "welcome in")).await.unwrap();
            }
            _ => {}
        }
    }
    net.shutdown().await;
}

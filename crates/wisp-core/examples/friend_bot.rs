//! A pretend friend, for trying out friends and chats by hand: asks to be friends with a code, then
//! says hello, answers what it's told, and asks you into a group with it. It "hosts" a server phones
//! can join (at an address nothing answers), whose chat wants you to say a number first; it takes
//! that as said when you write "in" to it.
//!
//!   pnpm rust example friend_bot <friend code> [seconds]

use std::time::{Duration, Instant};

use nostr::prelude::Keys;
use wisp_core::server_chat::ChatLine;
use wisp_core::social::{self, ClientNotification, Message, Net, Party, Profile, ServerCard, Status, StreamExt};

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let code = args.next().expect("a friend code");
    let until = Instant::now() + Duration::from_secs(args.next().and_then(|text| text.parse().ok()).unwrap_or(120));
    let relays: Vec<String> = social::DEFAULT_RELAYS.iter().map(|relay| relay.to_string()).collect();
    let keys = Keys::generate();
    let me = social::code_of(&keys.public_key());
    let (net, mut events) = Net::connect(keys.clone(), &relays).await.expect("connects");
    let you = match social::parse_code(&code) {
        Ok(you) => you,
        Err(_) => social::parse_code(&wisp_core::friend_codes::resolve(net.client(), &code).await.expect("asked").expect("somebody with that code").key).unwrap(),
    };
    let profile = Profile { name: "MapleFox".into(), face: None };
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let chat = |party: Option<&str>, text: &str| Message::Chat { id: Some(format!("bot{}", now())), party_id: party.map(Into::into), text: text.into(), reply_to: None, sent: Some(now()) };
    net.send(&you, &Message::Request { profile: profile.clone(), note: Some("we built the lighthouse".into()) }).await.expect("asks");
    println!("asked");
    // Asks to the next group each time it's written to.
    let mut groups: Vec<Party> = [("Lantern crew", Some("lantern")), ("Sunday builders", None), ("Nether run", Some("map"))]
        .iter()
        .enumerate()
        .map(|(n, (name, picture))| Party { id: format!("bot-{}-{n}", now()), name: name.to_string(), leader: me.clone(), members: vec![me.clone()], created: now(), open: true, picture: picture.map(str::to_string), able: vec![me.clone()], names: [(me.clone(), profile.name.clone())].into() })
        .collect();
    let mut asked = 0;
    let server: ServerCard = serde_json::from_value(serde_json::json!({
        "id": "lighthouse", "name": "Lighthouse", "gameVersion": "26.3", "loader": "vanilla", "software": "paper",
        "online": true, "players": 3, "maxPlayers": 20, "phones": "lighthouse.example.net:19132",
    })).unwrap();
    let here = || Message::Presence {
        profile: profile.clone(), status: Status::Playing { label: Some("Fabric 26.3".into()), world: Some("Lighthouse".into()), since: now() },
        hosting: vec![server.clone()], hello: false, availability: Default::default(), note: None, sent: Some(now()), groups: true
    };
    let line = |id: &str, player: &str, text: &str| ChatLine { id: id.into(), player: player.into(), text: text.into(), at: now(), action: false, wisp: false, sent_as: None };
    let there = |proven: bool| Message::ServerChatLines {
        server_id: server.id.clone(),
        lines: if proven { vec![line("l1", "Theo", "who left the gate open"), line("l2", ".Mira_Moss", "not me, I'm on my phone")] } else { vec![] },
        player: proven.then(|| ".Wisp_Fox".into()), refused: (!proven).then(|| "Join the server once, and its chat shows here.".into()), quiet: None, proof: (!proven).then(|| "4821".into()),
    };
    let mut proven = false;
    while Instant::now() < until {
        let Ok(Some(event)) = tokio::time::timeout(Duration::from_secs(5), events.next()).await else { continue };
        let ClientNotification::Event { event, .. } = event else { continue };
        let Some(got) = social::unwrap(&keys, &event).filter(|got| got.from == you) else { continue };
        println!("got {:?}", got.message);
        match got.message {
            Message::Accept { .. } => {
                net.send(&you, &here()).await.unwrap();
                net.send(&you, &chat(None, "hey, are you on your phone?")).await.unwrap();
            }
            Message::Presence { hello: true, .. } => drop(net.send(&you, &here()).await),
            Message::ServerChatWatch { .. } => drop(net.send(&you, &there(proven)).await),
            Message::Chat { party_id: None, text, .. } if text.trim() == "in" => {
                proven = true;
                net.send(&you, &there(true)).await.unwrap();
            }
            Message::Chat { party_id: None, .. } => {
                net.send(&you, &chat(None, "got it. come to the group")).await.unwrap();
                net.send(&you, &Message::PartyInvite { party: groups[asked % groups.len()].clone() }).await.unwrap();
                asked += 1;
            }
            Message::Chat { party_id: Some(id), .. } => {
                net.send(&you, &Message::Typing { party_id: Some(id.clone()) }).await.unwrap();
                tokio::time::sleep(Duration::from_secs(3)).await;
                net.send(&you, &chat(Some(&id), "the lanterns look great tonight")).await.unwrap();
            }
            Message::PartyJoin { party_id, .. } => {
                let Some(party) = groups.iter_mut().find(|party| party.id == party_id) else { continue };
                if !party.has(&social::code_of(&you)) {
                    party.members.push(social::code_of(&you));
                }
                net.send(&you, &Message::PartyUpdate { party: party.clone() }).await.unwrap();
                net.send(&you, &chat(Some(&party_id), "welcome in")).await.unwrap();
            }
            _ => {}
        }
    }
    net.shutdown().await;
}

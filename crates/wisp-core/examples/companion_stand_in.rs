//! Two pretend computers for the phone apps, each with servers and a Friends account of its own:
//! for trying what only shows with several linked. Prints a code for each. Keeps itself in a
//! folder, so a phone stays linked. Nothing here is real, and no server runs.
//!   pnpm rust example companion_stand_in <folder>
//! While it runs, on stdin: `codes`, `off 2`, `on 2`, `say 2 <text>` (a friend writes there).
use std::{io::BufRead, path::PathBuf, sync::{Arc, Mutex}};

use serde_json::{Value, json};
use wisp_core::{companion::Desk, social::{self, ChatLog, ChatMessage, Friend, Profile, SocialData, SocialStore}};

struct Pretend {
    desk: Desk,
    servers: Mutex<Value>,
    data: Mutex<SocialData>,
    chat: Mutex<ChatLog>,
    /// Groups made while it runs.
    made: Mutex<Vec<Value>>,
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

fn server(id: &str, name: &str, state: &str, loader: &str, players: &[&str]) -> Value {
    json!({ "id": id, "name": name, "state": state, "loader": loader, "gameVersion": "26.3", "players": players, "maxPlayers": 10, "eula": true, "lastStarted": now(), "address": format!("{id}.example.net"), "roles": { "roles": [], "members": [] } })
}

/// What the nth friend is up to: status, availability and what they host.
fn doing(n: usize) -> (Value, &'static str, Value) {
    let on = json!({ "state": "online" });
    match n {
        0 => (json!({ "state": "playing", "world": "Lantern Pond", "label": "Lantern Pond" }), "online", json!([])),
        1 => (on, "online", json!([{ "id": "caves", "name": "Mossy Caves", "gameVersion": "26.3", "loader": "fabric", "online": true, "players": 2, "maxPlayers": 8 }])),
        2 => (on, "online", json!([])),
        3 => (on, "away", json!([])),
        _ => (json!({ "state": "offline" }), "online", json!([])),
    }
}

impl Pretend {
    fn me(&self) -> String {
        social::code_of(&self.data.lock().unwrap().keys().public_key())
    }

    /// What `get_social` gives, as far as the phone looks.
    fn view(&self) -> Value {
        let me = self.me();
        let (data, log) = (self.data.lock().unwrap(), self.chat.lock().unwrap());
        let friends: Vec<Value> = data.friends.iter().enumerate().map(|(n, friend)| {
            let mut view = serde_json::to_value(friend).unwrap();
            view["name"] = json!(friend.shown_name());
            let (status, availability, hosting) = doing(n);
            view["status"] = status;
            view["availability"] = json!(availability);
            view["hosting"] = hosting;
            view["unread"] = json!(log.unread(&format!("friend:{}", friend.code), &me));
            view
        }).collect();
        let conversations: Vec<Value> = log.conversations.keys().map(|one| json!({ "conversation": one, "unread": log.unread(one, &me), "last": log.messages(one).last() })).collect();
        // Only the one with many friends has a group and someone asking.
        let busy = data.friends.len() > 4;
        let member = |n: usize| json!({ "code": friends[n]["code"], "name": friends[n]["name"], "face": null, "status": friends[n]["status"], "me": false, "leader": false });
        let party = busy.then(|| json!({ "id": "crew", "name": "Nether crew", "created": now(), "members": [me, friends[0]["code"], friends[1]["code"], friends[2]["code"]], "leading": true, "leader": me, "membersShown": [json!({ "code": me, "name": data.profile.name, "face": null, "status": { "state": "online" }, "me": true, "leader": true }), member(0), member(1), member(2)] }));
        let party_chat = busy.then(|| json!({ "conversation": "party:crew", "unread": 1, "last": { "id": "p1", "from": friends[2]["code"], "text": "The hub is done, bring gold blocks", "at": now() - 8 * 60_000 } }));
        let mut groups = if busy {
            let group = |id: &str, name: &str, picture: Option<&str>, who: &[usize], leading: bool, said: &str, ago: i64, unread: u32| {
                let mut members = vec![json!({ "code": me, "name": data.profile.name, "face": null, "status": { "state": "online" }, "me": true, "leader": leading })];
                members.extend(who.iter().map(|n| member(*n)));
                if !leading {
                    members[1]["leader"] = json!(true);
                }
                let codes: Vec<Value> = members.iter().map(|one| one["code"].clone()).collect();
                json!({ "id": id, "name": name, "picture": picture, "open": true, "created": now() - ago, "leading": leading, "leader": if leading { json!(me) } else { codes[1].clone() }, "members": codes, "membersShown": members, "limit": 20, "nextLeader": friends[who[0]]["name"],
                    "chat": { "conversation": format!("party:{id}"), "unread": unread, "last": { "id": format!("{id}1"), "from": friends[who[0]]["code"], "text": said, "at": now() - ago } } })
            };
            json!([
                group("crew", "Nether crew", None, &[0, 1, 2], true, "The hub is done, bring gold blocks", 8 * 60_000, 1),
                group("sunday", "Sunday builders", Some("tea"), &[1, 3], false, "same time next week?", 26 * 3_600_000, 0),
            ])
        } else {
            json!([])
        };
        groups.as_array_mut().unwrap().extend(self.made.lock().unwrap().iter().cloned());
        let someone = |name: &str| json!({ "code": format!("npub-{name}"), "profile": { "name": name, "face": null }, "at": now() - 3 * 3_600_000, "note": null });
        let (incoming, outgoing) = if busy { (vec![someone("Hazel")], vec![someone("Thistle")]) } else { Default::default() };
        json!({ "enabled": true, "code": me, "friendCode": format!("PRETEND-{}", &me[..8]), "profile": data.profile, "availability": "online", "statusText": null, "friends": friends, "incoming": incoming, "outgoing": outgoing, "groups": groups, "party": party, "partyChat": party_chat, "invites": [], "serverInvites": [], "conversations": conversations })
    }

    /// Two servers' chats, and two friends' servers this one helps run: one whose host is off, and
    /// one whose host is on but doesn't answer.
    fn servers_of_friends(&self, chats: bool) -> Value {
        let data = self.data.lock().unwrap();
        if data.friends.len() <= 4 {
            return json!([]);
        }
        if chats {
            return json!([
                { "conversation": "server:own:pond", "kind": "own", "name": "Lantern Pond", "state": "running", "players": ["Willow", ".Bramble", "Moss"], "muted": false, "unread": 4, "canSend": true, "last": { "id": "s1", "from": "mc:Willow", "text": "who took my shulker box", "at": now() - 90_000 } },
                { "conversation": "server:friend:caves", "kind": "friend", "name": "Mossy Caves", "state": "stopped", "players": [], "muted": false, "unread": 0, "canSend": false, "last": { "id": "s2", "from": "mc:Moss", "text": "night all", "at": now() - 26 * 3_600_000 } },
            ]);
        }
        let helping = |n: usize, id: &str, name: &str| json!({ "host": data.friends[n].code, "hostName": data.friends[n].shown_name(), "serverId": id, "serverName": name, "role": "Admin", "powers": ["operator", "wisp-power", "wisp-console"], "since": 0 });
        json!([helping(6, "keep", "Juniper's Keep"), helping(1, "caves", "Mossy Caves")])
    }

    fn answer(&self, method: &str, params: &Value) -> Result<Value, String> {
        let conversation = params["conversation"].as_str().unwrap_or_default();
        Ok(match method {
            "get_hosted_servers" => self.servers.lock().unwrap().clone(),
            "get_moderated_servers" => self.servers_of_friends(false),
            "get_server_chats" => self.servers_of_friends(true),
            "get_notifications" => json!({ "items": [{ "id": self.me(), "at": now() - 60_000, "read": false, "category": "servers", "title": format!("{} backed up its worlds", self.data.lock().unwrap().profile.name), "body": null }] }),
            "get_social" => self.view(),
            "companion_friends" => {
                // Always the friends first: two phones asking at once would wait for each other.
                let data = self.data.lock().unwrap().clone();
                let log = self.chat.lock().unwrap();
                let chats: Vec<Value> = log.conversations.iter().map(|(one, messages)| json!({ "conversation": one, "read": log.read.get(one).copied().unwrap_or(0), "messages": messages })).collect();
                json!({ "enabled": true, "data": data, "chats": chats })
            }
            "companion_read" => {
                println!("{} hears a chat was read", self.data.lock().unwrap().profile.name);
                self.chat.lock().unwrap().mark_read(conversation, now());
                self.desk.happened("social", Value::Null);
                Value::Null
            }
            "companion_said" => {
                let message: ChatMessage = serde_json::from_value(params["message"].clone()).map_err(|error| error.to_string())?;
                println!("{} hears it was said: {}", self.data.lock().unwrap().profile.name, message.text);
                self.chat.lock().unwrap().add(conversation, message);
                Value::Null
            }
            "companion_seen" => Value::Null,
            "create_party" => {
                let me = self.me();
                let mut made = self.made.lock().unwrap();
                let id = format!("made{}", made.len());
                made.push(json!({ "id": id, "name": params["name"], "picture": null, "open": true, "created": now(), "leading": true, "leader": me, "members": [me], "membersShown": [{ "code": me, "name": "Ash", "face": null, "status": { "state": "online" }, "me": true, "leader": true }], "limit": 20, "nextLeader": null, "chat": { "conversation": format!("party:{id}"), "unread": 0, "last": null } }));
                Value::Null
            }
            "edit_party" => {
                if let Some(one) = self.made.lock().unwrap().iter_mut().find(|one| one["id"] == params["partyId"]) {
                    for what in ["name", "picture", "open"] {
                        one[what] = params[what].clone();
                    }
                }
                Value::Null
            }
            "leave_party" => {
                self.made.lock().unwrap().retain(|one| one["id"] != params["partyId"]);
                Value::Null
            }
            "invite_to_party" | "put_out_of_party" => {
                println!("{method} {}", params["partyId"]);
                Value::Null
            }
            "invite_to_server" => {
                let (code, data) = (params["code"].as_str().unwrap_or_default(), self.data.lock().unwrap());
                let friend = data.friends.iter().find(|friend| friend.code == code).ok_or("You aren't friends with them.")?;
                println!("{} invites {}", data.profile.name, friend.shown_name());
                Value::Null
            }
            "start_hosted_server" | "stop_hosted_server" => {
                let mut servers = self.servers.lock().unwrap();
                let one = servers.as_array_mut().unwrap().iter_mut().find(|server| server["id"] == params["id"]).ok_or("No such server")?;
                one["state"] = json!(if method.starts_with("start") { "running" } else { "stopped" });
                one.clone()
            }
            other => return Err(format!("This pretend computer can't do {other}.")),
        })
    }

    fn said(&self, text: &str) {
        let friend = self.data.lock().unwrap().friends[0].code.clone();
        self.chat.lock().unwrap().add(&format!("friend:{friend}"), ChatMessage::new(format!("said-{}", now()), &friend, text, now()));
        self.desk.happened("chat", json!(format!("friend:{friend}")));
    }
}

async fn pretend(dir: PathBuf, name: &str, player: &str, friends: &[&str], servers: Value) -> Arc<Pretend> {
    std::fs::create_dir_all(&dir).unwrap();
    let store = SocialStore::new(dir.join("social"));
    let mut data = store.load();
    if data.friends.is_empty() {
        data.enabled = true;
        data.keys();
        data.profile.name = player.into();
        // Friends with keys of nobody.
        for (n, friend) in friends.iter().enumerate() {
            let code = social::code_of(&SocialData::default().keys().public_key());
            let mut friend = Friend::new(&code, Profile { name: (*friend).into(), ..Profile::default() }, now(), Some(now() - n as i64 * 7 * 3_600_000));
            friend.favorite = friends.len() > 4 && (n == 2 || n == 5);
            data.friends.push(friend);
        }
        store.save(&data).unwrap();
    }
    let desk = Desk::new(&dir, name).unwrap();
    let one = Arc::new(Pretend { desk: desk.clone(), servers: Mutex::new(servers), data: Mutex::new(data), chat: Mutex::new(ChatLog::default()), made: Mutex::default() });
    one.said(&format!("Hi {player}, you on later?"));
    // Older chats with a few others, read already.
    let others: Vec<String> = one.data.lock().unwrap().friends.iter().skip(1).take(7).map(|friend| friend.code.clone()).collect();
    if others.len() > 4 {
        let mut chat = one.chat.lock().unwrap();
        for (n, code) in others.iter().enumerate() {
            let at = now() - (n as i64 + 1) * 5 * 3_600_000;
            let text = ["gg", "Can you send me the seed?", "I found a mansion near spawn, the big one behind the second hill", "ok", "Tomorrow then", "lol", "Thanks for the diamonds"][n];
            chat.add(&format!("friend:{code}"), ChatMessage::new(format!("old-{n}"), code, text, at));
            chat.mark_read(&format!("friend:{code}"), at);
        }
    }
    let answering = one.clone();
    desk.answer_with(Arc::new(move |_, method, params| {
        let answer = answering.answer(&method, &params);
        Box::pin(async move {
            if method == "moderate_server" {
                tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                return Err("Moss's Wisp isn't answering. Their computer may be asleep, or Wisp closed there.".into());
            }
            answer
        })
    }), Arc::new(|| {}));
    desk.start().await.expect("the relays");
    one
}

#[tokio::main]
async fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("a folder"));
    let all = [
        pretend(dir.join("one"), "MacBook Pro", "Ash", &["Willow", "Moss", "Fern", "Rowan", "Clover", "Basil", "Juniper", "Aster", "Nettle", "Yarrow", "Sorrel", "Linden", "Bryony"], json!([server("pond", "Lantern Pond", "running", "fabric", &["Willow"]), server("creative", "Creative Flats", "stopped", "vanilla", &[])])).await,
        pretend(dir.join("two"), "Gaming PC", "Birch", &["Fern", "Rowan"], json!([server("keep", "Stonekeep", "stopped", "paper", &[]), server("mods", "The Big Modpack", "stopped", "neoforge", &[]), server("event", "Friday Games", "stopped", "vanilla", &[])])).await,
    ];
    for one in &all {
        println!("code {}", one.desk.new_code().await.unwrap().link);
    }
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let mut words = line.splitn(3, ' ');
        let (what, which, rest) = (words.next().unwrap_or_default(), words.next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(1), words.next().unwrap_or("Hello"));
        let one = &all[which.clamp(1, all.len()) - 1];
        match what {
            "codes" => println!("code {}", one.desk.new_code().await.unwrap().link),
            "off" => one.desk.stop().await,
            "on" => drop(one.desk.start().await),
            "say" => one.said(rest),
            _ => println!("codes [n], off n, on n, say n text"),
        }
    }
}

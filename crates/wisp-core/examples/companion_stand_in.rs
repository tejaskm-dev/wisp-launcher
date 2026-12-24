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
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

fn server(id: &str, name: &str, state: &str, loader: &str, players: &[&str]) -> Value {
    json!({ "id": id, "name": name, "state": state, "loader": loader, "gameVersion": "26.3", "players": players, "maxPlayers": 10, "eula": true, "lastStarted": now(), "address": format!("{id}.example.net"), "roles": { "roles": [], "members": [] } })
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
            view["status"] = json!({ "state": if n == 0 { "online" } else { "offline" } });
            view["availability"] = json!("online");
            view["hosting"] = json!([]);
            view
        }).collect();
        let conversations: Vec<Value> = log.conversations.keys().map(|one| json!({ "conversation": one, "unread": log.unread(one, &me), "last": log.messages(one).last() })).collect();
        json!({ "enabled": true, "code": me, "friendCode": format!("PRETEND-{}", &me[..8]), "profile": data.profile, "availability": "online", "statusText": null, "friends": friends, "incoming": [], "outgoing": [], "party": null, "partyChat": null, "invites": [], "serverInvites": [], "conversations": conversations })
    }

    fn answer(&self, method: &str, params: &Value) -> Result<Value, String> {
        let conversation = params["conversation"].as_str().unwrap_or_default();
        Ok(match method {
            "get_hosted_servers" => self.servers.lock().unwrap().clone(),
            "get_moderated_servers" | "get_server_chats" => json!([]),
            "get_notifications" => json!({ "items": [{ "id": self.me(), "at": now() - 60_000, "read": false, "category": "servers", "title": format!("{} backed up its worlds", self.data.lock().unwrap().profile.name), "body": null }] }),
            "get_social" => self.view(),
            "companion_friends" => {
                let log = self.chat.lock().unwrap();
                let chats: Vec<Value> = log.conversations.iter().map(|(one, messages)| json!({ "conversation": one, "read": log.read.get(one).copied().unwrap_or(0), "messages": messages })).collect();
                json!({ "enabled": true, "data": *self.data.lock().unwrap(), "chats": chats })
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
        for friend in friends {
            let code = social::code_of(&SocialData::default().keys().public_key());
            data.friends.push(Friend::new(&code, Profile { name: (*friend).into(), ..Profile::default() }, now(), None));
        }
        store.save(&data).unwrap();
    }
    let desk = Desk::new(&dir, name).unwrap();
    let one = Arc::new(Pretend { desk: desk.clone(), servers: Mutex::new(servers), data: Mutex::new(data), chat: Mutex::new(ChatLog::default()) });
    one.said(&format!("Hi {player}, you on later?"));
    let answering = one.clone();
    desk.answer_with(Arc::new(move |_, method, params| {
        let answer = answering.answer(&method, &params);
        Box::pin(async move { answer })
    }), Arc::new(|| {}));
    desk.start().await.expect("the relays");
    one
}

#[tokio::main]
async fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("a folder"));
    let all = [
        pretend(dir.join("one"), "MacBook Pro", "Ash", &["Willow", "Moss"], json!([server("pond", "Lantern Pond", "running", "fabric", &["Willow"]), server("creative", "Creative Flats", "stopped", "vanilla", &[])])).await,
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

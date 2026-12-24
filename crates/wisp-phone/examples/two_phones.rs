//! Two phones without a computer, over the real relays: they make accounts, find each other, become
//! friends, chat, make a group, and go again. Says what went wrong, if anything did.
//!   pnpm rust example two_phones <empty folder>
use std::{sync::Arc, time::{Duration, Instant}};
use serde_json::{Value, json};
use wisp_phone::Engine;

async fn call(engine: &Engine, method: &str, params: Value) -> Value {
    match engine.clone().call(method.into(), params.clone()).await {
        Ok(value) => value,
        Err(why) => panic!("{method} {params}: {why}"),
    }
}

async fn friend(engine: &Engine, method: &str, params: Value) -> Value {
    call(engine, "friend", json!({ "method": method, "params": params })).await
}

async fn until(what: &str, engine: &Engine, is: impl Fn(&Value) -> bool) -> Value {
    let started = Instant::now();
    loop {
        let view = call(engine, "friends", json!({})).await;
        if is(&view) {
            println!("ok  {what} ({:.1} s)", started.elapsed().as_secs_f32());
            return view;
        }
        assert!(started.elapsed() < Duration::from_secs(30), "{what} never happened: {view}");
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}

#[tokio::main]
async fn main() {
    let root = std::path::PathBuf::from(std::env::args().nth(1).expect("a folder"));
    let open = |name: &str| {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        Engine::new(&dir.to_string_lossy(), name, "test", None, Arc::new(|_| {})).unwrap()
    };
    let (one, two) = (open("one"), open("two"));
    let begun = Instant::now();
    let number = std::process::id();
    for (engine, name) in [(&one, "Wisp Fox"), (&two, "Wisp Bee")] {
        call(engine, "wake", json!({})).await;
        assert_eq!(call(engine, "accounts", json!({})).await, json!([]));
        let made = call(engine, "make_account", json!({ "name": format!("{name}{number}"), "face": null })).await;
        assert!(made["accounts"][0]["own"] == true && made["accounts"][0]["now"] == true && made["friends"]["enabled"] == true, "{made}");
    }
    let bee = call(&two, "friends", json!({})).await;
    // Its cards need a moment to be up.
    let started = Instant::now();
    let found = loop {
        let found = friend(&one, "find_friends_by_name", json!({ "name": format!(".wisp_bee{number}") })).await;
        if found[0]["key"] == bee["code"] {
            break found;
        }
        assert!(started.elapsed() < Duration::from_secs(30), "never found by gamertag: {found}");
        tokio::time::sleep(Duration::from_millis(400)).await;
    };
    println!("ok  found by gamertag ({:.1} s after opening both apps, {:.1} s of looking): {} {}", begun.elapsed().as_secs_f32(), started.elapsed().as_secs_f32(), found[0]["name"], found[0]["friendCode"]);
    assert_eq!(friend(&one, "look_up_friend", json!({ "code": bee["friendCode"] })).await["key"], bee["code"]);
    friend(&one, "add_friend", json!({ "code": bee["friendCode"], "note": "From the server" })).await;
    let asked = until("the request arrives", &two, |view| view["incoming"][0]["note"] == "From the server").await;
    let fox = asked["incoming"][0]["code"].clone();
    friend(&two, "accept_friend", json!({ "code": fox })).await;
    until("both are friends, and one sees two on", &one, |view| view["friends"][0]["status"]["state"] == "online").await;
    until("two sees one on", &two, |view| view["friends"][0]["status"]["state"] == "online").await;

    let (to_bee, to_fox) = (format!("friend:{}", bee["code"].as_str().unwrap()), format!("friend:{}", fox.as_str().unwrap()));
    call(&one, "say", json!({ "conversation": to_bee, "text": "hi from a phone" })).await;
    until("the message arrives, unread", &two, |view| view["friends"][0]["unread"] == 1 && view["conversations"][0]["last"]["text"] == "hi from a phone").await;
    call(&two, "chat", json!({ "conversation": to_fox })).await;
    until("one sees it was read", &one, |view| view["conversations"][0]["last"]["readBy"].as_array().is_some_and(|read| !read.is_empty())).await;

    friend(&one, "create_party", json!({ "name": "Phones" })).await;
    friend(&one, "invite_to_party", json!({ "code": bee["code"] })).await;
    let invited = until("the invite arrives", &two, |view| view["invites"][0]["party"]["name"] == "Phones").await;
    friend(&two, "join_party", json!({ "partyId": invited["invites"][0]["party"]["id"] })).await;
    until("both are in the group", &two, |view| view["groups"][0]["members"].as_array().is_some_and(|members| members.len() == 2)).await;
    let first = until("its leader sees that too", &one, |view| view["groups"][0]["members"].as_array().is_some_and(|members| members.len() == 2)).await["groups"][0]["id"].clone();
    call(&two, "say", json!({ "conversation": format!("party:{}", first.as_str().unwrap()), "text": "in" })).await;
    until("the group chat works", &one, |view| view["groups"][0]["chat"]["last"]["text"] == "in").await;
    friend(&two, "create_party", json!({ "name": "Second" })).await;
    let second = until("a second one, and the first is still there", &two, |view| view["groups"].as_array().is_some_and(|groups| groups.len() == 2)).await["groups"][1]["id"].clone();
    friend(&two, "invite_to_party", json!({ "code": fox, "partyId": second })).await;
    until("its invite arrives", &one, |view| view["invites"][0]["party"]["name"] == "Second").await;
    friend(&one, "join_party", json!({ "partyId": second })).await;
    until("one is in both", &one, |view| view["groups"].as_array().is_some_and(|groups| groups.len() == 2)).await;
    until("and two sees it", &two, |view| view["groups"][1]["members"].as_array().is_some_and(|members| members.len() == 2)).await;
    friend(&two, "edit_party", json!({ "partyId": second, "name": "Second home", "picture": "tea", "open": false })).await;
    until("its new name and picture arrive", &one, |view| view["groups"][1]["name"] == "Second home" && view["groups"][1]["picture"] == "tea" && view["groups"][1]["chat"]["last"]["kind"]["type"] == "notice").await;
    friend(&one, "leave_party", json!({ "partyId": first })).await;
    until("a group outlives its leader", &two, |view| view["groups"][0]["leading"] == true && view["groups"][0]["members"].as_array().is_some_and(|members| members.len() == 1)).await;
    friend(&two, "put_out_of_party", json!({ "partyId": second, "code": fox })).await;
    until("who's taken out is out", &one, |view| view["groups"] == json!([])).await;

    friend(&two, "set_availability", json!({ "availability": "invisible" })).await;
    until("someone invisible looks offline", &one, |view| view["friends"][0]["status"]["state"] == "offline").await;
    friend(&two, "set_availability", json!({ "availability": "online" })).await;
    until("and is back", &one, |view| view["friends"][0]["status"]["state"] == "online").await;
    let slept = Instant::now();
    call(&two, "sleep", json!({})).await;
    println!("    leaving the screen took {:.1} s", slept.elapsed().as_secs_f32());
    until("who closes the app goes offline", &one, |view| view["friends"][0]["status"]["state"] == "offline").await;
    call(&two, "wake", json!({})).await;
    until("and is on again when it opens", &one, |view| view["friends"][0]["status"]["state"] == "online").await;

    let left = call(&two, "forget_account", json!({})).await;
    assert_eq!(left, json!([]));
    until("who forgets their account is gone, and so is the group", &one, |view| view["friends"] == json!([])).await;
    let found = friend(&one, "find_friends_by_name", json!({ "name": format!("Wisp Bee{number}") })).await;
    println!("{}  nobody finds them any more", if found == json!([]) { "ok" } else { "NOT" });
    call(&one, "forget_account", json!({})).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!root.join("two/accounts/phone").exists() && !root.join("one/accounts/phone").exists());
    println!("ok  nothing is left on either phone");
}

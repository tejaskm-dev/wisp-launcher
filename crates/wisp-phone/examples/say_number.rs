//! A friend who only has a phone, against a real host's Wisp: gets the number to say in the game, writes it
//! to a file for whoever plays there, and then reads and writes the server's chat.
//!   pnpm rust example say_number <empty folder> <the host's friend code> <file for the number>
use std::{sync::Arc, time::{Duration, Instant}};
use serde_json::{Value, json};
use wisp_phone::Engine;

async fn call(engine: &Engine, method: &str, params: Value) -> Value {
    match engine.clone().call(method.into(), params.clone()).await {
        Ok(value) => value,
        Err(why) => panic!("{method} {params}: {why}"),
    }
}

async fn until(what: &str, engine: &Engine, is: impl Fn(&Value) -> bool) -> Value {
    let started = Instant::now();
    let mut told = String::new();
    loop {
        let view = call(engine, "friends", json!({})).await;
        let friend = &view["friends"][0];
        let chat = &view["serverChats"][0];
        let now = format!("{} hosting {} (online {}), chat {} as {}", friend["status"]["state"], friend["hosting"][0]["name"], friend["hosting"][0]["online"], chat["state"], chat["player"]);
        if now != told {
            println!("    {:.1} s: {now}", started.elapsed().as_secs_f32());
            told = now;
        }
        if is(&view) {
            println!("ok  {what} ({:.1} s)", started.elapsed().as_secs_f32());
            return view;
        }
        assert!(started.elapsed() < Duration::from_secs(75), "{what} never happened: {}", view["serverChats"]);
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, host, file) = (&args[0], &args[1], &args[2]);
    std::fs::create_dir_all(dir).unwrap();
    let engine = Engine::new(dir, "phone", "test", None, Arc::new(|_| {})).unwrap();
    call(&engine, "wake", json!({})).await;
    call(&engine, "make_account", json!({ "name": format!("Wisp Fox{}", std::process::id()), "face": null })).await;
    // The host's code needs a moment to be up.
    let started = Instant::now();
    while let Err(why) = engine.clone().call("friend".into(), json!({ "method": "add_friend", "params": { "code": host } })).await {
        assert!(started.elapsed() < Duration::from_secs(30), "never found the host: {why}");
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    until("friends with the host", &engine, |view| view["friends"].as_array().is_some_and(|friends| !friends.is_empty())).await;
    let view = until("a number to say", &engine, |view| view["serverChats"][0]["proof"].is_string()).await;
    let chat = &view["serverChats"][0];
    assert_eq!(chat["canSend"], false);
    std::fs::write(file, chat["proof"].as_str().unwrap()).unwrap();
    let conversation = chat["conversation"].clone();
    until("said in the game, and the chat opens", &engine, |view| view["serverChats"][0]["canSend"] == true).await;
    call(&engine, "say", json!({ "conversation": conversation, "text": "hello from the app" })).await;
    until("what the app says comes back from the game", &engine, |view| view["serverChats"][0]["last"]["text"] == "hello from the app").await;
    until("and the player's answer in the game shows in the app", &engine, |view| view["serverChats"][0]["last"]["text"] == "heard you").await;
    println!("{}", call(&engine, "chat", json!({ "conversation": conversation })).await);
    call(&engine, "forget_account", json!({})).await;
}

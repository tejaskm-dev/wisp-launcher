//! The phone link over the real relays: run by hand (`cargo test -p wisp-core --test
//! companion_relays -- --ignored --nocapture`).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use wisp_core::companion::{Desk, Phone, Way};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "talks to public relays"]
async fn links_and_asks_over_the_relays() {
    let base = std::env::temp_dir().join(format!("wisp-companion-{}", std::process::id()));
    let (desk_dir, phone_dir) = (base.join("desk"), base.join("phone"));
    std::fs::create_dir_all(&desk_dir).unwrap();
    std::fs::create_dir_all(&phone_dir).unwrap();
    let desk = Desk::new(&desk_dir, "Test computer").unwrap();
    desk.answer_with(
        Arc::new(|_, method, params| Box::pin(async move { Ok(json!({ "method": method, "params": params, "filler": "x".repeat(90_000) })) })),
        Arc::new(|| {}),
    );
    desk.start().await.unwrap();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let hearing = heard.clone();
    let phone = Phone::new(&phone_dir, "Test phone", "iPhone", move |_, happened| hearing.lock().unwrap().push(happened.name)).unwrap();
    // A code that was replaced is turned down, and that "no" stays on the relays. Opened again,
    // the phone mustn't take it for the answer to the new code.
    let old = desk.new_code().await.unwrap();
    let code = desk.new_code().await.unwrap();
    assert!(phone.link(&old.link).await.is_err());
    drop(phone);
    let hearing = heard.clone();
    let phone = Phone::new(&phone_dir, "Test phone", "iPhone", move |_, happened| hearing.lock().unwrap().push(happened.name)).unwrap();
    let at = Instant::now();
    let computer = phone.link(&code.link).await.unwrap();
    println!("linked in {:?}, way {:?}", at.elapsed(), phone.way(&computer.id));
    for n in 0..4 {
        let at = Instant::now();
        let answer = phone.call(&computer.id, "hello", json!({ "n": n })).await.unwrap();
        assert_eq!(answer["params"]["n"], n);
        println!("asked in {:?}, way {:?}", at.elapsed(), phone.way(&computer.id));
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    desk.happened("hosting", json!({ "kind": "changed" }));
    tokio::time::sleep(Duration::from_secs(5)).await;
    println!("heard {:?}", heard.lock().unwrap());
    // Asleep and awake again: it finds its way back.
    phone.sleep().await;
    assert!(matches!(phone.way(&computer.id), Way::Off));
    let at = Instant::now();
    phone.wake();
    phone.call(&computer.id, "again", json!({})).await.unwrap();
    println!("back in {:?}, way {:?}", at.elapsed(), phone.way(&computer.id));
    desk.unlink(&desk.phones()[0].device.id).await;
    desk.stop().await;
    let _ = std::fs::remove_dir_all(base);
}

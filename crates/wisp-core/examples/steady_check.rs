//! Fetches a file over and over on new connections, to see what waits: `steady_check <url> <times>`.
//! With "plain" after that, the way updates used to be fetched.
use std::time::{Duration, Instant};
use wisp_core::steady::{Going, Patience, fetch};

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let url = args.next().expect("an address");
    let times: u32 = args.next().and_then(|times| times.parse().ok()).unwrap_or(5);
    let plain = args.next().is_some();
    for _ in 0..times {
        let began = Instant::now();
        let (mut first, mut connections) = (None, 0);
        if plain {
            let client = reqwest::Client::new();
            let answer = tokio::time::timeout(Duration::from_secs(20), client.get(&url).send()).await;
            println!("plain: first answer after {:.2} s, {}", began.elapsed().as_secs_f32(), if answer.is_ok_and(|answer| answer.is_ok()) { "ok" } else { "still waiting" });
            continue;
        }
        let file = fetch(&url, Patience::default(), &mut |going| match going {
            Going::Connecting { .. } => connections += 1,
            Going::Got { .. } => first = first.or(Some(began.elapsed())),
        })
        .await;
        println!("steady: first bytes after {:.2} s, done in {:.2} s, {connections} connection(s), {:?} bytes", first.unwrap_or_default().as_secs_f32(), began.elapsed().as_secs_f32(), file.map(|file| file.len()));
    }
}

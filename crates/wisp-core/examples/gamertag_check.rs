//! Looks gamertags up the way Wisp does before putting a phone player on a list:
//!   pnpm rust example gamertag_check "Tim203" "Some Name"
use wisp_core::hosting::gamertags;

#[tokio::main]
async fn main() {
    let client = wisp_core::download_client().expect("client");
    for tag in std::env::args().skip(1) {
        let started = std::time::Instant::now();
        let found = gamertags::find(&client, &tag).await;
        println!("{tag}: {found:?} ({:.1} s)", started.elapsed().as_secs_f32());
    }
}

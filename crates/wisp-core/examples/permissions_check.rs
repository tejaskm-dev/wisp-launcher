//! Checks the LuckPerms and Vanilla Permissions in a Fabric or Quilt server's folder against each
//! other, and puts in two that work together, as Wisp does when a role first needs them and before
//! each start. It writes into the folder it's given: point it at a copy of a server (servers/<id>
//! in Wisp's data folder), never the real one.
//!
//!   cargo run -p wisp-core --example permissions_check -- <copy of a server's folder> [Minecraft version]

use std::time::Instant;

use wisp_core::hosting::{HostedServer, permissions};

#[tokio::main]
async fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("a server's folder"));
    let mut server: HostedServer = serde_json::from_slice(&std::fs::read(dir.join("wisp-server.json")).expect("wisp-server.json")).expect("a server's settings");
    if let Some(version) = std::env::args().nth(2) {
        server.game_version = version;
    }
    let jars = || {
        let names = std::fs::read_dir(dir.join("mods")).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned());
        names.filter(|name| name.to_lowercase().contains("perm")).collect::<Vec<_>>()
    };
    println!("{} ({} {})", server.name, server.loader.display_name(), server.game_version);
    println!("before: {:?}, work together: {}, clash: {}", jars(), permissions::both_work(&dir), permissions::both_clash(&dir));
    let began = Instant::now();
    let got = permissions::get(&wisp_core::download_client().expect("client"), &server, &dir).await;
    println!("{got:?} in {:.1?}", began.elapsed());
    println!("after: {:?}, work together: {}, clash: {}", jars(), permissions::both_work(&dir), permissions::both_clash(&dir));
}

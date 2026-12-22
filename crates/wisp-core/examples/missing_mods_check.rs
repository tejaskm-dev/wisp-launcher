//! Fetches the mods a modded server's mods need and don't have, as Wisp does before each start,
//! and says what was missing before and after. It writes into the folder it's given: point it at
//! a copy of a server (servers/<id> in Wisp's data folder), never the real one.
//!
//!   cargo run -p wisp-core --example missing_mods_check -- <copy of a server's folder> [mod to add...]

use std::path::Path;
use std::time::Instant;

use wisp_core::doctor;
use wisp_core::hosting::{HostedServer, content};

fn jars(dir: &Path) -> Vec<String> {
    let mut jars: Vec<String> = std::fs::read_dir(dir.join("mods")).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    jars.sort();
    jars
}

#[tokio::main]
async fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("a server's folder"));
    let server: HostedServer = serde_json::from_slice(&std::fs::read(dir.join("wisp-server.json")).expect("wisp-server.json")).expect("a server's settings");
    let missing = || doctor::missing_on_server(&dir, server.loader, &server.game_version, server.loader_version.as_deref());
    let (client, downloads) = (wisp_core::http_client().expect("client"), wisp_core::download_client().expect("client"));

    println!("{} ({} {})", server.name, server.loader.display_name(), server.game_version);
    println!("mods: {:#?}", jars(&dir));
    println!("missing: {:?}", missing());
    for wanted in missing() {
        let began = Instant::now();
        match doctor::project_providing(&client, server.loader, &server.game_version, &wanted).await {
            Ok(Some(project)) => match content::install(&downloads, &server, &dir, &project).await {
                Ok(added) => println!("  {wanted}: project {project}, added {added:?} ({:.1?})", began.elapsed()),
                Err(problem) => println!("  {wanted}: project {project}, but {problem}"),
            },
            Ok(None) => println!("  {wanted}: nothing on Modrinth answers to it ({:.1?})", began.elapsed()),
            Err(doctor::Unreachable) => println!("  {wanted}: couldn't ask Modrinth"),
        }
    }
    for slug in std::env::args().skip(2) {
        println!("  adding {slug}: {:?}", content::install(&downloads, &server, &dir, &slug).await);
    }
    println!("mods: {:#?}", jars(&dir));
    println!("still missing: {:?}", missing());
}

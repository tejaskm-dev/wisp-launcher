//! What Wisp makes of a modpack's mods for a server: `game_only_check <modrinth.index.json>`.
use std::collections::{BTreeSet, HashMap};
use wisp_core::modrinth;

#[tokio::main]
async fn main() {
    let index: serde_json::Value = serde_json::from_slice(&std::fs::read(std::env::args().nth(1).expect("the index")).unwrap()).unwrap();
    let files: HashMap<String, String> =
        index["files"].as_array().unwrap().iter().map(|file| (file["hashes"]["sha1"].as_str().unwrap().to_string(), file["path"].as_str().unwrap().to_string())).collect();
    let client = wisp_core::http_client().unwrap();
    let hashes: Vec<String> = files.keys().cloned().collect();
    let versions = modrinth::versions_by_hashes(&client, &hashes).await;
    let versions = match versions {
        Ok(versions) => versions,
        Err(error) => return println!("the files: {error:?}"),
    };
    println!("{} files, {} known", hashes.len(), versions.len());
    let ids: Vec<String> = versions.values().map(|version| version.project_id.clone()).collect::<BTreeSet<_>>().into_iter().collect();
    match modrinth::projects(&client, &ids).await {
        Ok(projects) => println!("{} asked, {} answered, {} game-only", ids.len(), projects.len(), projects.iter().filter(|project| project.server_side == "unsupported").count()),
        Err(error) => println!("the projects: {error:?}"),
    }
}

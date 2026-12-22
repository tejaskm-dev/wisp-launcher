//! Looks for Mojang's fixes in a copy of a data folder: `refresh_check <folder>`. Never point it at
//! the real one.
use wisp_core::launch::{GameFiles, installed_runtimes, refresh};

#[tokio::main]
async fn main() {
    let root = std::path::PathBuf::from(std::env::args().nth(1).expect("a copy of a data folder"));
    let client = wisp_core::download_client().unwrap();
    for look in ["first", "second"] {
        let began = std::time::Instant::now();
        let found = refresh(&client, &GameFiles::new(&root), 10, &|| true).await;
        println!("{look} look: {found:?} in {:.1} s", began.elapsed().as_secs_f32());
    }
    for java in installed_runtimes(&root.join("runtimes")) {
        println!("{} {} {}", java.component, java.platform, java.version);
    }
}

//! Says what playit.gg has on this computer's account, for when an address doesn't come. It only
//! asks, and never prints the link's key or a tunnel's token.
//!
//!   cargo run -p wisp-core --features playit --example playit_account -- [data folder]

#[tokio::main]
async fn main() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let data = std::env::args().nth(1).map(std::path::PathBuf::from);
    let data = data.unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Application Support/app.wisp.launcher"));
    let Ok(secret) = std::fs::read_to_string(data.join("playit").join("agent-secret")) else {
        eprintln!("No playit link in {}.", data.display());
        std::process::exit(2);
    };
    match wisp_core::playit::agent_id(secret.trim()).await {
        Ok(agent) => println!("This computer is agent {agent} ({}).", wisp_core::playit::agent_name(&agent)),
        Err(error) => println!("{error}"),
    }
    match wisp_core::playit::account(secret.trim()).await {
        Ok(account) => {
            println!("{} of {} addresses used.", account.used, account.allowed);
            for tunnel in account.tunnels {
                println!("  {:?} {:?} at {:?}, on {:?}", tunnel.name, tunnel.kind, tunnel.address, tunnel.agent_name);
            }
        }
        Err(error) => println!("{error}"),
    }
}

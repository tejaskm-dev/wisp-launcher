//! Checks Wisp's door through a real playit.gg tunnel, without Minecraft: a stand-in server sits
//! behind Wisp's real door on the tunnel's port, playit's agent carries the tunnel (with this
//! computer's own playit link, read from Wisp's data folder and never printed), and then, from
//! outside through the public address, everything a joining Wisp and a joining game do:
//!
//! - the server list ping (does Wisp's mark get back?),
//! - a game's login (does it reach the server, and with which address in its handshake?),
//! - the knock (does Wisp's own connection get through?), the mod list, handing in a skin, and the
//!   skin server, each timed.
//!
//! Run it only while Wisp is closed (two agents on one link fight over the tunnels):
//!
//!   cargo run -p wisp-core --features playit --example playit_door_check -- [data folder] [address]

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use wisp_core::servers::{ServerAddress, resolve};
use wisp_core::tunnel::door::Door;
use wisp_core::tunnel::{self, Ask, Keys, Service, Upload};

#[tokio::main]
async fn main() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let data = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| dirs_home().join("Library/Application Support/app.wisp.launcher"));
    let wanted = std::env::args().nth(2);
    let Ok(secret) = std::fs::read_to_string(data.join("playit").join("agent-secret")) else {
        eprintln!("No playit link in {} (link playit in Wisp first).", data.display());
        std::process::exit(2);
    };
    let secret = secret.trim().to_string();

    let tunnels = match wisp_core::playit::tunnels(&secret).await {
        Ok(tunnels) => tunnels,
        Err(error) => {
            // playit's own words (the error never carries the secret).
            let raw = playit_api_client::PlayitApi::create("https://api.playit.gg".into(), Some(secret.clone())).v1_agents_rundata().await.err().map(|error| format!("{error:?}"));
            eprintln!("playit turned the link down: {error}\n  playit said: {}", raw.unwrap_or_else(|| "nothing wrong the second time".into()));
            std::process::exit(1);
        }
    };
    for tunnel in &tunnels {
        println!("tunnel: {} -> 127.0.0.1:{}{}", tunnel.address, tunnel.local_port, tunnel.off_because.as_deref().map(|why| format!(" (off: {why})")).unwrap_or_default());
    }
    let Some(tunnel) = tunnels.iter().find(|tunnel| wanted.as_deref().is_none_or(|wanted| tunnel.address.eq_ignore_ascii_case(wanted)) && tunnel.off_because.is_none()) else {
        eprintln!("No tunnel to check.");
        std::process::exit(2);
    };
    let address = tunnel.address.clone();
    let parsed = ServerAddress::parse(&address).expect("address");
    let (target, port) = resolve(&parsed).await;
    println!("\nchecking {address} (SRV -> {target}:{port}), door on 127.0.0.1:{}", tunnel.local_port);

    // What reaches the stand-in server, in order.
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let server = stand_in_server(seen.clone()).await;
    let skins = stand_in_skin_server().await;

    let keys = Keys::new().expect("keys");
    let service = Arc::new(Service::default());
    *service.target.write().unwrap() = Some(server);
    *service.manifest.write().unwrap() = br#"{"check":"wisp door"}"#.to_vec();
    *service.skins.write().unwrap() = Some(skins);
    *service.skin_key.write().unwrap() = Some("Q0hFQ0s=".into());
    *service.on_ask.write().unwrap() = Some(Arc::new(|_| true));
    let handed: Arc<Mutex<Option<Upload>>> = Arc::default();
    {
        let handed = handed.clone();
        *service.on_player.write().unwrap() = Some(Arc::new(move |upload| *handed.lock().unwrap() = Some(upload)));
    }
    let door = match Door::open(tunnel.local_port, server, &keys, service.clone()).await {
        Ok(door) => door,
        Err(error) => {
            eprintln!("Couldn't open the door on {} ({error}): is Wisp or a server running?", tunnel.local_port);
            std::process::exit(2);
        }
    };

    let started = Instant::now();
    // What the agent says (connected, dropped, tunnels off) goes to the terminal.
    let notes: wisp_core::playit::Notes = std::sync::Arc::new(|note| eprintln!("playit: {note:?}"));
    let agent = wisp_core::playit::Agent::start(&secret, notes).await.expect("playit's agent");
    println!("agent:  up after {} ms", started.elapsed().as_millis());
    tokio::time::sleep(Duration::from_secs(4)).await;

    for round in 1..=2 {
        println!("\n── round {round} ──");
        // The server list, as Wisp's Servers page and a game's list ping it.
        let started = Instant::now();
        let status = wisp_core::servers::status(&address).await;
        println!(
            "ping:   {} in {} ms, {}, skin key {}",
            if status.online { "up" } else { "NO ANSWER" },
            started.elapsed().as_millis(),
            if status.wisp { "with Wisp's mark" } else { "WITHOUT Wisp's mark" },
            if status.wisp_skin_key.is_some() { "carried" } else { "missing" }
        );
        if let Some(error) = &status.error {
            println!("        {error}");
        }

        // A game joining: its handshake names the SRV target, as Minecraft's does.
        let started = Instant::now();
        match game_login(&target, port, "Wisp_Game").await {
            Ok(answer) => println!("game:   login answered in {} ms: {answer}", started.elapsed().as_millis()),
            Err(error) => println!("game:   FAILED after {} ms: {error}", started.elapsed().as_millis()),
        }

        // Another Wisp knocking, the way joining by address and "Join" do.
        let ask = Ask { name: "Wisp_Check".into(), uuid: "0".repeat(31) + "1" };
        let started = Instant::now();
        let knocked = tunnel::ask_door(&address, &Keys::new().expect("keys"), &ask).await;
        let knock_ms = started.elapsed().as_millis();
        let link = match knocked {
            Ok((link, _)) => {
                println!("knock:  let in after {knock_ms} ms");
                link
            }
            Err(error) => {
                println!("knock:  FAILED after {knock_ms} ms: {error}");
                continue;
            }
        };
        let started = Instant::now();
        match link.manifest().await {
            Ok(bytes) => println!("list:   {} bytes in {} ms{}", bytes.len(), started.elapsed().as_millis(), if bytes == br#"{"check":"wisp door"}"# { "" } else { " (NOT what the host has)" }),
            Err(error) => println!("list:   FAILED after {} ms: {error}", started.elapsed().as_millis()),
        }
        let started = Instant::now();
        let upload = Upload { name: ask.name.clone(), uuid: ask.uuid.clone(), slim: true, png: None };
        match link.hand_in(&upload).await {
            Ok(taken) => println!("skin:   handed in after {} ms, {}", started.elapsed().as_millis(), if taken && handed.lock().unwrap().is_some() { "taken" } else { "NOT taken" }),
            Err(error) => println!("skin:   hand-in FAILED after {} ms: {error}", started.elapsed().as_millis()),
        }
        let started = Instant::now();
        match link.forward_skins(0).await {
            Ok((local, task)) => {
                match http_get(local).await {
                    Ok(body) => println!("skins:  skin server answered through the link in {} ms: {body}", started.elapsed().as_millis()),
                    Err(error) => println!("skins:  FAILED after {} ms: {error}", started.elapsed().as_millis()),
                }
                task.abort();
            }
            Err(error) => println!("skins:  couldn't forward: {error}"),
        }
        // The game's own connection through the link, as Play after a knock does.
        match link.forward(None).await {
            Ok((local, task)) => {
                let started = Instant::now();
                match game_login("127.0.0.1", local, "Wisp_Link").await {
                    Ok(answer) => println!("play:   game through the link answered in {} ms: {answer}", started.elapsed().as_millis()),
                    Err(error) => println!("play:   FAILED after {} ms: {error}", started.elapsed().as_millis()),
                }
                task.abort();
            }
            Err(error) => println!("play:   couldn't forward: {error}"),
        }
        link.close();
    }

    println!("\nwhat reached the stand-in server:");
    for line in seen.lock().unwrap().iter() {
        println!("  {line}");
    }
    agent.stop();
    door.close();
}

fn dirs_home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

/// A stand-in Minecraft server: answers the list ping, and turns logins away with a message, after
/// noting each handshake's address and what it asked for.
async fn stand_in_server(seen: Arc<Mutex<Vec<String>>>) -> SocketAddr {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let seen = seen.clone();
            tokio::spawn(async move {
                let Ok(handshake) = read_packet(&mut socket).await else {
                    return;
                };
                let mut at = 0;
                let _id = varint(&handshake, &mut at);
                let _protocol = varint(&handshake, &mut at);
                let length = varint(&handshake, &mut at).unwrap_or(0) as usize;
                let host = String::from_utf8_lossy(handshake.get(at..at + length).unwrap_or_default()).replace('\0', "\\0");
                at += length;
                let port = handshake.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]])).unwrap_or(0);
                at += 2;
                let next = varint(&handshake, &mut at).unwrap_or(0);
                match next {
                    1 => {
                        seen.lock().unwrap().push(format!("ping  for \"{host}\":{port}"));
                        let _ = read_packet(&mut socket).await;
                        let json = r#"{"version":{"name":"check","protocol":773},"players":{"max":1,"online":0},"description":{"text":"Wisp door check"}}"#;
                        let _ = socket.write_all(&packet(0, &string(json))).await;
                        if let Ok(ping) = read_packet(&mut socket).await {
                            let mut body = Vec::new();
                            write_varint(ping.len() as u32, &mut body);
                            body.extend(ping);
                            let _ = socket.write_all(&body).await;
                        }
                    }
                    2 => {
                        let name = read_packet(&mut socket).await.ok().and_then(|login| {
                            let mut at = 0;
                            varint(&login, &mut at)?;
                            let length = varint(&login, &mut at)? as usize;
                            Some(String::from_utf8_lossy(login.get(at..at + length)?).to_string())
                        });
                        seen.lock().unwrap().push(format!("login for \"{host}\":{port} as {}", name.unwrap_or_else(|| "?".into())));
                        let _ = socket.write_all(&packet(0, &string(r#"{"text":"stand-in server"}"#))).await;
                    }
                    other => seen.lock().unwrap().push(format!("other ({other}) for \"{host}\":{port}")),
                }
            });
        }
    });
    address
}

/// A stand-in skin server: answers any request.
async fn stand_in_skin_server() -> SocketAddr {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buffer = [0u8; 1024];
                let _ = socket.read(&mut buffer).await;
                let _ = socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\nskins ok\n").await;
            });
        }
    });
    address
}

/// Logs in the way a game does and reads the first answer (the stand-in's message).
async fn game_login(host: &str, port: u16, name: &str) -> Result<String, String> {
    let mut socket = tokio::time::timeout(Duration::from_secs(8), TcpStream::connect((host, port))).await.map_err(|_| "connect timed out".to_string())?.map_err(|error| error.to_string())?;
    let mut handshake = Vec::new();
    write_varint(773, &mut handshake);
    handshake.extend(string(host));
    handshake.extend(port.to_be_bytes());
    write_varint(2, &mut handshake);
    socket.write_all(&packet(0, &handshake)).await.map_err(|error| error.to_string())?;
    let mut login = string(name);
    login.extend([0u8; 16]);
    socket.write_all(&packet(0, &login)).await.map_err(|error| error.to_string())?;
    let answer = tokio::time::timeout(Duration::from_secs(10), read_packet(&mut socket)).await.map_err(|_| "no answer in 10 s".to_string())?.map_err(|error| error.to_string())?;
    Ok(String::from_utf8_lossy(&answer).chars().filter(|c| !c.is_control()).collect())
}

async fn http_get(port: u16) -> Result<String, String> {
    let mut socket = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.map_err(|error| error.to_string())?;
    socket.write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").await.map_err(|error| error.to_string())?;
    let mut answer = String::new();
    tokio::time::timeout(Duration::from_secs(10), socket.read_to_string(&mut answer)).await.map_err(|_| "no answer in 10 s".to_string())?.map_err(|error| error.to_string())?;
    Ok(answer.lines().last().unwrap_or_default().to_string())
}

async fn read_packet(stream: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut length = 0u32;
    for shift in (0..21).step_by(7) {
        let byte = stream.read_u8().await?;
        length |= u32::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            break;
        }
    }
    let mut body = vec![0; (length as usize).min(1 << 20)];
    stream.read_exact(&mut body).await?;
    Ok(body)
}

fn packet(id: u32, body: &[u8]) -> Vec<u8> {
    let mut inner = Vec::new();
    write_varint(id, &mut inner);
    inner.extend_from_slice(body);
    let mut out = Vec::new();
    write_varint(inner.len() as u32, &mut out);
    out.extend(inner);
    out
}

fn string(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    write_varint(text.len() as u32, &mut out);
    out.extend_from_slice(text.as_bytes());
    out
}

fn varint(bytes: &[u8], at: &mut usize) -> Option<u32> {
    let mut value = 0u32;
    for shift in (0..35).step_by(7) {
        let byte = *bytes.get(*at)?;
        *at += 1;
        value |= u32::from(byte & 0x7f).checked_shl(shift).unwrap_or(0);
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn write_varint(mut value: u32, out: &mut Vec<u8>) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

//! The server's own way of taking commands from a program (RCON), for what Wisp asks many times
//! a second while somebody watches: unlike the console, its answers go in no log. It's on only
//! with a password Wisp makes anew for every start.

use std::io::{Error, ErrorKind, Result};
use std::path::Path;
use std::time::Duration;

use rand_core::RngCore as _;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::properties::Properties;

/// How a password of Wisp's begins. With any other, it's the owner's and stays as it is.
const OURS: &str = "wisp-";
/// A longer answer comes in pieces of this many bytes.
const PIECE: usize = 4096;
const PATIENCE: Duration = Duration::from_secs(20);

/// Turns it on for the start that's about to happen, unless the owner uses it themself.
pub fn prepare(dir: &Path) -> Result<()> {
    let mut settings = Properties::read(dir);
    let on = settings.get("enable-rcon").is_some_and(|value| value.trim() == "true");
    if on && !settings.get("rcon.password").unwrap_or_default().starts_with(OURS) {
        return Ok(());
    }
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
    let mut secret = [0u8; 24];
    rand_core::OsRng.fill_bytes(&mut secret);
    let secret: String = secret.iter().map(|byte| format!("{byte:02x}")).collect();
    settings.set("enable-rcon", "true");
    settings.set("rcon.port", &port.to_string());
    settings.set("rcon.password", &format!("{OURS}{secret}"));
    // Nobody in the game is told of what Wisp asks. Paper can keep it to this computer, too.
    settings.set("broadcast-rcon-to-ops", "false");
    settings.set("rcon.ip", "127.0.0.1");
    settings.write(dir)
}

/// One connection to a server's.
pub struct Rcon {
    stream: TcpStream,
    number: i32,
}

impl Rcon {
    /// To the server in `dir`, if it's one Wisp turned this on for.
    pub async fn to(dir: &Path) -> Result<Rcon> {
        let settings = Properties::read(dir);
        let password = settings.get("rcon.password").filter(|password| password.starts_with(OURS)).ok_or(ErrorKind::Unsupported)?;
        let port: u16 = settings.get("rcon.port").and_then(|port| port.trim().parse().ok()).ok_or(ErrorKind::Unsupported)?;
        let ip = settings.get("server-ip").map(str::trim).filter(|ip| !ip.is_empty() && *ip != "0.0.0.0").unwrap_or("127.0.0.1").to_string();
        let connect = async {
            match TcpStream::connect(("127.0.0.1", port)).await {
                Ok(stream) => Ok(stream),
                Err(_) => TcpStream::connect((ip.as_str(), port)).await,
            }
        };
        let stream = tokio::time::timeout(Duration::from_secs(3), connect).await??;
        stream.set_nodelay(true)?;
        let mut rcon = Rcon { stream, number: 1 };
        rcon.send(3, password).await?;
        match tokio::time::timeout(PATIENCE, rcon.packet()).await?? {
            (-1, _) => Err(ErrorKind::PermissionDenied.into()),
            _ => Ok(rcon),
        }
    }

    /// Runs a command and gives what the server said to it.
    pub async fn run(&mut self, command: &str) -> Result<String> {
        self.number = self.number % 1_000_000 + 1;
        self.send(2, command).await?;
        let mut answer = Vec::new();
        loop {
            let (number, piece) = tokio::time::timeout(PATIENCE, self.packet()).await??;
            if number != self.number {
                continue;
            }
            answer.extend_from_slice(&piece);
            if piece.len() < PIECE {
                return Ok(String::from_utf8_lossy(&answer).into_owned());
            }
        }
    }

    async fn send(&mut self, kind: i32, text: &str) -> Result<()> {
        let mut packet = Vec::with_capacity(text.len() + 14);
        packet.extend_from_slice(&(text.len() as i32 + 10).to_le_bytes());
        packet.extend_from_slice(&self.number.to_le_bytes());
        packet.extend_from_slice(&kind.to_le_bytes());
        packet.extend_from_slice(text.as_bytes());
        packet.extend_from_slice(&[0, 0]);
        self.stream.write_all(&packet).await
    }

    async fn packet(&mut self) -> Result<(i32, Vec<u8>)> {
        let length = self.stream.read_i32_le().await?;
        let length = usize::try_from(length).ok().filter(|length| (10..=1 << 20).contains(length)).ok_or_else(|| Error::from(ErrorKind::InvalidData))?;
        let mut body = vec![0; length];
        self.stream.read_exact(&mut body).await?;
        let number = i32::from_le_bytes([body[0], body[1], body[2], body[3]]);
        Ok((number, body[8..length - 2].to_vec()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owners_own_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("wisp-rcon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("server.properties");
        std::fs::write(&file, "enable-rcon=true\nrcon.password=mine\nrcon.port=25575\n").unwrap();
        prepare(&dir).unwrap();
        assert_eq!(Properties::read(&dir).get("rcon.password"), Some("mine"));

        std::fs::write(&file, "motd=Hello\nenable-rcon=false\nrcon.password=\n").unwrap();
        prepare(&dir).unwrap();
        let first = Properties::read(&dir);
        assert_eq!((first.get("motd"), first.get("enable-rcon"), first.get("broadcast-rcon-to-ops")), (Some("Hello"), Some("true"), Some("false")));
        let password = first.get("rcon.password").unwrap().to_string();
        assert!(password.starts_with(OURS) && password.len() > 40);
        prepare(&dir).unwrap();
        assert_ne!(Properties::read(&dir).get("rcon.password"), Some(password.as_str()));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

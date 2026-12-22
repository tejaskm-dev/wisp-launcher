//! Simple Voice Chat on a hosted server. The mod (or plugin) talks over UDP on a port of its own,
//! which players' games reach separately from the game's: so it needs its own way in (a playit UDP
//! tunnel), and its config has to say where players should send their voice (`voice_host`).
//! Wisp picks the port, makes the tunnel, and keeps the config saying both.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::HostedServer;

/// The mod's own default port.
pub const DEFAULT_PORT: u16 = 24454;

/// Voice chat as Wisp set it up for a server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    /// The UDP port the mod listens on, on this computer.
    pub port: u16,
    /// The playit UDP tunnel that brings players' voice here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tunnel: Option<String>,
    /// Where players' voice chat connects: the tunnel's address, `name.ply.gg:41234`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

/// Whether Simple Voice Chat is in the server's mods or plugins.
pub fn has_voice_chat(server: &HostedServer, dir: &Path) -> bool {
    let folder = dir.join(if server.software.is_some() { "plugins" } else { "mods" });
    std::fs::read_dir(folder)
        .map(|entries| {
            entries.flatten().any(|entry| {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                name.ends_with(".jar") && (name.starts_with("voicechat-") || name.contains("simple-voice-chat") || name.contains("simplevoicechat"))
            })
        })
        .unwrap_or(false)
}

/// Where the mod keeps its server settings.
pub fn config_path(server: &HostedServer, dir: &Path) -> PathBuf {
    match server.software {
        Some(_) => dir.join("plugins").join("voicechat").join("voicechat-server.properties"),
        None => dir.join("config").join("voicechat").join("voicechat-server.properties"),
    }
}

/// A port for a server's voice chat: the mod's default, unless another server's voice chat (or
/// any server) uses it already.
pub fn pick_port(taken: &[u16]) -> u16 {
    (DEFAULT_PORT..DEFAULT_PORT.saturating_add(200)).find(|port| !taken.contains(port)).unwrap_or(DEFAULT_PORT)
}

/// What the config says now: its port, and where players are told to connect.
pub fn read_config(path: &Path) -> (Option<u16>, Option<String>) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let value = |key: &str| {
        text.lines().find_map(|line| {
            let (found, value) = line.split_once('=')?;
            (found.trim() == key).then(|| value.trim().to_string())
        })
    };
    (value("port").and_then(|port| port.parse().ok()), value("voice_host").filter(|host| !host.is_empty()))
}

/// Sets the config's port and `voice_host` (empty: players use the server's own address), keeping
/// every other line as it is. Made when the mod hasn't written it yet; it fills in the rest.
pub fn write_config(path: &Path, port: u16, voice_host: Option<&str>) -> std::io::Result<bool> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let wanted = [("port", port.to_string()), ("voice_host", voice_host.unwrap_or_default().to_string())];
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut changed = false;
    for (key, value) in &wanted {
        let line = format!("{key}={value}");
        match lines.iter_mut().find(|existing| existing.split_once('=').is_some_and(|(found, _)| found.trim() == *key)) {
            Some(existing) if *existing == line => {}
            Some(existing) => {
                *existing = line;
                changed = true;
            }
            None => {
                lines.push(line);
                changed = true;
            }
        }
    }
    if !changed {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut out = lines.join("\n");
    out.push('\n');
    std::fs::write(path, out)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_keeps_what_it_had() {
        let dir = std::env::temp_dir().join(format!("wisp-voice-{}", std::process::id()));
        let path = dir.join("config/voicechat/voicechat-server.properties");
        assert!(write_config(&path, 24455, Some("salmon.ply.gg:41234")).unwrap(), "made when the mod hasn't yet");
        assert_eq!(read_config(&path), (Some(24455), Some("salmon.ply.gg:41234".into())));

        std::fs::write(&path, "# Simple Voice Chat server config\nport=24454\nbind_address=\nmax_voice_distance=48.0\nvoice_host=\n").unwrap();
        assert!(write_config(&path, 24455, Some("salmon.ply.gg:41234")).unwrap());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("max_voice_distance=48.0") && text.starts_with("# Simple Voice Chat"), "the rest stays: {text}");
        assert!(text.contains("port=24455\n") && text.contains("voice_host=salmon.ply.gg:41234\n"));
        assert!(!write_config(&path, 24455, Some("salmon.ply.gg:41234")).unwrap(), "nothing to change, nothing written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ports_skip_the_ones_taken() {
        assert_eq!(pick_port(&[]), DEFAULT_PORT);
        assert_eq!(pick_port(&[24454, 24455]), 24456);
    }
}

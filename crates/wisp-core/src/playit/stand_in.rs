//! A stand-in for playit.gg's API, for trying what Wisp does when an account is full, a waiting
//! tunnel is left behind or a link is lost, without anyone's account. Used by the tests, and by
//! `examples/playit_stand_in.rs` to try the whole app against. Each key has an account of its own.
//!
//! It behaves as playit.gg was seen to on 23 December 2026: a tunnel there's no room for waits
//! ("account over port limit"), and goes on waiting for minutes after room is made, while a new
//! one asked for then gets its address at once.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Mutex, OnceLock};

use serde_json::{Value, json};

#[derive(Clone, Debug)]
pub struct Tunnel {
    pub id: String,
    pub name: String,
    pub kind: Option<String>,
    pub udp: bool,
    pub port: u16,
    pub agent: String,
    pub address: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Stand {
    pub agent: String,
    pub agent_name: String,
    pub allowed: usize,
    pub tunnels: Vec<Tunnel>,
    /// playit.gg no longer takes the key.
    pub forgotten: bool,
    /// The agent hasn't connected yet, so playit says it's too old.
    pub too_old: bool,
    /// playit.gg has a problem of its own.
    pub down: bool,
    /// Tunnels of another agent of the account can't be pointed here.
    pub keeps_others: bool,
    /// What was asked, in order.
    pub asked: Vec<String>,
    pub made: usize,
}

impl Default for Stand {
    fn default() -> Self {
        Stand { agent: "a1b20000-0000-4000-9000-000000000000".into(), agent_name: "from-key-0a1b".into(), allowed: 4, tunnels: Vec::new(), forgotten: false, too_old: false, down: false, keeps_others: false, asked: Vec::new(), made: 0 }
    }
}

impl Stand {
    /// Another tunnel with an address, carried by `agent`.
    pub fn with(mut self, name: &str, port: u16, agent: &str) -> Self {
        self.add(name, Some("minecraft-java"), false, port, agent, true);
        self
    }

    fn add(&mut self, name: &str, kind: Option<&str>, udp: bool, port: u16, agent: &str, room: bool) -> String {
        self.made += 1;
        let id = format!("00000000-0000-4000-8000-{:012}", self.made);
        let address = room.then(|| format!("edu-{}.tun.ply.gg", self.made));
        self.tunnels.push(Tunnel { id: id.clone(), name: name.into(), kind: kind.map(str::to_string), udp, port, agent: agent.into(), address });
        id
    }

    fn used(&self) -> usize {
        self.tunnels.iter().filter(|tunnel| tunnel.address.is_some() && !tunnel.udp).count()
    }

    fn answer(&mut self, path: &str, body: &Value) -> Value {
        self.asked.push(path.trim_start_matches('/').to_string());
        let fine = |data: Value| json!({ "status": "success", "data": data });
        let fail = |why: &str| json!({ "status": "fail", "data": why });
        if self.down {
            return json!({ "status": "error", "data": { "type": "internal", "message": { "trace_id": "0" } } });
        }
        if self.forgotten {
            return json!({ "status": "error", "data": { "type": "auth", "message": "InvalidAgentKey" } });
        }
        let id = body["tunnel_id"].as_str().unwrap_or_default().to_string();
        match path {
            "/v1/agents/rundata" => {
                let mine = || self.tunnels.iter().filter(|tunnel| tunnel.agent == self.agent);
                let port_type = |tunnel: &Tunnel| if tunnel.udp { "udp" } else { "tcp" };
                fine(json!({
                    "agent_id": self.agent, "agent_key_id": "0", "account_details": null, "agent_type": "self-managed", "notices": [],
                    "permissions": { "is_self_managed": true, "has_premium": false, "account_status": "verified" },
                    "tunnels": mine().filter(|tunnel| tunnel.address.is_some()).map(|tunnel| json!({
                        "id": tunnel.id, "internal_id": 1, "name": tunnel.name, "display_address": tunnel.address, "port_type": port_type(tunnel), "port_count": 1,
                        "tunnel_type": tunnel.kind, "tunnel_type_display": "", "disabled_reason": null,
                        "agent_config": { "fields": [{ "name": "local_ip", "value": "127.0.0.1" }, { "name": "local_port", "value": tunnel.port.to_string() }] },
                    })).collect::<Vec<_>>(),
                    "pending": mine().filter(|tunnel| tunnel.address.is_none()).map(|tunnel| json!({
                        "id": tunnel.id, "name": tunnel.name, "tunnel_type": tunnel.kind, "tunnel_type_display": "", "port_type": port_type(tunnel), "port_count": 1,
                        "status_msg": "account over port limit",
                    })).collect::<Vec<_>>(),
                }))
            }
            "/tunnels/list" => fine(json!({
                "tcp_alloc": { "allowed": self.allowed, "claimed": self.used(), "desired": self.tunnels.len() },
                "udp_alloc": { "allowed": self.allowed, "claimed": 0, "desired": 0 },
                "tunnels": self.tunnels.iter().map(|tunnel| json!({
                    "id": tunnel.id, "tunnel_type": tunnel.kind, "created_at": "2026-12-23T18:25:44.878657Z", "name": tunnel.name, "port_type": if tunnel.udp { "udp" } else { "tcp" }, "port_count": 1,
                    "alloc": match &tunnel.address {
                        Some(address) => json!({ "status": "allocated", "data": { "assigned_domain": address, "port_start": 25565 } }),
                        None => json!({ "status": "pending" }),
                    },
                    "origin": { "type": "agent", "data": { "agent_id": tunnel.agent, "agent_name": if tunnel.agent == self.agent { self.agent_name.clone() } else { "from-key-old1".into() }, "local_ip": "127.0.0.1", "local_port": tunnel.port } },
                })).collect::<Vec<_>>(),
            })),
            "/v1/tunnels/create" if self.too_old => fail("AgentVersionTooOld"),
            "/v1/tunnels/create" => {
                let protocol = &body["protocol"];
                let port = body["origin"]["data"]["config"]["fields"][1]["value"].as_str().and_then(|port| port.parse().ok()).unwrap_or(0);
                let (room, agent) = (self.used() < self.allowed, self.agent.clone());
                let kind = (protocol["type"] == "tunnel-type").then(|| protocol["details"].as_str()).flatten();
                let id = self.add(body["name"].as_str().unwrap_or_default(), kind, kind.is_none(), port, &agent, room || kind.is_none());
                fine(json!({ "id": id }))
            }
            "/tunnels/update" => {
                let (agent, keeps_others) = (self.agent.clone(), self.keeps_others);
                match self.tunnels.iter_mut().find(|tunnel| tunnel.id == id) {
                    None => fail("TunnelNotFound"),
                    Some(tunnel) if tunnel.agent != agent && keeps_others => fail("ChangingAgentIdNotAllowed"),
                    Some(tunnel) => {
                        tunnel.port = body["local_port"].as_u64().unwrap_or(0) as u16;
                        tunnel.agent = agent;
                        fine(Value::Null)
                    }
                }
            }
            "/tunnels/delete" => {
                let before = self.tunnels.len();
                self.tunnels.retain(|tunnel| tunnel.id != id);
                if self.tunnels.len() == before { fail("TunnelNotFound") } else { fine(Value::Null) }
            }
            "/agents/rename" => {
                self.agent_name = body["name"].as_str().unwrap_or_default().into();
                fine(Value::Null)
            }
            _ => json!({ "status": "error", "data": { "type": "path-not-found", "message": { "path": path } } }),
        }
    }
}

type Stands = Mutex<HashMap<String, Stand>>;

pub fn stands() -> std::sync::MutexGuard<'static, HashMap<String, Stand>> {
    static STANDS: OnceLock<Stands> = OnceLock::new();
    STANDS.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Starts it, once, and says where it answers.
pub fn url() -> String {
    static URL: OnceLock<String> = OnceLock::new();
    URL.get_or_init(|| {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port for the stand-in");
        let url = format!("http://{}", listener.local_addr().expect("its address"));
        std::thread::spawn(move || serve(listener));
        url
    })
    .clone()
}

pub fn serve(listener: TcpListener) {
    for stream in listener.incoming().flatten() {
        std::thread::spawn(move || {
            let _ = answer(stream);
        });
    }
}

fn answer(stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
    let (mut length, mut key) = (0, String::new());
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            match name.to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse().unwrap_or(0),
                "authorization" => key = value.trim().trim_start_matches("Agent-Key ").trim_start_matches("agent-key ").to_string(),
                _ => {}
            }
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let said = stands().entry(key).or_default().answer(&path, &body).to_string();
    let mut stream = stream;
    write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{said}", said.len())
}

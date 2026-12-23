//! The phone's side: it finds its computers, asks them things, and hears what happens there.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex as SyncMutex, MutexGuard};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nostr::prelude::{Event, Keys, PublicKey};
use nostr_sdk::prelude::{ClientNotification, StreamExt as _};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{Mutex, Notify, oneshot, watch};

use super::desk::read_code;
use super::*;
use crate::social::{self, Net};
use crate::tunnel::{self, Endpoint, Link, OpenOptions};

/// How long the computer gets to say it's there.
const WELCOME_WITHIN: Duration = Duration::from_secs(9);
/// How long the phone waits before knocking again when it doesn't.
const KNOCK_EVERY: Duration = Duration::from_secs(12);
/// On the relays, how often it says it's still here and tries for a direct link again.
const RENEW_EVERY: Duration = Duration::from_secs(60);

/// How a computer is reached right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    Looking,
    /// Straight to it.
    Direct,
    /// Through the relays: slower, but it works.
    Relayed,
    /// It isn't answering.
    Off,
}

/// A computer this phone is linked to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Computer {
    /// Its public key, hex.
    pub id: String,
    pub name: String,
    pub linked_at: i64,
    /// How it was reached last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offer: Option<Offer>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    secret: String,
    cert: String,
    key: String,
    computers: Vec<Computer>,
}

struct Line {
    way: watch::Sender<Way>,
    link: SyncMutex<Option<Link>>,
    nudge: Notify,
    task: SyncMutex<Option<tokio::task::JoinHandle<()>>>,
}

type Told = Arc<dyn Fn(&str, Happened) + Send + Sync>;

struct Inner {
    path: PathBuf,
    name: String,
    model: String,
    kept: SyncMutex<Kept>,
    keys: Keys,
    tunnel_keys: tunnel::Keys,
    options: fn() -> OpenOptions,
    /// Told what happens on each computer (by its id), and how each is reached ("way").
    told: Told,
    net: Mutex<Option<(Arc<Net>, tokio::task::JoinHandle<()>)>>,
    lines: SyncMutex<HashMap<String, Arc<Line>>>,
    /// Hellos waiting for their answer: the computer they went to, by the hello's own id.
    welcomes: SyncMutex<HashMap<String, (String, oneshot::Sender<Welcome>)>>,
    replies: SyncMutex<HashMap<String, oneshot::Sender<Vec<u8>>>>,
    gathering: SyncMutex<Gathering>,
    seen: SyncMutex<Seen>,
    awake: watch::Sender<bool>,
}

struct Welcome {
    name: String,
    offer: Option<Offer>,
    unknown: bool,
}

fn lock<T>(mutex: &SyncMutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Clone)]
pub struct Phone(Arc<Inner>);

impl Phone {
    /// `dir` is the app's own folder; `name` and `model` are what the computer shows it as.
    pub fn new(dir: impl Into<PathBuf>, name: &str, model: &str, told: impl Fn(&str, Happened) + Send + Sync + 'static) -> Result<Self, CompanionError> {
        // Phones' networks don't open ports for apps, so it doesn't ask.
        Self::with(dir, name, model, Arc::new(told), || OpenOptions { stun: true, upnp: false, loopback: false })
    }

    pub(super) fn with(dir: impl Into<PathBuf>, name: &str, model: &str, told: Told, options: fn() -> OpenOptions) -> Result<Self, CompanionError> {
        let path = dir.into().join("computers.json");
        let mut kept: Kept = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        let keys = Keys::parse(&kept.secret).unwrap_or_else(|_| Keys::generate());
        let tunnel_keys = match (STANDARD.decode(&kept.cert), STANDARD.decode(&kept.key)) {
            (Ok(cert), Ok(key)) if !cert.is_empty() && !key.is_empty() => tunnel::Keys::restored(&cert, &key),
            _ => tunnel::Keys::new().map_err(CompanionError::other)?,
        };
        let (cert, key) = tunnel_keys.saved();
        kept.secret = keys.secret_key().to_secret_hex();
        kept.cert = STANDARD.encode(cert);
        kept.key = STANDARD.encode(key);
        save_private(&path, &kept).map_err(CompanionError::other)?;
        Ok(Self(Arc::new(Inner {
            path,
            name: short(name, 40),
            model: short(model, 40),
            kept: SyncMutex::new(kept),
            keys,
            tunnel_keys,
            options,
            told,
            net: Mutex::new(None),
            lines: SyncMutex::new(HashMap::new()),
            welcomes: SyncMutex::new(HashMap::new()),
            replies: SyncMutex::new(HashMap::new()),
            gathering: SyncMutex::default(),
            seen: SyncMutex::default(),
            awake: watch::channel(false).0,
        })))
    }

    pub fn computers(&self) -> Vec<Computer> {
        lock(&self.0.kept).computers.clone()
    }

    pub fn way(&self, computer: &str) -> Way {
        lock(&self.0.lines).get(computer).map_or(Way::Off, |line| *line.way.borrow())
    }

    /// The app is on screen: finds its computers again.
    pub fn wake(&self) {
        self.0.awake.send_replace(true);
        for computer in self.computers() {
            self.run(&computer.id);
        }
        for line in lock(&self.0.lines).values() {
            line.nudge.notify_waiters();
        }
    }

    /// The app left the screen: everything closes, so it costs nothing in the pocket.
    pub async fn sleep(&self) {
        self.0.awake.send_replace(false);
        let lines: Vec<Arc<Line>> = lock(&self.0.lines).drain().map(|(_, line)| line).collect();
        for line in lines {
            if let Some(task) = lock(&line.task).take() {
                task.abort();
            }
            if let Some(link) = lock(&line.link).take() {
                link.close();
            }
        }
        if let Some((net, listening)) = self.0.net.lock().await.take() {
            listening.abort();
            net.shutdown().await;
        }
    }

    /// Links to the computer whose code this is.
    pub async fn link(&self, code: &str) -> Result<Computer, CompanionError> {
        let code = read_code(code).ok_or(CompanionError::BadCode)?;
        let welcome = self.hello(&code.k, Some(code.s), None).await.ok_or(CompanionError::Off)?;
        if welcome.unknown {
            return Err(CompanionError::BadCode);
        }
        let computer = Computer { id: code.k, name: if welcome.name.is_empty() { code.n } else { welcome.name }, linked_at: now_ms(), offer: welcome.offer };
        self.keep(computer.clone());
        self.wake();
        Ok(computer)
    }

    pub(super) fn keep(&self, computer: Computer) {
        let mut kept = lock(&self.0.kept);
        kept.computers.retain(|known| known.id != computer.id);
        kept.computers.push(computer);
        let _ = save_private(&self.0.path, &*kept);
    }

    pub async fn unlink(&self, id: &str) {
        self.send(id, &Wire::Unlinked {}).await;
        self.forget(id);
    }

    fn forget(&self, id: &str) {
        {
            let mut kept = lock(&self.0.kept);
            kept.computers.retain(|known| known.id != id);
            let _ = save_private(&self.0.path, &*kept);
        }
        let line = lock(&self.0.lines).remove(id);
        if let Some(line) = line {
            if let Some(link) = lock(&line.link).take() {
                link.close();
            }
            // Last: this may be running in that very task.
            if let Some(task) = lock(&line.task).take() {
                task.abort();
            }
        }
        (self.0.told)(id, Happened { name: "unlinked".into(), payload: Value::Null });
    }

    #[cfg(test)]
    pub(super) fn certificate(&self) -> (String, String) {
        (self.0.keys.public_key().to_hex(), self.0.tunnel_keys.fingerprint().to_string())
    }

    /// Asks a computer to do something, waiting a moment for it to be found.
    pub async fn call(&self, computer: &str, method: &str, params: Value) -> Result<Value, CompanionError> {
        let line = lock(&self.0.lines).get(computer).cloned().ok_or(CompanionError::Off)?;
        let mut way = line.way.subscribe();
        let _ = tokio::time::timeout(Duration::from_secs(12), way.wait_for(|way| *way != Way::Looking)).await;
        let asked = serde_json::to_vec(&Ask { m: method.to_string(), p: params }).map_err(CompanionError::other)?;
        let link = lock(&line.link).clone();
        let answer = match link {
            Some(link) => over_link(&link, &asked).await.map_err(|_| CompanionError::Dropped)?,
            None if *line.way.borrow() == Way::Relayed => self.over_relays(computer, &asked).await?,
            None => return Err(CompanionError::Off),
        };
        match serde_json::from_slice::<Answer>(&answer) {
            Ok(Answer::Ok(value)) => Ok(value),
            Ok(Answer::Error(message)) => Err(CompanionError::Told(message)),
            Err(_) => Err(CompanionError::Dropped),
        }
    }

    async fn over_relays(&self, computer: &str, asked: &[u8]) -> Result<Vec<u8>, CompanionError> {
        let id = secret_text();
        let (answer, waiting) = oneshot::channel();
        lock(&self.0.replies).insert(id.clone(), answer);
        let pieces = pieces(&pack(asked));
        let parts = pieces.len() as u32;
        for (part, data) in pieces.into_iter().enumerate() {
            self.send(computer, &Wire::Call { id: id.clone(), part: part as u32, parts, data }).await;
        }
        let answered = tokio::time::timeout(Duration::from_secs(150), waiting).await;
        lock(&self.0.replies).remove(&id);
        answered.ok().and_then(Result::ok).ok_or(CompanionError::Dropped)
    }

    // ── Finding a computer ──

    fn run(&self, id: &str) {
        let mut lines = lock(&self.0.lines);
        if lines.contains_key(id) {
            return;
        }
        let line = Arc::new(Line { way: watch::channel(Way::Looking).0, link: SyncMutex::new(None), nudge: Notify::new(), task: SyncMutex::new(None) });
        lines.insert(id.to_string(), line.clone());
        let (phone, id) = (self.clone(), id.to_string());
        let running = line.clone();
        *lock(&line.task) = Some(tokio::spawn(async move { phone.keep_line(&id, &running).await }));
    }

    fn set_way(&self, id: &str, line: &Line, way: Way) {
        if line.way.send_replace(way) != way {
            (self.0.told)(id, Happened { name: "way".into(), payload: serde_json::to_value(way).unwrap_or_default() });
        }
    }

    async fn keep_line(&self, id: &str, line: &Arc<Line>) {
        // One socket for the first quick try at home, another that knows its outside address.
        loop {
            let Some(computer) = self.computers().into_iter().find(|computer| computer.id == id) else {
                return;
            };
            if *line.way.borrow() != Way::Off {
                self.set_way(id, line, Way::Looking);
            }
            let before = async {
                match &computer.offer {
                    Some(offer) => {
                        let quick = Endpoint::open_with(OpenOptions { stun: false, upnp: false, loopback: (self.0.options)().loopback }, self.0.tunnel_keys.clone()).await.ok()?;
                        let link = quick.connect(offer).await.ok()?;
                        Some((link, Arc::new(quick)))
                    }
                    None => None,
                }
            };
            let greeting = async {
                if computer.offer.is_some() {
                    tokio::time::sleep(Duration::from_millis(700)).await;
                }
                let endpoint = Arc::new(Endpoint::open_with((self.0.options)(), self.0.tunnel_keys.clone()).await.ok()?);
                let welcome = self.hello(id, None, Some(endpoint.offer())).await?;
                Some((welcome, endpoint))
            };
            tokio::pin!(before);
            tokio::pin!(greeting);
            let mut greeted = None;
            let mut direct = None;
            let (mut before_done, mut greeting_done) = (false, false);
            while !(before_done && greeting_done) {
                tokio::select! {
                    found = &mut before, if !before_done => {
                        before_done = true;
                        if found.is_some() {
                            direct = found;
                            break;
                        }
                    }
                    said = &mut greeting, if !greeting_done => {
                        greeting_done = true;
                        if said.is_some() {
                            greeted = said;
                            break;
                        }
                    }
                }
            }
            if direct.is_none() {
                let Some((welcome, endpoint)) = greeted else {
                    self.set_way(id, line, Way::Off);
                    self.pause(line, KNOCK_EVERY).await;
                    continue;
                };
                if welcome.unknown {
                    self.forget(id);
                    return;
                }
                let computer = Computer { name: welcome.name, offer: welcome.offer.clone().or(computer.offer.clone()), ..computer.clone() };
                self.keep_details(&computer);
                self.set_way(id, line, Way::Relayed);
                if let Some(offer) = &welcome.offer
                    && let Ok(link) = endpoint.connect(offer).await
                {
                    direct = Some((link, endpoint));
                }
            }
            match direct {
                Some((link, endpoint)) => {
                    *lock(&line.link) = Some(link.clone());
                    self.set_way(id, line, Way::Direct);
                    self.listen(id, &link).await;
                    *lock(&line.link) = None;
                    link.close();
                    endpoint.close().await;
                    self.set_way(id, line, Way::Looking);
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
                None => self.pause(line, RENEW_EVERY).await,
            }
        }
    }

    async fn pause(&self, line: &Line, time: Duration) {
        let _ = tokio::time::timeout(time, line.nudge.notified()).await;
    }

    fn keep_details(&self, computer: &Computer) {
        let mut kept = lock(&self.0.kept);
        if let Some(known) = kept.computers.iter_mut().find(|known| known.id == computer.id)
            && known != computer
        {
            *known = computer.clone();
            let _ = save_private(&self.0.path, &*kept);
        }
    }

    /// Hears what happens on the computer until the direct link is gone.
    async fn listen(&self, id: &str, link: &Link) {
        let Ok((mut send, mut recv)) = link.open().await else {
            return;
        };
        if send.write_all(&[EVENTS]).await.is_err() || send.flush().await.is_err() {
            return;
        }
        loop {
            let read = async {
                let size = recv.read_u32().await.ok()? as usize;
                if size > MAX_CALL {
                    return None;
                }
                let mut bytes = vec![0; size];
                recv.read_exact(&mut bytes).await.ok()?;
                Some(bytes)
            };
            let Some(bytes) = read.await else {
                return;
            };
            if let Ok(happened) = serde_json::from_slice::<Happened>(&bytes) {
                (self.0.told)(id, happened);
            }
        }
    }

    // ── The relays ──

    async fn net(&self) -> Option<Arc<Net>> {
        let mut slot = self.0.net.lock().await;
        if let Some((net, _)) = slot.as_ref() {
            return Some(net.clone());
        }
        let relays: Vec<String> = RELAYS.iter().map(|relay| relay.to_string()).collect();
        let (net, mut arriving) = Net::connect(self.0.keys.clone(), &relays).await.ok()?;
        let net = Arc::new(net);
        let phone = self.clone();
        let listening = tokio::spawn(async move {
            while let Some(arrived) = arriving.next().await {
                if let ClientNotification::Event { event, .. } = arrived {
                    phone.arrived(&event);
                }
            }
        });
        *slot = Some((net.clone(), listening));
        Some(net)
    }

    async fn send(&self, to: &str, wire: &Wire) -> bool {
        let (Some(net), Ok(to), Ok(text)) = (self.net().await, PublicKey::from_hex(to), serde_json::to_string(wire)) else {
            return false;
        };
        let Ok(event) = social::wrap_text(&self.0.keys, &to, KIND, text, LASTS) else {
            return false;
        };
        net.publish(&event).await.is_ok()
    }

    /// Says hello and waits for the computer to answer.
    async fn hello(&self, id: &str, secret: Option<String>, offer: Option<Offer>) -> Option<Welcome> {
        let (answer, waiting) = oneshot::channel();
        let own = secret_text();
        lock(&self.0.welcomes).retain(|_, (computer, _)| computer != id);
        lock(&self.0.welcomes).insert(own.clone(), (id.to_string(), answer));
        let hello = Wire::Hello(Hello { id: own, secret, name: self.0.name.clone(), model: self.0.model.clone(), offer, fingerprint: self.0.tunnel_keys.fingerprint().to_string() });
        let started = Instant::now();
        if !self.send(id, &hello).await {
            return None;
        }
        let left = WELCOME_WITHIN.saturating_sub(started.elapsed()).max(Duration::from_secs(5));
        tokio::time::timeout(left, waiting).await.ok()?.ok()
    }

    fn arrived(&self, event: &Event) {
        let Some(opened) = social::unwrap_text(&self.0.keys, event, KIND) else {
            return;
        };
        if (now_ms() - opened.at).abs() > FRESH_MS || !lock(&self.0.seen).new_here(&opened.id) {
            return;
        }
        let Ok(wire) = serde_json::from_str::<Wire>(&opened.content) else {
            return;
        };
        let from = opened.from.to_hex();
        match wire {
            Wire::Welcome { id, name, offer, unknown } => {
                let waiting = {
                    let mut welcomes = lock(&self.0.welcomes);
                    if welcomes.get(&id).is_some_and(|(computer, _)| *computer == from) { welcomes.remove(&id) } else { None }
                };
                if let Some((_, waiting)) = waiting {
                    let _ = waiting.send(Welcome { name, offer, unknown });
                }
            }
            Wire::Reply { id, part, parts, data } if self.knows(&from) => {
                let whole = lock(&self.0.gathering).take(&from, &id, part, parts, data);
                if let Some(whole) = whole
                    && let Some(waiting) = lock(&self.0.replies).remove(&id)
                {
                    let _ = waiting.send(whole);
                }
            }
            Wire::Events { data } if self.knows(&from) => {
                let happened: Vec<Happened> = unpack(&data).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
                for event in happened {
                    (self.0.told)(&from, event);
                }
            }
            // Said before it was linked again, it's about the last time.
            Wire::Unlinked {} if lock(&self.0.kept).computers.iter().any(|computer| computer.id == from && computer.linked_at <= opened.at) => self.forget(&from),
            _ => {}
        }
    }

    fn knows(&self, id: &str) -> bool {
        lock(&self.0.kept).computers.iter().any(|computer| computer.id == id)
    }
}

async fn over_link(link: &Link, asked: &[u8]) -> Result<Vec<u8>, tunnel::TunnelError> {
    let (mut send, recv) = link.open().await?;
    send.write_all(&[CALL]).await?;
    send.write_all(asked).await?;
    send.shutdown().await?;
    let mut answer = Vec::new();
    recv.take(MAX_CALL as u64).read_to_end(&mut answer).await?;
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::super::desk::Desk;
    use super::*;

    fn here() -> OpenOptions {
        OpenOptions { stun: false, upnp: false, loopback: true }
    }

    #[tokio::test]
    async fn a_linked_phone_asks_and_hears_and_is_cut_off_when_unlinked() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let dir = std::env::temp_dir().join(format!("wisp-companion-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let desk = Desk::with(dir.join("desk"), "Study", here).unwrap();
        desk.answer_with(
            Arc::new(|_, method, params| {
                Box::pin(async move {
                    match method.as_str() {
                        "echo" => Ok(params),
                        other => Err(format!("no {other}")),
                    }
                })
            }),
            Arc::new(|| {}),
        );
        let (heard, mut hearing) = tokio::sync::mpsc::unbounded_channel();
        let phone = Phone::with(dir.join("phone"), "Phone", "iPhone 17 Pro", Arc::new(move |_, happened| drop(heard.send(happened))), here).unwrap();
        let (id, fingerprint) = phone.certificate();
        desk.link(&id, "Phone", "iPhone 17 Pro", &fingerprint);
        let computer = desk.public_key();
        phone.keep(Computer { id: computer.clone(), name: "Study".into(), linked_at: 0, offer: Some(desk.offer().await) });
        phone.wake();

        let long = "a long line ".repeat(200_000);
        let answer = phone.call(&computer, "echo", serde_json::json!({ "text": long })).await.unwrap();
        assert_eq!(answer["text"].as_str().unwrap().len(), long.len());
        assert_eq!(phone.way(&computer), Way::Direct);
        assert_eq!(phone.call(&computer, "format", Value::Null).await.unwrap_err().to_string(), "no format");
        assert!(desk.phones()[0].direct);

        // What happens on the computer reaches it.
        let mut told = false;
        for _ in 0..50 {
            desk.happened("hosting", serde_json::json!({ "serverId": "a" }));
            tokio::time::sleep(Duration::from_millis(40)).await;
            while let Ok(happened) = hearing.try_recv() {
                told |= happened.name == "hosting" && happened.payload["serverId"] == "a";
            }
            if told {
                break;
            }
        }
        assert!(told);

        // Both remember each other.
        let again = Desk::with(dir.join("desk"), "Study", here).unwrap();
        assert_eq!(again.public_key(), computer);
        assert_eq!(again.phones()[0].device.model, "iPhone 17 Pro");

        desk.unlink(&id).await;
        assert!(desk.phones().is_empty());
        tokio::time::sleep(Duration::from_millis(200)).await;
        let cut = tokio::time::timeout(Duration::from_secs(20), phone.call(&computer, "echo", Value::Null)).await;
        assert!(!matches!(cut, Ok(Ok(_))));
        phone.sleep().await;
        desk.stop().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_wisps_own_codes_are_read() {
        assert!(read_code("https://example.com").is_none());
        assert!(read_code("wisp://link/not-a-code").is_none());
    }
}

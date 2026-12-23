//! The computer's side: it knows which phones are linked, answers what they ask, and tells them
//! what happens.

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex as SyncMutex, MutexGuard, RwLock};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use nostr::prelude::{Event, Keys, PublicKey};
use nostr_sdk::prelude::{ClientNotification, StreamExt as _};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{Mutex, broadcast};

use super::*;
use crate::social::{self, Net};
use crate::tunnel::{self, Endpoint, Link, OpenOptions};

/// A phone without a direct link hears what happens for this long after it last asked something.
const WATCHES_FOR: Duration = Duration::from_secs(90);
/// How often what happened goes to it (everything since, at once).
const TOLD_EVERY: Duration = Duration::from_millis(1500);

/// What the app does with an ask: the phone's id, the name, its values.
pub type Handler = Arc<dyn Fn(String, String, Value) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send>> + Send + Sync>;

/// A linked phone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// Its public key, hex.
    pub id: String,
    pub name: String,
    /// "iPhone 17 Pro".
    pub model: String,
    /// Its certificate on direct links.
    pub fingerprint: String,
    pub linked_at: i64,
    pub last_seen: i64,
}

/// A linked phone as Settings shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seat {
    #[serde(flatten)]
    pub device: Device,
    /// It has Wisp open right now.
    pub here: bool,
    /// Straight to it, rather than through the relays.
    pub direct: bool,
}

/// The code a phone scans.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkCode {
    pub link: String,
    /// The link as a QR code (an SVG path over `size` by `size` squares).
    pub size: i32,
    pub path: String,
    pub works_until: i64,
}

/// What the code says.
#[derive(Serialize, Deserialize)]
pub(super) struct CodeText {
    /// The computer's public key, hex.
    pub k: String,
    /// Shown once: whoever has it may link.
    pub s: String,
    pub n: String,
}

pub(super) fn read_code(text: &str) -> Option<CodeText> {
    let text = text.trim();
    let start = text.find(LINK_PREFIX)? + LINK_PREFIX.len();
    let bytes = URL_SAFE_NO_PAD.decode(text[start..].split_whitespace().next()?.trim_end_matches('/')).ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    secret: String,
    cert: String,
    key: String,
    port: u16,
    devices: Vec<Device>,
}

struct Live {
    links: Vec<Link>,
    /// Asked something through the relays lately.
    asked: Option<Instant>,
}

struct Inner {
    path: PathBuf,
    name: String,
    kept: SyncMutex<Kept>,
    keys: Keys,
    tunnel_keys: tunnel::Keys,
    options: fn() -> OpenOptions,
    handler: RwLock<Option<Handler>>,
    changed: RwLock<Option<Arc<dyn Fn() + Send + Sync>>>,
    events: broadcast::Sender<Arc<Happened>>,
    net: Mutex<Option<Arc<Net>>>,
    endpoint: Mutex<Option<(Arc<Endpoint>, Option<std::net::Ipv4Addr>)>>,
    code: SyncMutex<Option<(String, i64)>>,
    live: SyncMutex<HashMap<String, Live>>,
    gathering: SyncMutex<Gathering>,
    seen: SyncMutex<Seen>,
    running: SyncMutex<Vec<tokio::task::JoinHandle<()>>>,
}

fn lock<T>(mutex: &SyncMutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The computer's side of the phone link. Costs nothing until a phone is linked or being linked.
#[derive(Clone)]
pub struct Desk(Arc<Inner>);

impl Desk {
    /// `dir` is Wisp's data folder; `name` is what the phone calls this computer.
    pub fn new(dir: impl Into<PathBuf>, name: &str) -> Result<Self, CompanionError> {
        Self::with(dir, name, OpenOptions::default)
    }

    pub(super) fn with(dir: impl Into<PathBuf>, name: &str, options: fn() -> OpenOptions) -> Result<Self, CompanionError> {
        let path = dir.into().join("companion.json");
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
        for device in &kept.devices {
            tunnel_keys.allow(&device.fingerprint);
        }
        Ok(Self(Arc::new(Inner {
            path,
            name: short(name, 40),
            kept: SyncMutex::new(kept),
            keys,
            tunnel_keys,
            options,
            handler: RwLock::new(None),
            changed: RwLock::new(None),
            events: broadcast::channel(512).0,
            net: Mutex::new(None),
            endpoint: Mutex::new(None),
            code: SyncMutex::new(None),
            live: SyncMutex::new(HashMap::new()),
            gathering: SyncMutex::default(),
            seen: SyncMutex::default(),
            running: SyncMutex::new(Vec::new()),
        })))
    }

    /// Who answers phones' asks, and who's told when phones come, go or link.
    pub fn answer_with(&self, handler: Handler, changed: Arc<dyn Fn() + Send + Sync>) {
        *self.0.handler.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(handler);
        *self.0.changed.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(changed);
    }

    pub fn has_phones(&self) -> bool {
        !lock(&self.0.kept).devices.is_empty()
    }

    pub fn phones(&self) -> Vec<Seat> {
        let live = lock(&self.0.live);
        lock(&self.0.kept)
            .devices
            .iter()
            .map(|device| {
                let now = live.get(&device.id);
                let direct = now.is_some_and(|now| !now.links.is_empty());
                Seat { device: device.clone(), here: direct || now.is_some_and(|now| now.asked.is_some_and(|at| at.elapsed() < WATCHES_FOR)), direct }
            })
            .collect()
    }

    /// Tells phones that something happened here.
    pub fn happened(&self, name: &str, payload: Value) {
        if self.0.events.receiver_count() > 0 {
            let _ = self.0.events.send(Arc::new(Happened { name: name.to_string(), payload }));
        }
    }

    /// Listens for linked phones. Fine to call again when it's already listening.
    pub async fn start(&self) -> Result<(), CompanionError> {
        self.open_endpoint().await?;
        let mut net = self.0.net.lock().await;
        if net.is_some() {
            return Ok(());
        }
        let relays: Vec<String> = RELAYS.iter().map(|relay| relay.to_string()).collect();
        let (connected, mut arriving) = Net::connect(self.0.keys.clone(), &relays).await.map_err(CompanionError::other)?;
        *net = Some(Arc::new(connected));
        let listening = {
            let desk = self.clone();
            tokio::spawn(async move {
                while let Some(arrived) = arriving.next().await {
                    if let ClientNotification::Event { event, .. } = arrived {
                        desk.arrived(&event);
                    }
                }
            })
        };
        let telling = {
            let desk = self.clone();
            let events = self.0.events.subscribe();
            tokio::spawn(async move { desk.tell_through_relays(events).await })
        };
        let tending = {
            let desk = self.clone();
            tokio::spawn(async move { desk.tend().await })
        };
        lock(&self.0.running).extend([listening, telling, tending]);
        Ok(())
    }

    pub async fn stop(&self) {
        for task in lock(&self.0.running).drain(..) {
            task.abort();
        }
        if let Some(net) = self.0.net.lock().await.take() {
            net.shutdown().await;
        }
        if let Some((endpoint, _)) = self.0.endpoint.lock().await.take() {
            endpoint.close().await;
        }
        lock(&self.0.live).clear();
    }

    /// A new code to scan (the one before stops working).
    pub async fn new_code(&self) -> Result<LinkCode, CompanionError> {
        self.start().await?;
        let secret = secret_text();
        let works_until = now_ms() + CODE_LASTS.as_millis() as i64;
        *lock(&self.0.code) = Some((secret.clone(), works_until));
        let text = CodeText { k: self.0.keys.public_key().to_hex(), s: secret, n: self.0.name.clone() };
        let link = format!("{LINK_PREFIX}{}", URL_SAFE_NO_PAD.encode(serde_json::to_vec(&text).map_err(CompanionError::other)?));
        let code = crate::hosting::phones::code(&link).ok_or_else(|| CompanionError::Other("The code couldn't be drawn.".into()))?;
        Ok(LinkCode { link, size: code.size, path: code.path, works_until })
    }

    /// The code on screen stops working.
    pub fn forget_code(&self) {
        *lock(&self.0.code) = None;
    }

    /// Unlinks a phone: it's cut off now, and can't come back without a new code.
    pub async fn unlink(&self, id: &str) {
        let gone = {
            let mut kept = lock(&self.0.kept);
            let gone = kept.devices.iter().position(|device| device.id == id).map(|index| kept.devices.remove(index));
            let _ = save_private(&self.0.path, &*kept);
            gone
        };
        let Some(gone) = gone else {
            return;
        };
        self.0.tunnel_keys.forbid(&gone.fingerprint);
        if let Some(live) = lock(&self.0.live).remove(id) {
            for link in live.links {
                link.close();
            }
        }
        self.send(id, &Wire::Unlinked {}).await;
        self.note_change();
    }

    /// How to reach this computer, for tests that have no relays.
    #[cfg(test)]
    pub(super) async fn offer(&self) -> Offer {
        self.open_endpoint().await.unwrap();
        self.0.endpoint.lock().await.as_ref().unwrap().0.offer()
    }

    #[cfg(test)]
    pub(super) fn public_key(&self) -> String {
        self.0.keys.public_key().to_hex()
    }

    fn note_change(&self) {
        let told = self.0.changed.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        if let Some(told) = told {
            told();
        }
    }

    async fn open_endpoint(&self) -> Result<(), CompanionError> {
        let mut slot = self.0.endpoint.lock().await;
        if slot.is_some() {
            return Ok(());
        }
        let port = lock(&self.0.kept).port;
        let endpoint = Arc::new(Endpoint::open_at((self.0.options)(), self.0.tunnel_keys.clone(), port).await.map_err(CompanionError::other)?);
        {
            // The same port next time, so a phone at home finds this computer straight away.
            let mut kept = lock(&self.0.kept);
            if kept.port == 0 {
                kept.port = endpoint.port();
            }
            let _ = save_private(&self.0.path, &*kept);
        }
        *slot = Some((endpoint.clone(), tunnel::lan_address()));
        let desk = self.clone();
        tokio::spawn(async move {
            while let Some(link) = endpoint.accept().await {
                let desk = desk.clone();
                tokio::spawn(async move { desk.serve(link).await });
            }
        });
        Ok(())
    }

    /// Keeps the outside address alive, and finds the new one when the computer changes network.
    async fn tend(&self) {
        let mut round = 0u32;
        loop {
            tokio::time::sleep(Duration::from_secs(25)).await;
            round = round.wrapping_add(1);
            let moved = {
                let slot = self.0.endpoint.lock().await;
                match slot.as_ref() {
                    Some((endpoint, at)) => {
                        endpoint.keep_address();
                        // Its lease on the router's opening lasts an hour.
                        if round % 100 == 0 {
                            endpoint.renew().await;
                        }
                        *at != tunnel::lan_address()
                    }
                    None => true,
                }
            };
            if moved {
                if let Some((endpoint, _)) = self.0.endpoint.lock().await.take() {
                    endpoint.close().await;
                }
                let _ = self.open_endpoint().await;
            }
        }
    }

    fn device_with(&self, fingerprint: &str) -> Option<Device> {
        lock(&self.0.kept).devices.iter().find(|device| device.fingerprint.eq_ignore_ascii_case(fingerprint)).cloned()
    }

    fn is_linked(&self, id: &str) -> bool {
        lock(&self.0.kept).devices.iter().any(|device| device.id == id)
    }

    /// A phone's direct link, until it closes.
    async fn serve(&self, link: Link) {
        let Some(device) = link.peer_fingerprint().and_then(|fingerprint| self.device_with(&fingerprint)) else {
            link.close();
            return;
        };
        {
            let mut live = lock(&self.0.live);
            live.entry(device.id.clone()).or_insert_with(|| Live { links: Vec::new(), asked: None }).links.push(link.clone());
        }
        self.saw(&device.id);
        self.note_change();
        while let Some((mut send, mut recv)) = link.next_stream().await {
            let (desk, id) = (self.clone(), device.id.clone());
            tokio::spawn(async move {
                if !desk.is_linked(&id) {
                    return;
                }
                match recv.read_u8().await {
                    Ok(tunnel::HELLO) => {
                        let _ = send.write_u8(tunnel::VERSION).await;
                        let _ = send.shutdown().await;
                    }
                    Ok(CALL) => {
                        let mut asked = Vec::new();
                        if recv.take(MAX_CALL as u64).read_to_end(&mut asked).await.is_ok() {
                            let answer = desk.answer(&id, &asked).await;
                            let _ = send.write_all(&answer).await;
                            let _ = send.shutdown().await;
                        }
                    }
                    Ok(EVENTS) => {
                        let mut events = desk.0.events.subscribe();
                        loop {
                            let event = match events.recv().await {
                                Ok(event) => event,
                                // It fell behind: told to look at everything again.
                                Err(broadcast::error::RecvError::Lagged(_)) => Arc::new(Happened { name: "missed".into(), payload: Value::Null }),
                                Err(broadcast::error::RecvError::Closed) => return,
                            };
                            let Ok(bytes) = serde_json::to_vec(&*event) else {
                                continue;
                            };
                            if send.write_u32(bytes.len() as u32).await.is_err() || send.write_all(&bytes).await.is_err() || send.flush().await.is_err() {
                                return;
                            }
                        }
                    }
                    _ => {}
                }
            });
        }
        let gone = link.remote();
        if let Some(live) = lock(&self.0.live).get_mut(&device.id) {
            live.links.retain(|known| known.remote() != gone);
        }
        self.saw(&device.id);
        self.note_change();
    }

    fn saw(&self, id: &str) {
        let mut kept = lock(&self.0.kept);
        if let Some(device) = kept.devices.iter_mut().find(|device| device.id == id) {
            device.last_seen = now_ms();
            let _ = save_private(&self.0.path, &*kept);
        }
    }

    async fn answer(&self, id: &str, asked: &[u8]) -> Vec<u8> {
        let handler = self.0.handler.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        let answer = match (serde_json::from_slice::<Ask>(asked), handler) {
            (Ok(ask), _) if ask.m == "computer" => Answer::Ok(serde_json::json!({ "name": self.0.name, "version": env!("CARGO_PKG_VERSION") })),
            (Ok(ask), Some(handler)) => match handler(id.to_string(), ask.m, ask.p).await {
                Ok(value) => Answer::Ok(value),
                Err(message) => Answer::Error(message),
            },
            _ => Answer::Error("Wisp on your computer didn't understand that. Update it and try again.".into()),
        };
        serde_json::to_vec(&answer).unwrap_or_default()
    }

    async fn send(&self, to: &str, wire: &Wire) {
        let net = self.0.net.lock().await.clone();
        let (Some(net), Ok(to)) = (net, PublicKey::from_hex(to)) else {
            return;
        };
        if let Ok(text) = serde_json::to_string(wire)
            && let Ok(event) = social::wrap_text(&self.0.keys, &to, KIND, text, LASTS)
        {
            let _ = net.publish(&event).await;
        }
    }

    /// Something from the relays.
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
        let desk = self.clone();
        match wire {
            Wire::Hello(hello) => {
                tokio::spawn(async move { desk.greet(from, hello).await });
            }
            Wire::Call { id, part, parts, data } if self.is_linked(&from) => {
                self.asked(&from);
                let Some(asked) = lock(&self.0.gathering).take(&from, &id, part, parts, data) else {
                    return;
                };
                tokio::spawn(async move {
                    let answer = desk.answer(&from, &asked).await;
                    let pieces = pieces(&pack(&answer));
                    let parts = pieces.len() as u32;
                    for (part, data) in pieces.into_iter().enumerate() {
                        desk.send(&from, &Wire::Reply { id: id.clone(), part: part as u32, parts, data }).await;
                    }
                });
            }
            // Said before this phone was linked again, it's about the last time.
            Wire::Unlinked {} if self.phones().iter().any(|phone| phone.device.id == from && phone.device.linked_at <= opened.at) => {
                tokio::spawn(async move { desk.unlink(&from).await });
            }
            _ => {}
        }
    }

    fn asked(&self, id: &str) {
        let first = {
            let mut live = lock(&self.0.live);
            let live = live.entry(id.to_string()).or_insert_with(|| Live { links: Vec::new(), asked: None });
            let first = live.links.is_empty() && live.asked.is_none_or(|at| at.elapsed() > WATCHES_FOR);
            live.asked = Some(Instant::now());
            first
        };
        if first {
            self.saw(id);
            self.note_change();
        }
    }

    /// A phone says it's here: links it when it has the code's secret, and tells it how to reach
    /// this computer.
    async fn greet(&self, from: String, hello: Hello) {
        let Hello { id, secret, name, model, offer, fingerprint } = hello;
        let right = secret.is_some_and(|secret| {
            let mut code = lock(&self.0.code);
            let right = code.as_ref().is_some_and(|(known, until)| *known == secret && now_ms() < *until);
            if right {
                // It works once.
                *code = None;
            }
            right
        });
        if !right && !self.is_linked(&from) {
            self.send(&from, &Wire::Welcome { id, name: self.0.name.clone(), offer: None, unknown: true }).await;
            return;
        }
        self.link(&from, &name, &model, &fingerprint);
        let ours = {
            let slot = self.0.endpoint.lock().await;
            slot.as_ref().map(|(endpoint, _)| {
                if let Some(theirs) = &offer {
                    endpoint.punch(theirs);
                }
                endpoint.offer()
            })
        };
        self.asked(&from);
        self.send(&from, &Wire::Welcome { id, name: self.0.name.clone(), offer: ours, unknown: false }).await;
        if right {
            self.note_change();
        }
    }

    /// Remembers a phone (or what's new about one it knows).
    pub(super) fn link(&self, id: &str, name: &str, model: &str, fingerprint: &str) {
        let mut kept = lock(&self.0.kept);
        let now = now_ms();
        let (name, model) = (short(name, 40), short(model, 40));
        match kept.devices.iter_mut().find(|device| device.id == id) {
            Some(device) => {
                if device.fingerprint != fingerprint {
                    self.0.tunnel_keys.forbid(&device.fingerprint);
                }
                device.name = name;
                device.model = model;
                device.fingerprint = fingerprint.to_string();
                device.last_seen = now;
            }
            None => kept.devices.push(Device { id: id.to_string(), name, model, fingerprint: fingerprint.to_string(), linked_at: now, last_seen: now }),
        }
        self.0.tunnel_keys.allow(fingerprint);
        let _ = save_private(&self.0.path, &*kept);
    }

    /// Phones on the relays hear what happened a little later, together, and without the
    /// console's lines (they read those when they look).
    async fn tell_through_relays(&self, mut events: broadcast::Receiver<Arc<Happened>>) {
        loop {
            let Ok(first) = events.recv().await else {
                continue;
            };
            let mut happened = vec![first];
            tokio::time::sleep(TOLD_EVERY).await;
            while let Ok(more) = events.try_recv() {
                happened.push(more);
            }
            let watching: Vec<String> = lock(&self.0.live).iter().filter(|(_, live)| live.links.is_empty() && live.asked.is_some_and(|at| at.elapsed() < WATCHES_FOR)).map(|(id, _)| id.clone()).collect();
            if watching.is_empty() {
                continue;
            }
            happened.retain(|event| event.payload.get("kind").and_then(Value::as_str) != Some("lines"));
            let mut told: Vec<&Happened> = Vec::new();
            for event in &happened {
                // Only the last word on how far a start has got.
                told.retain(|known| *known != &**event && !(is_progress(known) && is_progress(event)));
                told.push(event);
            }
            if told.is_empty() {
                continue;
            }
            let data = pack(&serde_json::to_vec(&told).unwrap_or_default());
            if data.len() > PART {
                continue;
            }
            for id in watching {
                self.send(&id, &Wire::Events { data: data.clone() }).await;
            }
        }
    }
}

fn is_progress(event: &Happened) -> bool {
    event.payload.get("kind").and_then(Value::as_str) == Some("progress")
}

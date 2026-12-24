//! Signing in with the Microsoft account that owns Minecraft: Java Edition.
//!
//! The browser does the signing in (Wisp never sees the password) and comes back to a door on this
//! computer with a code. The code becomes a Microsoft token, that one an Xbox token, then one for
//! Minecraft's services, and at the end the token the game plays with. Mojang only lets apps it has
//! approved through that last door, so until it approves Wisp every sign-in ends at
//! `Problem::NotApproved`.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand_core::{OsRng, RngCore};
use reqwest::{Client, StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;

use crate::launch::hex;

const SCOPE: &str = "XboxLive.signin offline_access";
/// How long the page in the browser may stay open.
const BROWSER_WAIT: Duration = Duration::from_secs(10 * 60);
const ANSWER_WAIT: Duration = Duration::from_secs(20);
/// A game started with a token should be able to join servers for a good while.
const RENEW_BEFORE_MS: i64 = 6 * 60 * 60 * 1000;

/// Where each step happens; tests put a pretend one in their place.
#[derive(Debug, Clone)]
pub struct Services {
    pub microsoft: String,
    pub xbox: String,
    pub xbox_pass: String,
    pub minecraft: String,
}

impl Default for Services {
    fn default() -> Self {
        Self {
            microsoft: "https://login.microsoftonline.com/consumers/oauth2/v2.0".into(),
            xbox: "https://user.auth.xboxlive.com".into(),
            xbox_pass: "https://xsts.auth.xboxlive.com".into(),
            minecraft: "https://api.minecraftservices.com".into(),
        }
    }
}

/// Someone signed in: who they are in Minecraft, and what keeps them signed in. Never logged.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub name: String,
    /// 32 hex digits.
    pub uuid: String,
    /// Gets new tokens from Microsoft without asking the player again.
    pub refresh: String,
    /// What the game plays with, until `until` (milliseconds).
    pub token: String,
    pub until: i64,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Session").field("name", &self.name).field("uuid", &self.uuid).field("until", &self.until).finish_non_exhaustive()
    }
}

/// How far a sign-in is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    /// Waiting for the page in the browser.
    Browser,
    /// They're back: asking Xbox who they are.
    Xbox,
    /// Asking Mojang for the game.
    Minecraft,
}

/// Why a sign-in stopped, in words for the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "kebab-case")]
pub enum Problem {
    #[error("The sign-in was cancelled.")]
    Cancelled,
    #[error("The sign-in page waited ten minutes without an answer. Try again when you're ready.")]
    TimedOut,
    #[error("Your account is fine. Microsoft signed you in, but Mojang hasn't approved Wisp yet, and only Mojang can open that last door.")]
    NotApproved,
    #[error("This copy of Wisp isn't registered with Microsoft, so it can't sign you in.")]
    NotRegistered,
    #[error("This Microsoft account has no Xbox profile yet. Sign in once at minecraft.net to make one, then try again.")]
    NoXbox,
    #[error("Xbox still needs you to accept its terms. Sign in once at xbox.com, then try again.")]
    XboxTerms,
    #[error("Xbox isn't available in this account's country, and Minecraft signs in through Xbox.")]
    Country,
    #[error("Xbox needs this account's age confirmed first. Sign in at xbox.com and follow the steps there.")]
    Age,
    #[error("This is a child account. An adult has to add it to a Microsoft family before it can play.")]
    Child,
    #[error("Xbox has blocked this account.")]
    Blocked,
    #[error("This Microsoft account doesn't own Minecraft: Java Edition. If you bought it with another one, sign in with that.")]
    NoGame,
    #[error("This account owns Minecraft but has no player name yet. Pick one at minecraft.net, then sign in again.")]
    NoName,
    #[error("That sign-in ran out. Sign in again with Microsoft.")]
    Expired,
    #[error("Wisp couldn't reach Microsoft. Check your internet connection and try again.")]
    Offline,
    #[error("Microsoft or Mojang can't answer right now. Try again in a few minutes.")]
    Busy,
}

impl Problem {
    /// It may well work later without the player doing anything.
    pub fn passes(self) -> bool {
        matches!(self, Problem::Offline | Problem::Busy)
    }
}

/// A sign-in on its way: the page to open, and the door it comes back to.
pub struct SignIn {
    app: String,
    services: Services,
    doors: Vec<TcpListener>,
    port: u16,
    state: String,
    verifier: String,
}

impl SignIn {
    /// `app` is the client ID Wisp is registered under with Microsoft.
    pub async fn begin(app: &str, services: Services) -> std::io::Result<Self> {
        let (doors, port) = open_doors().await?;
        Ok(Self { app: app.to_string(), services, doors, port, state: random(), verifier: random() })
    }

    /// The page to open in the browser.
    pub fn page(&self) -> String {
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(self.verifier.as_bytes()));
        let back = self.back();
        let asked = form(&[
            ("client_id", &self.app),
            ("response_type", "code"),
            ("redirect_uri", &back),
            ("response_mode", "query"),
            ("scope", SCOPE),
            ("state", &self.state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            // Someone with several accounts picks the one that owns Minecraft.
            ("prompt", "select_account"),
        ]);
        format!("{}/authorize?{asked}", self.services.microsoft)
    }

    /// Microsoft ignores the port of a localhost address, so `http://localhost` is registered.
    fn back(&self) -> String {
        format!("http://localhost:{}", self.port)
    }

    /// Waits for the browser to come back, then goes through every door up to the game's.
    pub async fn finish(self, client: &Client, on_stage: impl Fn(Stage)) -> Result<Session, Problem> {
        on_stage(Stage::Browser);
        let code = tokio::time::timeout(BROWSER_WAIT, self.browser()).await.map_err(|_| Problem::TimedOut)??;
        on_stage(Stage::Xbox);
        let back = self.back();
        let microsoft = microsoft_token(
            client,
            &self.services,
            &[("client_id", &self.app), ("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", &back), ("code_verifier", &self.verifier), ("scope", SCOPE)],
        )
        .await?;
        into_the_game(client, &self.services, microsoft, on_stage).await
    }

    async fn browser(&self) -> Result<String, Problem> {
        // Browsers open spare connections that never say anything, so one visit can't hold up another.
        let mut visits: JoinSet<Option<Result<String, Problem>>> = JoinSet::new();
        loop {
            tokio::select! {
                visit = accept(&self.doors) => match visit {
                    Ok(stream) => { visits.spawn(answer(stream, self.state.clone())); }
                    Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
                },
                done = visits.join_next(), if !visits.is_empty() => {
                    if let Some(Ok(Some(came_back))) = done {
                        return came_back;
                    }
                }
            }
        }
    }
}

/// Keeps a signed-in player ready to play: the same session while its token lasts, else a new one.
/// Without internet the old one still plays singleplayer, so only a real refusal is a problem.
pub async fn ready(client: &Client, app: Option<&str>, services: &Services, session: &Session, now: i64) -> Result<Session, Problem> {
    let Some(app) = app.filter(|_| session.until - now < RENEW_BEFORE_MS) else {
        return Ok(session.clone());
    };
    match renew(client, app, services, session).await {
        Err(problem) if problem.passes() => Ok(session.clone()),
        other => other,
    }
}

async fn renew(client: &Client, app: &str, services: &Services, session: &Session) -> Result<Session, Problem> {
    let microsoft = microsoft_token(client, services, &[("client_id", app), ("grant_type", "refresh_token"), ("refresh_token", &session.refresh), ("scope", SCOPE)]).await?;
    into_the_game(client, services, microsoft, |_| {}).await
}

// ── The way back from the browser ──

/// `localhost` is 127.0.0.1 to some browsers and ::1 to others, so both listen on one port.
async fn open_doors() -> std::io::Result<(Vec<TcpListener>, u16)> {
    for _ in 0..8 {
        let door = TcpListener::bind("127.0.0.1:0").await?;
        let port = door.local_addr()?.port();
        match TcpListener::bind(("::1", port)).await {
            Ok(other) => return Ok((vec![door, other], port)),
            // Another program has that port there: the browser could end up with it.
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {}
            // No IPv6 on this computer.
            Err(_) => return Ok((vec![door], port)),
        }
    }
    Err(std::io::ErrorKind::AddrInUse.into())
}

async fn accept(doors: &[TcpListener]) -> std::io::Result<TcpStream> {
    let (stream, _) = match doors {
        [one, other, ..] => tokio::select! { visit = one.accept() => visit?, visit = other.accept() => visit? },
        [one] => one.accept().await?,
        [] => std::future::pending().await,
    };
    Ok(stream)
}

/// Answers one visit. Some once it's the sign-in coming back.
async fn answer(mut stream: TcpStream, state: String) -> Option<Result<String, Problem>> {
    let target = tokio::time::timeout(Duration::from_secs(10), read_target(&mut stream)).await.ok()??;
    let came_back = read_answer(&target, &state);
    let (status, title, text) = match &came_back {
        Some(Ok(_)) => ("200 OK", "You can close this page", "Wisp has it from here."),
        Some(Err(Problem::Cancelled)) => ("200 OK", "Nothing was signed in", "You can close this page and go back to Wisp."),
        Some(Err(_)) => ("200 OK", "That didn't work", "Go back to Wisp and try again."),
        None => ("404 Not Found", "Nothing here", "Go back to Wisp and try again."),
    };
    let page = page(title, text);
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        page.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(page.as_bytes()).await;
    let _ = stream.shutdown().await;
    came_back
}

/// What a request asks for: `/?code=…` of `GET /?code=… HTTP/1.1`.
async fn read_target(stream: &mut TcpStream) -> Option<String> {
    let mut read = Vec::new();
    let mut part = [0u8; 2048];
    while !read.windows(4).any(|end| end == b"\r\n\r\n") {
        let count = stream.read(&mut part).await.ok()?;
        if count == 0 || read.len() > 32 * 1024 {
            return None;
        }
        read.extend_from_slice(&part[..count]);
    }
    let head = String::from_utf8_lossy(&read);
    let mut words = head.lines().next()?.split(' ');
    (words.next()? == "GET").then(|| words.next().map(str::to_string))?
}

/// The code Microsoft sent the browser back with. None when it isn't this sign-in's answer.
fn read_answer(target: &str, state: &str) -> Option<Result<String, Problem>> {
    let address = Url::parse(&format!("http://localhost{target}")).ok()?;
    let said = |name: &str| address.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned());
    // Another page could send the browser here with a code of its own.
    if address.path() != "/" || said("state")? != state {
        return None;
    }
    if let Some(code) = said("code").filter(|code| !code.is_empty()) {
        return Some(Ok(code));
    }
    Some(Err(match said("error")?.as_str() {
        "access_denied" => Problem::Cancelled,
        "unauthorized_client" | "invalid_client" | "invalid_request" | "invalid_scope" => Problem::NotRegistered,
        _ => Problem::Busy,
    }))
}

fn page(title: &str, text: &str) -> String {
    // The code leaves the address bar as soon as the page is up.
    format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>Wisp</title><meta name=\"viewport\" content=\"width=device-width\">\
<style>html{{height:100%;background:#120e0b;color:#f4eee4;font:17px/1.5 system-ui,sans-serif}}body{{min-height:100%;margin:0;display:grid;place-content:center;text-align:center;padding:24px}}h1{{font-size:28px;margin:0 0 6px}}p{{margin:0;opacity:.7}}</style>\
<body><h1>{title}</h1><p>{text}</p><script>history.replaceState(null,'','/')</script></body></html>"
    )
}

// ── From Microsoft to the game ──

struct Microsoft {
    token: String,
    refresh: String,
}

async fn microsoft_token(client: &Client, services: &Services, asked: &[(&str, &str)]) -> Result<Microsoft, Problem> {
    // Asked once: a code only works the first time.
    let answer = client
        .post(format!("{}/token", services.microsoft))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .timeout(ANSWER_WAIT)
        .body(form(asked))
        .send()
        .await
        .map_err(|_| Problem::Offline)?;
    let status = answer.status();
    let said: Value = answer.json().await.unwrap_or_default();
    if status.is_success() {
        let part = |name: &str| said[name].as_str().filter(|part| !part.is_empty()).map(str::to_string);
        return Ok(Microsoft { token: part("access_token").ok_or(Problem::Busy)?, refresh: part("refresh_token").ok_or(Problem::Busy)? });
    }
    Err(match said["error"].as_str() {
        Some("invalid_grant" | "interaction_required" | "consent_required") => Problem::Expired,
        Some("unauthorized_client" | "invalid_client" | "invalid_request" | "invalid_scope") => Problem::NotRegistered,
        _ => Problem::Busy,
    })
}

async fn into_the_game(client: &Client, services: &Services, microsoft: Microsoft, on_stage: impl Fn(Stage)) -> Result<Session, Problem> {
    let (xbox, _) = xbox_token(
        client,
        &format!("{}/user/authenticate", services.xbox),
        &json!({
            "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={}", microsoft.token) },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT",
        }),
    )
    .await?;
    let (pass, player) = xbox_token(
        client,
        &format!("{}/xsts/authorize", services.xbox_pass),
        &json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbox] },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT",
        }),
    )
    .await?;

    on_stage(Stage::Minecraft);
    let (status, said) = ask(client.post(format!("{}/authentication/login_with_xbox", services.minecraft)).json(&json!({ "identityToken": format!("XBL3.0 x={player};{pass}") }))).await?;
    if !status.is_success() {
        // The one door only Mojang opens: "Invalid app registration, see https://aka.ms/AppRegInfo".
        return Err(if status == StatusCode::FORBIDDEN && said.contains("app registration") { Problem::NotApproved } else { Problem::Busy });
    }
    let said: Value = serde_json::from_str(&said).map_err(|_| Problem::Busy)?;
    let token = said["access_token"].as_str().filter(|token| !token.is_empty()).ok_or(Problem::Busy)?.to_string();
    let until = now_ms() + said["expires_in"].as_i64().unwrap_or(24 * 60 * 60).clamp(0, 30 * 24 * 60 * 60) * 1000;

    // Two questions that don't need each other.
    let owned = ask(client.get(format!("{}/entitlements/license?requestId={}", services.minecraft, request_id())).bearer_auth(&token));
    let profile = ask(client.get(format!("{}/minecraft/profile", services.minecraft)).bearer_auth(&token));
    let (owned, profile) = tokio::join!(owned, profile);
    let (status, said) = owned?;
    if !status.is_success() {
        return Err(Problem::Busy);
    }
    if !owns_the_game(&said) {
        return Err(Problem::NoGame);
    }
    let (status, said) = profile?;
    if status == StatusCode::NOT_FOUND {
        return Err(Problem::NoName);
    }
    if !status.is_success() {
        return Err(Problem::Busy);
    }
    let said: Value = serde_json::from_str(&said).map_err(|_| Problem::Busy)?;
    let name = said["name"].as_str().filter(|name| !name.is_empty()).ok_or(Problem::NoName)?.to_string();
    let uuid = said["id"].as_str().map(|id| id.replace('-', "").to_lowercase()).filter(|id| id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit())).ok_or(Problem::Busy)?;
    Ok(Session { name, uuid, refresh: microsoft.refresh, token, until })
}

/// Bought (`product_minecraft`), or there to play through Game Pass (`game_minecraft`).
fn owns_the_game(said: &str) -> bool {
    let said: Value = serde_json::from_str(said).unwrap_or_default();
    said["items"].as_array().is_some_and(|items| items.iter().any(|item| matches!(item["name"].as_str(), Some("product_minecraft" | "game_minecraft"))))
}

/// An Xbox token, and the player's hash that goes with it.
async fn xbox_token(client: &Client, address: &str, asked: &Value) -> Result<(String, String), Problem> {
    let (status, said) = ask(client.post(address).header("x-xbl-contract-version", "1").json(asked)).await?;
    let said: Value = serde_json::from_str(&said).unwrap_or_default();
    if !status.is_success() {
        return Err(match said["XErr"].as_u64() {
            Some(2_148_916_227) => Problem::Blocked,
            Some(2_148_916_229 | 2_148_916_238) => Problem::Child,
            Some(2_148_916_233) => Problem::NoXbox,
            Some(2_148_916_234) => Problem::XboxTerms,
            Some(2_148_916_235) => Problem::Country,
            Some(2_148_916_236 | 2_148_916_237) => Problem::Age,
            _ if status == StatusCode::UNAUTHORIZED => Problem::Expired,
            _ => Problem::Busy,
        });
    }
    let token = said["Token"].as_str().ok_or(Problem::Busy)?;
    let player = said["DisplayClaims"]["xui"][0]["uhs"].as_str().ok_or(Problem::Busy)?;
    Ok((token.to_string(), player.to_string()))
}

/// Asks up to three times: a hiccup on the way shouldn't cost a whole sign-in.
async fn ask(request: reqwest::RequestBuilder) -> Result<(StatusCode, String), Problem> {
    let mut problem = Problem::Offline;
    for again in 0..3u64 {
        tokio::time::sleep(Duration::from_millis(500 * again)).await;
        let Some(request) = request.try_clone() else {
            break;
        };
        match request.header("Accept", "application/json").timeout(ANSWER_WAIT).send().await {
            Ok(answer) if answer.status().is_server_error() => problem = Problem::Busy,
            Ok(answer) => {
                let status = answer.status();
                match answer.text().await {
                    Ok(said) => return Ok((status, said)),
                    Err(_) => problem = Problem::Offline,
                }
            }
            Err(_) => problem = Problem::Offline,
        }
    }
    Err(problem)
}

// ── Small things ──

fn form(pairs: &[(&str, &str)]) -> String {
    let mut address = Url::parse("http://localhost").expect("an address");
    address.query_pairs_mut().extend_pairs(pairs);
    address.query().unwrap_or_default().to_string()
}

fn random() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// A random UUID, as Minecraft's services want one with some questions.
fn request_id() -> String {
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let id = hex(&bytes);
    format!("{}-{}-{}-{}-{}", &id[..8], &id[8..12], &id[12..16], &id[16..20], &id[20..])
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
}

#[cfg(test)]
#[path = "microsoft/tests.rs"]
mod tests;

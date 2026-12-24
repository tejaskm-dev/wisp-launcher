//! Every step against a pretend Microsoft, Xbox and Mojang on this computer.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::*;

/// Answers by path, and keeps what it was asked.
#[derive(Clone, Default)]
struct Pretend {
    says: Arc<Mutex<HashMap<&'static str, (u16, String)>>>,
    asked: Arc<Mutex<Vec<(String, String)>>>,
}

impl Pretend {
    /// Where everything goes right.
    async fn open() -> (Self, Services) {
        let pretend = Self::default();
        pretend.say("/token", 200, json!({ "access_token": "ms", "refresh_token": "keep" }));
        pretend.say("/user/authenticate", 200, json!({ "Token": "xbox", "DisplayClaims": { "xui": [{ "uhs": "hash" }] } }));
        pretend.say("/xsts/authorize", 200, json!({ "Token": "pass", "DisplayClaims": { "xui": [{ "uhs": "hash" }] } }));
        pretend.say("/authentication/login_with_xbox", 200, json!({ "access_token": "play", "expires_in": 86400 }));
        pretend.say("/entitlements/license", 200, json!({ "items": [{ "name": "product_minecraft" }, { "name": "game_minecraft" }] }));
        pretend.say("/minecraft/profile", 200, json!({ "id": "069A79F444E94726A5BEFCA90E38AAF5", "name": "Notch" }));
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", door.local_addr().unwrap());
        let here = pretend.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = door.accept().await {
                tokio::spawn(here.clone().answer(stream));
            }
        });
        (pretend, Services { microsoft: at.clone(), xbox: at.clone(), xbox_pass: at.clone(), minecraft: at })
    }

    fn say(&self, path: &'static str, status: u16, said: Value) {
        self.says.lock().unwrap().insert(path, (status, said.to_string()));
    }

    fn asked(&self, path: &str) -> Vec<String> {
        self.asked.lock().unwrap().iter().filter(|(at, _)| at == path).map(|(_, said)| said.clone()).collect()
    }

    async fn answer(self, mut stream: TcpStream) {
        let (mut read, mut part) = (Vec::new(), [0u8; 4096]);
        let (path, body) = loop {
            let count = stream.read(&mut part).await.unwrap_or(0);
            if count == 0 {
                return;
            }
            read.extend_from_slice(&part[..count]);
            let text = String::from_utf8_lossy(&read).into_owned();
            let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
            let length = head.lines().find_map(|line| line.to_lowercase().strip_prefix("content-length:").and_then(|size| size.trim().parse::<usize>().ok())).unwrap_or(0);
            if body.len() >= length {
                let target = head.split(' ').nth(1).unwrap().to_string();
                break (target.split('?').next().unwrap().to_string(), format!("{body}\n{}", head.to_lowercase()));
            }
        };
        let (status, said) = self.says.lock().unwrap().get(path.as_str()).cloned().unwrap_or((404, "{}".into()));
        self.asked.lock().unwrap().push((path, body));
        let _ = stream.write_all(format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}", said.len()).as_bytes()).await;
    }
}

fn client() -> Client {
    Client::builder().no_proxy().build().unwrap()
}

/// What a page's address says.
fn told(page: &str, name: &str) -> String {
    Url::parse(page).unwrap().query_pairs().find(|(key, _)| key == name).unwrap().1.into_owned()
}

/// Signs in with a browser that comes back with `answer`.
async fn sign_in(services: Services, answer: &str) -> Result<Session, Problem> {
    let sign_in = SignIn::begin("wisp-app", services).await.unwrap();
    let page = sign_in.page();
    let back = format!("{}/?{answer}&state={}", told(&page, "redirect_uri"), told(&page, "state"));
    let http = client();
    let (session, _) = tokio::join!(sign_in.finish(&http, |_| {}), async { client().get(back).send().await.unwrap().text().await.unwrap() });
    session
}

fn session(until: i64) -> Session {
    Session { name: "Old".into(), uuid: "0".repeat(32), refresh: "keep".into(), token: "old".into(), until }
}

#[tokio::test]
async fn signs_in_all_the_way_to_the_game() {
    let (pretend, services) = Pretend::open().await;
    let sign_in = SignIn::begin("wisp-app", services).await.unwrap();
    let page = sign_in.page();
    assert_eq!((told(&page, "client_id"), told(&page, "code_challenge_method")), ("wisp-app".into(), "S256".into()));
    assert!(told(&page, "redirect_uri").starts_with("http://localhost:"));
    let (back, state) = (told(&page, "redirect_uri"), told(&page, "state"));

    let stages = Mutex::new(Vec::new());
    let browser = async {
        // A spare connection that says nothing, the page's icon, and someone else's code.
        let _idle = TcpStream::connect(back.trim_start_matches("http://").replace("localhost", "127.0.0.1")).await.unwrap();
        assert_eq!(client().get(format!("{back}/favicon.ico")).send().await.unwrap().status(), 404);
        assert_eq!(client().get(format!("{back}/?code=theirs&state=other")).send().await.unwrap().status(), 404);
        client().get(format!("{back}/?code=c%2B1&state={state}")).send().await.unwrap().text().await.unwrap()
    };
    let http = client();
    let (session, shown) = tokio::join!(sign_in.finish(&http, |stage| stages.lock().unwrap().push(stage)), browser);
    let session = session.unwrap();
    assert!(shown.contains("You can close this page") && !shown.contains("c+1"));
    assert_eq!(*stages.lock().unwrap(), [Stage::Browser, Stage::Xbox, Stage::Minecraft]);

    assert_eq!((session.name.as_str(), session.uuid.as_str()), ("Notch", "069a79f444e94726a5befca90e38aaf5"));
    assert_eq!((session.token.as_str(), session.refresh.as_str()), ("play", "keep"));
    assert!(session.until > now_ms() + 23 * 60 * 60 * 1000);
    assert!(!format!("{session:?}").contains("play") && !format!("{session:?}").contains("keep"), "tokens stay out of logs");

    // The code goes back with the secret whose hash the page had.
    let asked = pretend.asked("/token").remove(0);
    let asked = asked.lines().next().unwrap();
    assert!(asked.contains("code=c%2B1") && asked.contains("grant_type=authorization_code"), "{asked}");
    let verifier = asked.split('&').find_map(|part| part.strip_prefix("code_verifier=")).unwrap();
    assert_eq!(URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())), told(&page, "code_challenge"));
    assert!(pretend.asked("/user/authenticate")[0].contains("d=ms"));
    assert!(pretend.asked("/authentication/login_with_xbox")[0].contains("XBL3.0 x=hash;pass"));
    assert!(pretend.asked("/minecraft/profile")[0].contains("bearer play"));
}

#[tokio::test]
async fn stops_at_mojangs_door_until_wisp_is_approved() {
    let (pretend, services) = Pretend::open().await;
    pretend.say("/authentication/login_with_xbox", 403, json!({ "path": "/authentication/login_with_xbox", "errorMessage": "Invalid app registration, see https://aka.ms/AppRegInfo for more information" }));
    assert_eq!(sign_in(services.clone(), "code=1").await, Err(Problem::NotApproved));
    // Turned away for another reason (a blocked network, say): that isn't about Wisp.
    pretend.say("/authentication/login_with_xbox", 403, json!("The request is blocked."));
    assert_eq!(sign_in(services, "code=1").await, Err(Problem::Busy));
}

#[tokio::test]
async fn says_what_is_wrong_with_the_account() {
    let (pretend, services) = Pretend::open().await;
    pretend.say("/minecraft/profile", 404, json!({ "error": "NOT_FOUND" }));
    assert_eq!(sign_in(services.clone(), "code=1").await, Err(Problem::NoName));
    pretend.say("/entitlements/license", 200, json!({ "items": [{ "name": "product_dungeons" }] }));
    assert_eq!(sign_in(services.clone(), "code=1").await, Err(Problem::NoGame));
    for (code, problem) in [(2_148_916_233u64, Problem::NoXbox), (2_148_916_235, Problem::Country), (2_148_916_237, Problem::Age), (2_148_916_238, Problem::Child), (2_148_916_227, Problem::Blocked)] {
        pretend.say("/xsts/authorize", 401, json!({ "XErr": code, "Message": "" }));
        assert_eq!(sign_in(services.clone(), "code=1").await, Err(problem));
    }
    assert_eq!(sign_in(services.clone(), "error=access_denied").await, Err(Problem::Cancelled));
    pretend.say("/token", 400, json!({ "error": "unauthorized_client" }));
    assert_eq!(sign_in(services, "code=1").await, Err(Problem::NotRegistered));
}

#[tokio::test]
async fn a_session_is_renewed_only_when_it_runs_out() {
    let (pretend, services) = Pretend::open().await;
    let (http, now) = (client(), now_ms());
    let fresh = session(now + 20 * 60 * 60 * 1000);
    assert_eq!(ready(&http, Some("wisp-app"), &services, &fresh, now).await.unwrap(), fresh);
    assert!(pretend.asked("/token").is_empty(), "nobody was asked");

    let old = session(now - 1);
    assert_eq!(ready(&http, Some("wisp-app"), &services, &old, now).await.unwrap().token, "play");
    assert!(pretend.asked("/token")[0].contains("refresh_token=keep"));

    // Signed out from Microsoft's side: that has to be said.
    pretend.say("/token", 400, json!({ "error": "invalid_grant" }));
    assert_eq!(ready(&http, Some("wisp-app"), &services, &old, now).await, Err(Problem::Expired));
    // No internet: singleplayer still works with the old one.
    let nowhere = Services { microsoft: "http://127.0.0.1:9".into(), ..services };
    assert_eq!(ready(&http, Some("wisp-app"), &nowhere, &old, now).await.unwrap(), old);
    assert_eq!(ready(&http, None, &nowhere, &old, now).await.unwrap(), old);
}

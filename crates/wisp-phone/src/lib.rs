//! What the phone app runs on. The app's own code (Swift on iPhone, Kotlin on Android) draws and
//! moves things; everything it knows comes from here, through two C functions that carry JSON:
//! `wisp_call` asks for something and answers later, and `told` (given to `wisp_start`) hears what
//! happens. Kotlin calls the same two through `android.rs`.

mod accounts;
#[cfg(target_os = "android")]
mod android;
mod friends;
mod gamertag;
pub mod host;
mod legal;
mod update;

use std::ffi::{CStr, CString, c_char};
use std::sync::{Arc, OnceLock};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use wisp_core::companion::{Happened, Phone, Way};

use accounts::Accounts;
use friends::Friends;
use host::{Host, PHONE};

type Told = extern "C" fn(*const c_char);
type Done = extern "C" fn(u64, bool, *const c_char);

struct App {
    runtime: tokio::runtime::Runtime,
    engine: Engine,
}

static APP: OnceLock<App> = OnceLock::new();

/// The engine itself, apart from how the app reaches it.
#[derive(Clone)]
pub struct Engine {
    phone: Phone,
    accounts: Accounts,
    updates: update::Updates,
    /// The servers on this phone, where it can run any.
    host: Option<Host>,
    tell: Tell,
}

#[derive(Deserialize)]
struct Config {
    dir: String,
    name: String,
    model: String,
    /// Given where the phone can run servers itself.
    #[serde(default)]
    host: Option<host::Place>,
}

fn c_text(value: &str) -> CString {
    CString::new(value.replace('\0', "")).unwrap_or_default()
}

/// # Safety
/// `text` is a C string (or null).
unsafe fn rust_text(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: the caller gave a C string.
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

/// Starts the engine, once.
fn begin(config: &str, tell: Tell) -> bool {
    if APP.get().is_some() {
        return true;
    }
    let Ok(config) = serde_json::from_str::<Config>(config) else {
        return false;
    };
    let Ok(runtime) = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() else {
        return false;
    };
    let engine = {
        let _inside = runtime.enter();
        Engine::new(&config.dir, &config.name, &config.model, config.host, tell)
    };
    let Ok(engine) = engine else {
        return false;
    };
    APP.set(App { runtime, engine }).is_ok()
}

/// Asks for something; `done` hears whether it worked and the answer, later and from another thread.
fn request(method: String, params: String, done: impl FnOnce(bool, String) + Send + 'static) {
    let Some(app) = APP.get() else {
        done(false, "\"Wisp hasn't started.\"".into());
        return;
    };
    app.runtime.spawn(async move {
        let params = serde_json::from_str(&params).unwrap_or(Value::Null);
        // Its own task, so one that goes wrong still gets an answer.
        let answer = tokio::spawn(app.engine.clone().call(method, params)).await;
        let (ok, value) = match answer {
            Ok(Ok(value)) => (true, value),
            Ok(Err(message)) => (false, Value::String(message)),
            Err(_) => (false, Value::String("Something went wrong in Wisp. Try again.".into())),
        };
        done(ok, value.to_string());
    });
}

/// Starts the engine. Asking again changes nothing.
///
/// # Safety
/// `config` is a C string; `told` can be called from any thread for as long as the app runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wisp_start(config: *const c_char, told: Told) -> bool {
    // SAFETY: as above.
    begin(&unsafe { rust_text(config) }, Arc::new(move |event: Value| told(c_text(&event.to_string()).as_ptr())))
}

/// Asks for something; `done` hears the answer later, from another thread.
///
/// # Safety
/// `method` and `params` are C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wisp_call(id: u64, method: *const c_char, params: *const c_char, done: Done) {
    // SAFETY: as above.
    let (method, params) = unsafe { (rust_text(method), rust_text(params)) };
    request(method, params, move |ok, answer| done(id, ok, c_text(&answer).as_ptr()));
}

type Tell = Arc<dyn Fn(Value) + Send + Sync>;

fn value<T: DeserializeOwned>(params: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(params.get(name).cloned().unwrap_or(Value::Null)).map_err(|_| format!("Wisp is missing {name}."))
}

impl Engine {
    pub fn new(dir: &str, name: &str, model: &str, place: Option<host::Place>, tell: Tell) -> Result<Self, String> {
        let accounts = Accounts::new(dir, tell.clone());
        let hearing = accounts.clone();
        let telling = tell.clone();
        let phone = Phone::new(dir, name, model, move |computer, happened: Happened| {
            if hearing.heard(computer, &happened) {
                telling(json!({ "computer": computer, "name": happened.name, "payload": happened.payload }));
            }
        })
        .map_err(|error| error.to_string())?;
        accounts.know(phone.clone());
        let host = place.map(|place| Host::new(dir, place, tell.clone())).transpose()?;
        Ok(Self { phone, accounts, updates: update::Updates::new(dir), host, tell })
    }

    /// The player's computers, and last the phone itself once it has a server.
    fn computers(&self) -> Value {
        let mut all: Vec<Value> = self.phone.computers().iter().map(|computer| json!({ "id": computer.id, "name": computer.name, "linkedAt": computer.linked_at, "way": self.phone.way(&computer.id) })).collect();
        if self.host.as_ref().is_some_and(Host::used) {
            all.push(json!({ "id": PHONE, "name": "This phone", "linkedAt": 0, "way": Way::Direct }));
        }
        all.into()
    }

    fn friends(&self) -> Result<Friends, String> {
        self.accounts.current().ok_or_else(|| "Link a computer or add your gamertag first.".into())
    }

    pub async fn call(self, method: String, params: Value) -> Result<Value, String> {
        match method.as_str() {
            "computers" => Ok(self.computers()),
            // The app is on screen, or left it.
            "wake" => {
                self.phone.wake();
                self.accounts.wake().await;
                Ok(self.computers())
            }
            "sleep" => {
                self.accounts.sleep().await;
                self.phone.sleep().await;
                Ok(Value::Null)
            }
            "link" => {
                let code: String = value(&params, "code")?;
                let computer = self.phone.link(&code).await.map_err(|error| error.to_string())?;
                Ok(json!({ "id": computer.id, "name": computer.name }))
            }
            "unlink" => {
                let id: String = value(&params, "id")?;
                self.phone.unlink(&id).await;
                Ok(self.computers())
            }
            // Anything the computer does, by its own names.
            "ask" => {
                let (computer, method): (String, String) = (value(&params, "computer")?, value(&params, "method")?);
                let params = params.get("params").cloned().unwrap_or(json!({}));
                if computer == PHONE {
                    return self.host.as_ref().ok_or("This phone can't run servers.")?.call(&method, params).await;
                }
                self.phone.call(&computer, &method, params).await.map_err(|error| error.to_string())
            }
            // Android wants the app gone: servers here save and stop first.
            "stop_hosting" => {
                if let Some(host) = &self.host {
                    host.stop_all().await;
                }
                Ok(Value::Null)
            }
            // Who you can be in Friends, and becoming one of them.
            "accounts" => Ok(self.accounts.list()),
            "account" => {
                let now = self.accounts.pick(&value::<String>(&params, "computer")?).await?;
                // What's known here shows at once; the computer's own view follows.
                Ok(json!({ "accounts": self.accounts.list(), "friends": now.own_view() }))
            }
            // For who only plays on the phone: whose gamertag it is, being them, and stopping.
            "gamertag" => gamertag::look_up(&value::<String>(&params, "name")?).await,
            "make_account" => {
                let now = self.accounts.make(&value::<String>(&params, "name")?, value(&params, "face")?).await?;
                Ok(json!({ "accounts": self.accounts.list(), "friends": now.own_view() }))
            }
            "forget_account" => {
                self.accounts.unmake().await;
                Ok(self.accounts.list())
            }
            // The Friends of who you are, or of one computer's account.
            "friends" => match value::<Option<String>>(&params, "computer")? {
                Some(computer) => self.accounts.of(&computer).ok_or("That computer isn't linked any more.")?.view().await,
                None => match self.accounts.current() {
                    Some(friends) => friends.view().await,
                    None => Ok(friends::off(false)),
                },
            },
            "chat" => self.friends()?.chat(&value::<String>(&params, "conversation")?).await,
            "say" => self.friends()?.say(&value::<String>(&params, "conversation")?, &value::<String>(&params, "text")?, value(&params, "replyTo")?).await,
            "typing" => {
                self.friends()?.typing(&value::<String>(&params, "conversation")?).await;
                Ok(Value::Null)
            }
            "looking" => {
                if let Some(friends) = self.accounts.current() {
                    friends.looking(value(&params, "conversation")?);
                }
                Ok(Value::Null)
            }
            // The server an invite link is for, as it last said.
            "server_invite" => {
                let code = wisp_core::codes::normalize(&value::<String>(&params, "code")?).ok_or("That isn't a server's code.")?;
                let server = wisp_core::codes::resolve(&code, &wisp_core::social::settled_relays(&[])).await.map_err(|error| format!("Couldn't look it up: {error}"))?;
                Ok(json!({ "code": code, "server": server }))
            }
            "friend" => self.friends()?.act(&value::<String>(&params, "method")?, params.get("params").cloned().unwrap_or(json!({}))).await,
            // The privacy policy and the terms, and telling Wisp's developers about someone.
            "legal" => Ok(legal::text()),
            "report" => Ok(legal::report(&serde_json::from_value(params).map_err(|error| error.to_string())?)),
            // A newer app (Android only).
            "update" => self.updates.look(value(&params, "have")?).await,
            "update_fetch" => self.updates.fetch(&self.tell).await,
            other => Err(format!("Wisp can't do {other}.")),
        }
    }
}

/// Whether a computer can be asked something now.
fn reachable(phone: &Phone, computer: &str) -> bool {
    matches!(phone.way(computer), Way::Direct | Way::Relayed)
}

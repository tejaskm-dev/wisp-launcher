//! What the phone app runs on. The app's own code (Swift on iPhone, Kotlin on Android) draws and
//! moves things; everything it knows comes from here, through two C functions that carry JSON:
//! `wisp_call` asks for something and answers later, and `told` (given to `wisp_start`) hears what
//! happens. Kotlin calls the same two through `android.rs`.

#[cfg(target_os = "android")]
mod android;
mod friends;
mod update;

use std::ffi::{CStr, CString, c_char};
use std::sync::{Arc, OnceLock};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use wisp_core::companion::{Happened, Phone, Way};

use friends::Friends;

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
    friends: Friends,
    updates: update::Updates,
    tell: Tell,
}

#[derive(Deserialize)]
struct Config {
    dir: String,
    name: String,
    model: String,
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
        Engine::new(&config.dir, &config.name, &config.model, tell)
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
    pub fn new(dir: &str, name: &str, model: &str, tell: Tell) -> Result<Self, String> {
        let friends = Friends::new(dir, tell.clone());
        let hearing = friends.clone();
        let telling = tell.clone();
        let phone = Phone::new(dir, name, model, move |computer, happened: Happened| {
            hearing.heard(computer, &happened);
            telling(json!({ "computer": computer, "name": happened.name, "payload": happened.payload }));
        })
        .map_err(|error| error.to_string())?;
        friends.know(phone.clone());
        Ok(Self { phone, friends, updates: update::Updates::new(dir), tell })
    }

    fn computers(&self) -> Value {
        self.phone.computers().iter().map(|computer| json!({ "id": computer.id, "name": computer.name, "linkedAt": computer.linked_at, "way": self.phone.way(&computer.id) })).collect()
    }

    pub async fn call(self, method: String, params: Value) -> Result<Value, String> {
        match method.as_str() {
            "computers" => Ok(self.computers()),
            // The app is on screen, or left it.
            "wake" => {
                self.phone.wake();
                self.friends.wake().await;
                Ok(self.computers())
            }
            "sleep" => {
                self.friends.sleep().await;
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
                if self.phone.computers().is_empty() {
                    self.friends.forget().await;
                }
                Ok(self.computers())
            }
            // Anything the computer does, by its own names.
            "ask" => {
                let (computer, method): (String, String) = (value(&params, "computer")?, value(&params, "method")?);
                self.phone.call(&computer, &method, params.get("params").cloned().unwrap_or(json!({}))).await.map_err(|error| error.to_string())
            }
            "friends" => self.friends.view().await,
            "chat" => self.friends.chat(&value::<String>(&params, "conversation")?).await,
            "say" => self.friends.say(&value::<String>(&params, "conversation")?, &value::<String>(&params, "text")?, value(&params, "replyTo")?).await,
            "typing" => {
                self.friends.typing(&value::<String>(&params, "conversation")?).await;
                Ok(Value::Null)
            }
            "looking" => {
                self.friends.looking(value(&params, "conversation")?);
                Ok(Value::Null)
            }
            "friend" => self.friends.act(&value::<String>(&params, "method")?, params.get("params").cloned().unwrap_or(json!({}))).await,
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

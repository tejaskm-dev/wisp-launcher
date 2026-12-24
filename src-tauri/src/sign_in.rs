//! Signing in with Microsoft (`wisp_core::microsoft`): opens the browser, says how far it is, and
//! keeps the player ready to play.

use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{Mutex, oneshot};
use wisp_core::accounts::{Account, AccountKind};
use wisp_core::applog::Category;
use wisp_core::microsoft::{self, Problem, Services, SignIn, Stage};

use crate::{Network, Paths, SyncMutex, is_one, logs, now_ms, social};

/// What Wisp is registered as with Microsoft. It isn't a secret, but every copy that has it answers
/// for Wisp, so tester builds, where offline accounts are on, go without.
fn app_id() -> Option<String> {
    if is_one(option_env!("WISP_TESTER")) {
        return None;
    }
    let given = if cfg!(debug_assertions) { std::env::var("WISP_MICROSOFT_CLIENT_ID").ok() } else { None };
    given.or_else(|| option_env!("WISP_MICROSOFT_CLIENT_ID").map(str::to_string)).map(|id| id.trim().to_string()).filter(|id| !id.is_empty())
}

#[derive(Default)]
pub struct SignInState {
    /// Dropping it ends the sign-in on its way.
    going: SyncMutex<Option<oneshot::Sender<()>>>,
    /// Two games started together renew a sign-in once.
    renewing: Mutex<()>,
}

/// How far a sign-in is, with the page in case the browser didn't open.
#[derive(Clone, serde::Serialize)]
pub struct Progress {
    stage: Stage,
    page: String,
}

/// Why it stopped: `kind` for what to offer next, `message` for the player.
#[derive(serde::Serialize)]
pub struct Stopped {
    kind: Option<Problem>,
    message: String,
}

impl From<Problem> for Stopped {
    fn from(problem: Problem) -> Self {
        Self { kind: Some(problem), message: problem.to_string() }
    }
}

/// Whether this copy of Wisp can sign in with Microsoft at all.
#[tauri::command]
pub fn can_sign_in() -> bool {
    app_id().is_some()
}

/// Opens Microsoft's page in the browser and waits for the player to come back signed in.
#[tauri::command]
pub async fn sign_in_with_microsoft(on_progress: Channel<Progress>, app: AppHandle, state: State<'_, SignInState>, network: State<'_, Network>, paths: State<'_, Paths>) -> Result<Account, Stopped> {
    let id = app_id().ok_or(Problem::NotRegistered)?;
    let (stop, stopped) = oneshot::channel();
    // One at a time: starting again leaves the earlier page behind.
    *state.going.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(stop);
    let sign_in = SignIn::begin(&id, Services::default())
        .await
        .map_err(|error| Stopped { kind: None, message: format!("Wisp couldn't get ready for the browser to come back: {error}") })?;
    let page = sign_in.page();
    if let Err(error) = app.opener().open_url(&page, None::<&str>) {
        logs::info(Category::Accounts, "accounts", &format!("The browser didn't open for signing in: {error}"));
    }
    let told = |stage| {
        let _ = on_progress.send(Progress { stage, page: page.clone() });
    };
    let done = tokio::select! {
        done = sign_in.finish(&network.client, told) => done,
        _ = stopped => Err(Problem::Cancelled),
    };
    // They're in the browser: what happened shows in Wisp.
    if !matches!(done, Err(Problem::Cancelled))
        && let Some(window) = app.get_webview_window("main")
    {
        let _ = window.set_focus();
    }
    let session = done.inspect_err(|problem| logs::info(Category::Accounts, "accounts", &format!("Signing in with Microsoft stopped: {problem}")))?;
    let account = paths.accounts().sign_in(session).map_err(|error| Stopped { kind: None, message: error.to_string() })?;
    logs::info(Category::Accounts, "accounts", &format!("Signed in as \"{}\"", account.name));
    // Friends find you by the name you play as now.
    social::file_card_soon(&app);
    Ok(account)
}

#[tauri::command]
pub fn cancel_microsoft_sign_in(state: State<'_, SignInState>) {
    state.going.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
}

/// An account as it's about to play, and the token the game plays with (none for offline ones).
pub async fn ready_to_play(app: &AppHandle, account: Account) -> Result<(Account, Option<String>), String> {
    if account.kind != AccountKind::Microsoft {
        return Ok((account, None));
    }
    let state = app.state::<SignInState>();
    let _one = state.renewing.lock().await;
    let accounts = app.state::<Paths>().accounts();
    let session = accounts.session(&account.id).ok_or_else(|| Problem::Expired.to_string())?;
    let ready = microsoft::ready(&app.state::<Network>().client, app_id().as_deref(), &Services::default(), &session, now_ms())
        .await
        .map_err(|problem| problem.to_string())?;
    if ready != session {
        accounts.keep_session(ready.clone()).map_err(|error| error.to_string())?;
    }
    Ok((Account { name: ready.name, ..account }, Some(ready.token)))
}

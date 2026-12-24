//! Who the player is in Friends. Every computer has a Friends account of its own, so a phone linked
//! to several has as many. It's one of them at a time: the one that was picked, and it stays that
//! one while its computer is off. The others are kept up to date by their computers, each with
//! friends, chats and messages of its own.
//!
//! Someone who only plays on the phone has an account that is the phone's own. It goes by the
//! phone's id, the one its servers go by too.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as SyncMutex, MutexGuard, OnceLock, atomic::{AtomicBool, Ordering}};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wisp_core::companion::{Happened, Phone};

use crate::{Tell, friends::Friends, host::PHONE};

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    /// The computer whose account was picked.
    picked: Option<String>,
}

struct Inner {
    dir: PathBuf,
    tell: Tell,
    phone: OnceLock<Phone>,
    all: SyncMutex<HashMap<String, Friends>>,
    kept: SyncMutex<Kept>,
    awake: AtomicBool,
    /// The phone has an account of its own.
    own: AtomicBool,
}

#[derive(Clone)]
pub struct Accounts(Arc<Inner>);

fn lock<T>(mutex: &SyncMutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What a computer says about its own Friends, as opposed to its servers.
fn about_friends(name: &str) -> bool {
    matches!(name, "social" | "chat" | "typing" | "server-chats")
}

impl Accounts {
    pub fn new(dir: &str, tell: Tell) -> Self {
        let dir = PathBuf::from(dir);
        let kept = std::fs::read(dir.join("account.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        let own = AtomicBool::new(dir.join("accounts").join(PHONE).join("social").exists());
        Self(Arc::new(Inner { dir, tell, phone: OnceLock::new(), all: SyncMutex::default(), kept: SyncMutex::new(kept), awake: AtomicBool::new(false), own }))
    }

    pub fn know(&self, phone: Phone) {
        let computers = self.0.phone.get_or_init(|| phone).computers();
        // Before there were several accounts, the only one was kept in the app's own folder. With
        // one computer it's that one's; with more, whoever has the same key takes it over later.
        if let [only] = computers.as_slice() {
            let place = self.place(&only.id);
            if !place.exists() {
                take_over(&self.0.dir, &place);
            }
        }
        for computer in computers {
            self.of(&computer.id);
        }
    }

    fn place(&self, computer: &str) -> PathBuf {
        self.0.dir.join("accounts").join(computer.chars().filter(char::is_ascii_alphanumeric).collect::<String>())
    }

    /// Whose accounts there are: the linked computers' in the order they were linked, and last the
    /// phone's own.
    fn linked(&self) -> Vec<String> {
        let computers = self.0.phone.get().map(Phone::computers).unwrap_or_default().into_iter().map(|computer| computer.id);
        computers.chain(self.0.own.load(Ordering::SeqCst).then(|| PHONE.to_string())).collect()
    }

    /// A linked computer's account, or the phone's own.
    pub fn of(&self, computer: &str) -> Option<Friends> {
        if !self.linked().iter().any(|known| known == computer) {
            return None;
        }
        let mut all = lock(&self.0.all);
        Some(
            all.entry(computer.to_string())
                .or_insert_with(|| {
                    let (accounts, id) = (self.clone(), computer.to_string());
                    // Only the account you are is on screen. The rest only say that they changed.
                    let tell: Tell = Arc::new(move |event: Value| {
                        let typing = event["name"] == "typing";
                        if accounts.now().as_deref() == Some(id.as_str()) {
                            accounts.tend(&id);
                            (accounts.0.tell)(event);
                        }
                        if !typing {
                            accounts.changed();
                        }
                    });
                    if computer == PHONE {
                        return Friends::new_own(&self.place(computer), tell);
                    }
                    let friends = Friends::new(&self.place(computer), Some(self.0.dir.clone()), tell);
                    if let Some(phone) = self.0.phone.get() {
                        friends.know(phone.clone(), computer);
                    }
                    friends
                })
                .clone(),
        )
    }

    /// The computer whose account you are. One that was picked stays; before that it's the first
    /// computer that has Friends on.
    pub fn now(&self) -> Option<String> {
        let linked = self.linked();
        let picked = lock(&self.0.kept).picked.clone();
        if let Some(picked) = picked.filter(|picked| linked.contains(picked)) {
            return Some(picked);
        }
        let all = lock(&self.0.all);
        let on = linked.iter().find(|computer| all.get(*computer).is_some_and(Friends::on));
        on.or(linked.first()).cloned()
    }

    pub fn current(&self) -> Option<Friends> {
        self.of(&self.now()?)
    }

    /// Who you are can change without being picked: the first computer's Friends went on, say.
    fn tend(&self, computer: &str) {
        let waiting = self.0.awake.load(Ordering::SeqCst).then(|| self.of(computer)).flatten().filter(|friends| !friends.is_awake());
        if let (Some(friends), Ok(runtime)) = (waiting, tokio::runtime::Handle::try_current()) {
            runtime.spawn(async move { friends.wake().await });
        }
    }

    fn changed(&self) {
        (self.0.tell)(json!({ "name": "accounts", "payload": null }));
    }

    /// Every account, in the order the computers were linked.
    pub fn list(&self) -> Value {
        let now = self.now();
        self.linked()
            .iter()
            .filter_map(|computer| {
                let mut card = self.of(computer)?.card();
                card["computer"] = json!(computer);
                card["now"] = json!(now.as_ref() == Some(computer));
                card["own"] = json!(computer == PHONE);
                Some(card)
            })
            .collect::<Vec<_>>()
            .into()
    }

    fn keep(&self, picked: Option<&str>) {
        let mut kept = lock(&self.0.kept);
        kept.picked = picked.map(str::to_string);
        let _ = serde_json::to_vec(&*kept).map(|bytes| std::fs::write(self.0.dir.join("account.json"), bytes));
    }

    /// Becomes the player another computer has. The one before finishes what it was sending.
    pub async fn pick(&self, computer: &str) -> Result<Friends, String> {
        let next = self.of(computer).ok_or("That computer isn't linked any more.")?;
        let before = self.now();
        self.keep(Some(computer));
        if before.as_deref() != Some(computer) {
            if let Some(before) = before.and_then(|before| self.of(&before)) {
                before.looking(None);
                tokio::spawn(async move { before.rest().await });
            }
            if self.0.awake.load(Ordering::SeqCst) {
                next.wake().await;
            }
        }
        self.changed();
        Ok(next)
    }

    /// Makes the phone an account of its own and becomes it, or changes who that account is.
    pub async fn make(&self, name: &str, face: Option<String>) -> Result<Friends, String> {
        let name = name.trim();
        if wisp_core::friend_names::tidy(name).is_none() {
            return Err("Gamertags are letters, numbers and spaces.".into());
        }
        self.0.own.store(true, Ordering::SeqCst);
        let own = self.of(PHONE).ok_or("Wisp couldn't make your account.")?;
        own.be(name, face.filter(|face| face.starts_with("data:image/png;base64,") && face.len() < 4096));
        self.pick(PHONE).await
    }

    /// The phone's own account goes for good.
    pub async fn unmake(&self) {
        if let Some(own) = self.of(PHONE) {
            own.leave_for_good().await;
            self.0.own.store(false, Ordering::SeqCst);
            self.gone(PHONE);
        }
    }

    /// Something happened on a computer. Says whether the app should hear of it as it is: what
    /// goes on in the Friends of an account you aren't now would be shown as this one's.
    pub fn heard(&self, computer: &str, happened: &Happened) -> bool {
        if happened.name == "unlinked" {
            self.gone(computer);
            return true;
        }
        if let Some(friends) = self.of(computer) {
            friends.heard(happened);
        }
        !about_friends(&happened.name) || self.now().as_deref() == Some(computer)
    }

    /// A computer that isn't linked any more takes its account along.
    fn gone(&self, computer: &str) {
        let Some(friends) = lock(&self.0.all).remove(computer) else {
            return;
        };
        let picked = lock(&self.0.kept).picked.clone();
        if picked.as_deref() == Some(computer) {
            // Linked again some day, it isn't who you are until you say so.
            self.keep(None);
        }
        let (accounts, place) = (self.clone(), self.place(computer));
        let work = async move {
            friends.forget().await;
            let _ = std::fs::remove_dir_all(place);
            // Someone else is on screen now, if there is anyone.
            if accounts.0.awake.load(Ordering::SeqCst) {
                if let Some(next) = accounts.current() {
                    next.wake().await;
                }
            }
            accounts.changed();
            (accounts.0.tell)(json!({ "name": "chats", "payload": null }));
        };
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(work);
        }
    }

    pub async fn wake(&self) {
        self.0.awake.store(true, Ordering::SeqCst);
        if let Some(friends) = self.current() {
            friends.wake().await;
        }
    }

    pub async fn sleep(&self) {
        self.0.awake.store(false, Ordering::SeqCst);
        let all: Vec<Friends> = lock(&self.0.all).values().cloned().collect();
        for friends in all {
            friends.sleep().await;
        }
    }
}

/// Moves an account's files to where they're kept now.
pub fn take_over(from: &Path, to: &Path) {
    if !from.join("social").exists() || std::fs::create_dir_all(to).is_err() {
        return;
    }
    for name in ["social", "owed.json"] {
        let _ = std::fs::rename(from.join(name), to.join(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wisp_core::social::{SocialData, SocialStore};

    const A: &str = "aa11";
    const B: &str = "bb22";

    struct Place(PathBuf);

    impl Place {
        /// An app's folder, with these computers linked.
        fn new(name: &str, computers: &[&str]) -> Self {
            let dir = std::env::temp_dir().join(format!("wisp-accounts-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let computers: Vec<Value> = computers.iter().map(|id| json!({ "id": id, "name": format!("Computer {id}"), "linkedAt": 1 })).collect();
            std::fs::write(dir.join("computers.json"), json!({ "secret": "", "cert": "", "key": "", "computers": computers }).to_string()).unwrap();
            Self(dir)
        }

        /// Friends is on there, as this player. Gives back the key.
        fn player(&self, place: &str, name: &str) -> SocialData {
            let mut data = SocialData::default();
            data.enabled = true;
            data.keys();
            data.profile.name = name.into();
            SocialStore::new(self.0.join(place).join("social")).save(&data).unwrap();
            data
        }

        fn open(&self) -> (Accounts, Arc<SyncMutex<Vec<String>>>) {
            let told = Arc::new(SyncMutex::new(Vec::new()));
            let hearing = told.clone();
            let accounts = Accounts::new(&self.0.to_string_lossy(), Arc::new(move |event| lock(&hearing).push(event["name"].as_str().unwrap_or_default().to_string())));
            let unlinked = accounts.clone();
            let phone = Phone::new(self.0.clone(), "Test", "test", move |computer, happened| {
                unlinked.heard(computer, &happened);
            });
            accounts.know(phone.unwrap());
            (accounts, told)
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn names(accounts: &Accounts) -> Vec<(String, bool)> {
        accounts.list().as_array().unwrap().iter().map(|card| (card["name"].as_str().unwrap().to_string(), card["now"] == true)).collect()
    }

    fn happened(name: &str) -> Happened {
        Happened { name: name.into(), payload: Value::Null }
    }

    #[tokio::test]
    async fn the_picked_account_stays_and_the_others_keep_quiet() {
        let place = Place::new("picked", &[A, B]);
        place.player("accounts/aa11", "Ash");
        place.player("accounts/bb22", "Birch");
        let (accounts, _) = place.open();
        assert_eq!(names(&accounts), [("Ash".into(), true), ("Birch".into(), false)]);
        // What the other computer's friends do isn't this account's, but its servers count.
        assert!(accounts.heard(A, &happened("chat")) && !accounts.heard(B, &happened("chat")) && !accounts.heard(B, &happened("typing")));
        assert!(accounts.heard(B, &happened("hosting")) && accounts.heard(B, &happened("way")));

        accounts.pick(B).await.unwrap();
        assert!(accounts.pick("cc33").await.is_err());
        assert!(!accounts.heard(A, &happened("social")) && accounts.heard(B, &happened("social")));
        drop(accounts);
        // Also after the app was closed, with neither computer on.
        let (accounts, _) = place.open();
        assert_eq!(names(&accounts), [("Ash".into(), false), ("Birch".into(), true)]);
        assert_eq!(accounts.current().unwrap().view().await.unwrap()["profile"]["name"], "Birch");
        assert_eq!(accounts.of(A).unwrap().view().await.unwrap()["profile"]["name"], "Ash");
    }

    #[tokio::test]
    async fn an_unlinked_computer_takes_its_account_along() {
        let place = Place::new("unlinked", &[A, B]);
        place.player("accounts/aa11", "Ash");
        place.player("accounts/bb22", "Birch");
        let (accounts, told) = place.open();
        accounts.pick(B).await.unwrap();
        accounts.0.phone.get().unwrap().unlink(B).await;
        for _ in 0..100 {
            if !place.0.join("accounts/bb22").exists() && lock(&told).iter().any(|name| name == "chats") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(names(&accounts), [("Ash".into(), true)]);
        assert!(!place.0.join("accounts/bb22").exists() && place.0.join("accounts/aa11/social").exists());
        assert!(lock(&accounts.0.kept).picked.is_none(), "linking it again doesn't make you Birch");
    }

    #[test]
    fn friends_that_are_off_are_passed_over_until_picked() {
        let place = Place::new("off", &[A, B]);
        place.player("accounts/bb22", "Birch");
        let (accounts, _) = place.open();
        assert_eq!(accounts.now().as_deref(), Some(B));
    }

    #[tokio::test]
    async fn the_account_from_before_goes_to_whose_it_is() {
        // One computer: it can only be that one's.
        let place = Place::new("before-one", &[A]);
        place.player("", "Ash");
        std::fs::write(place.0.join("owed.json"), "[]").unwrap();
        let (accounts, _) = place.open();
        assert_eq!(names(&accounts), [("Ash".into(), true)]);
        assert!(!place.0.join("social").exists() && place.0.join("accounts/aa11/owed.json").exists());

        // Several: nobody's until a computer says it has the same key.
        let place = Place::new("before-two", &[A, B]);
        let birch = place.player("", "Birch");
        let (accounts, _) = place.open();
        let mut ash = SocialData::default();
        ash.keys();
        accounts.of(A).unwrap().take_over(&ash);
        assert!(place.0.join("social").exists() && !accounts.of(A).unwrap().on());
        accounts.of(B).unwrap().take_over(&birch);
        assert!(!place.0.join("social").exists() && accounts.of(B).unwrap().on());
        assert_eq!(accounts.now().as_deref(), Some(B));
    }
}

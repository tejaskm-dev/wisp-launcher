//! The accounts Wisp can play with: Microsoft accounts that own Minecraft (see `microsoft`), and
//! offline accounts, which only developer and tester builds can create until Mojang has approved
//! Wisp's sign-in.

use std::path::PathBuf;

use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};

use crate::launch::hex;
use crate::microsoft::Session;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    /// The Minecraft username.
    pub name: String,
    /// The player UUID, as 32 hex digits.
    pub uuid: String,
    pub kind: AccountKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccountKind {
    /// Plays singleplayer and offline-mode servers only.
    Offline,
    /// Signed in with the Microsoft account that owns the game.
    Microsoft,
}

#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    #[error("Use 3 to 16 letters, numbers or underscores.")]
    InvalidName,
    #[error("Couldn't save accounts: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct AccountsFile {
    accounts: Vec<Account>,
    active: Option<String>,
}

/// Accounts live in one small JSON file; the active one is what Play uses. Those signed in with
/// Microsoft are in `microsoft.json` beside it, which only this computer's user can read: what's
/// in there signs in as them.
pub struct AccountStore {
    path: PathBuf,
}

fn signed_in(session: &Session) -> Account {
    Account { id: session.uuid.clone(), name: session.name.clone(), uuid: session.uuid.clone(), kind: AccountKind::Microsoft }
}

impl AccountStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    fn read(&self) -> AccountsFile {
        std::fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn sessions_path(&self) -> PathBuf {
        self.path.with_file_name("microsoft.json")
    }

    fn sessions(&self) -> Vec<Session> {
        std::fs::read(self.sessions_path()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    fn write_sessions(&self, sessions: &[Session]) -> std::io::Result<()> {
        let path = self.sessions_path();
        if sessions.is_empty() {
            return match std::fs::remove_file(path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let partial = path.with_extension("json.part");
        // Closed to others before anything is in it.
        std::fs::write(&partial, b"")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::write(&partial, serde_json::to_vec(sessions).map_err(std::io::Error::other)?)?;
        std::fs::rename(partial, path)
    }

    fn write(&self, file: &AccountsFile) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(file).map_err(std::io::Error::other)?;
        let partial = self.path.with_extension("json.part");
        std::fs::write(&partial, json)?;
        std::fs::rename(partial, &self.path)
    }

    pub fn active(&self) -> Option<Account> {
        let active = self.read().active?;
        self.all().into_iter().find(|account| account.id == active)
    }

    fn all(&self) -> Vec<Account> {
        self.sessions().iter().map(signed_in).chain(self.read().accounts).collect()
    }

    /// Every account's name.
    pub fn names(&self) -> Vec<String> {
        self.all().into_iter().map(|account| account.name).collect()
    }

    /// Someone signed in with Microsoft: they play from now on.
    pub fn sign_in(&self, session: Session) -> Result<Account, AccountError> {
        let account = signed_in(&session);
        self.keep_session(session)?;
        let mut file = self.read();
        file.active = Some(account.id.clone());
        self.write(&file)?;
        Ok(account)
    }

    /// Keeps what a renewed sign-in brought (their name may have changed, too).
    pub fn keep_session(&self, session: Session) -> Result<(), AccountError> {
        let mut sessions = self.sessions();
        sessions.retain(|kept| kept.uuid != session.uuid);
        sessions.push(session);
        Ok(self.write_sessions(&sessions)?)
    }

    /// What keeps an account signed in. None for offline ones.
    pub fn session(&self, id: &str) -> Option<Session> {
        self.sessions().into_iter().find(|session| session.uuid == id)
    }

    /// Adds (or re-selects) an offline account and makes it the active one.
    pub fn add_offline(&self, name: &str) -> Result<Account, AccountError> {
        let name = name.trim();
        if !valid_username(name) {
            return Err(AccountError::InvalidName);
        }
        let uuid = offline_uuid(name);
        let account = Account {
            id: uuid.clone(),
            name: name.to_string(),
            uuid,
            kind: AccountKind::Offline,
        };
        let mut file = self.read();
        file.accounts.retain(|existing| existing.id != account.id);
        file.accounts.push(account.clone());
        file.active = Some(account.id.clone());
        self.write(&file)?;
        Ok(account)
    }

    pub fn remove(&self, id: &str) -> Result<(), AccountError> {
        let mut file = self.read();
        file.accounts.retain(|account| account.id != id);
        let mut sessions = self.sessions();
        if sessions.iter().any(|session| session.uuid == id) {
            sessions.retain(|session| session.uuid != id);
            self.write_sessions(&sessions)?;
        }
        if file.active.as_deref() == Some(id) {
            file.active = sessions.first().map(|session| session.uuid.clone()).or_else(|| file.accounts.first().map(|account| account.id.clone()));
        }
        self.write(&file)?;
        Ok(())
    }
}

/// Minecraft usernames: 3–16 letters, digits or underscores.
pub fn valid_username(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The UUID Minecraft itself gives an offline player: a version 3 UUID of "OfflinePlayer:<name>"
/// (Java's `UUID.nameUUIDFromBytes`).
pub fn offline_uuid(name: &str) -> String {
    java_uuid(format!("OfflinePlayer:{name}").as_bytes())
}

/// Java's `UUID.nameUUIDFromBytes`, without dashes.
pub(crate) fn java_uuid(bytes: &[u8]) -> String {
    let mut hash = Md5::digest(bytes);
    hash[6] = (hash[6] & 0x0f) | 0x30;
    hash[8] = (hash[8] & 0x3f) | 0x80;
    hex(hash.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuids_match_minecraft() {
        // Java: UUID.nameUUIDFromBytes("OfflinePlayer:Notch".getBytes(UTF_8))
        assert_eq!(offline_uuid("Notch"), "b50ad385829d3141a2167e7d7539ba7f");
    }

    #[test]
    fn a_signed_in_account_keeps_its_secrets_apart() {
        let dir = std::env::temp_dir().join(format!("wisp-signed-in-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = AccountStore::new(dir.join("accounts.json"));
        let steve = store.add_offline("Steve").unwrap();
        let session = Session { name: "Notch".into(), uuid: "069a79f444e94726a5befca90e38aaf5".into(), refresh: "secret-one".into(), token: "secret-two".into(), until: 5 };
        let notch = store.sign_in(session.clone()).unwrap();
        assert_eq!((store.active(), notch.kind), (Some(notch.clone()), AccountKind::Microsoft));
        assert_eq!(store.names(), ["Notch", "Steve"]);
        // Copies of Wisp from before this still read their accounts, and find no secrets there.
        let file = std::fs::read_to_string(dir.join("accounts.json")).unwrap();
        assert!(file.contains("Steve") && !file.contains("secret") && !file.contains("microsoft"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join("microsoft.json")).unwrap().permissions().mode() & 0o777, 0o600);
        }

        // Renewed, with a new name: still the one account.
        store.keep_session(Session { name: "Jeb".into(), token: "secret-three".into(), ..session }).unwrap();
        assert_eq!((store.active().unwrap().name.as_str(), store.session(&notch.id).unwrap().token.as_str()), ("Jeb", "secret-three"));
        assert!(store.session(&steve.id).is_none());

        store.remove(&notch.id).unwrap();
        assert_eq!(store.active(), Some(steve));
        assert!(!dir.join("microsoft.json").exists(), "nothing of theirs is left");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn usernames_follow_minecraft_rules() {
        assert!(valid_username("Steve_123"));
        assert!(!valid_username("ab"));
        assert!(!valid_username("has space"));
        assert!(!valid_username("seventeen_chars_x"));
    }

    #[test]
    fn adds_switches_and_removes_accounts() {
        let path = std::env::temp_dir().join(format!("wisp-accounts-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let store = AccountStore::new(&path);
        assert!(store.active().is_none());
        let steve = store.add_offline(" Steve ").unwrap();
        assert_eq!(steve.name, "Steve");
        let alex = store.add_offline("Alex").unwrap();
        assert_eq!(store.active().unwrap().id, alex.id);
        store.remove(&alex.id).unwrap();
        assert_eq!(store.active().unwrap().id, steve.id);
        assert!(matches!(
            store.add_offline("no!"),
            Err(AccountError::InvalidName)
        ));
        std::fs::remove_file(path).unwrap();
    }
}

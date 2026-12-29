//! The Android app's own updates (Apple keeps those to its store). A tester build looks in the feed
//! testers' computers use, locked the same way; everybody else's looks in one of its own, beside
//! the public releases. Only the download happens here: Android puts it in, and takes nothing that
//! isn't signed with the key this app came with.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wisp_core::steady::{self, Going, Patience};
use wisp_core::tester::{Code, check_for, key_for, open, parse_code};

use crate::Tell;

/// Built into the app by the release workflow: where it looks, and the code only testers' builds
/// have. One built by hand has neither, and never updates.
const FEED: Option<&str> = option_env!("WISP_PHONE_FEED");
const CODE: Option<&str> = option_env!("WISP_TESTER_CODE");
/// How far the download has got between two reports.
const REPORT_EVERY: u64 = 256 * 1024;

#[derive(Deserialize)]
struct Feed {
    #[serde(default)]
    notes: String,
    #[serde(default)]
    check: String,
    phone: Option<Build>,
}

/// The kind of phone this app was made for, as Android calls it.
const KIND: &str = if cfg!(target_arch = "arm") { "armeabi-v7a" } else { "arm64-v8a" };

/// The newest app in the feed. `number` is the release run it was built by, and Android's own
/// version code.
#[derive(Clone, Serialize, Deserialize)]
struct Build {
    number: u64,
    version: String,
    url: String,
    size: u64,
    /// What the file adds up to, in the public feed (a locked one shows by itself when it's broken).
    #[serde(default, skip_serializing)]
    sha256: Option<String>,
    /// The same app with only what one kind of phone needs, which is much smaller. `url` has
    /// everything, for a kind that isn't here and for Wisps from before there were any.
    #[serde(default, skip_serializing)]
    kinds: HashMap<String, Download>,
}

#[derive(Clone, Deserialize)]
struct Download {
    url: String,
    size: u64,
    #[serde(default)]
    sha256: Option<String>,
}

impl Build {
    fn for_kind(mut self, kind: &str) -> Self {
        if let Some(own) = self.kinds.remove(kind) {
            (self.url, self.size, self.sha256) = (own.url, own.size, own.sha256);
        }
        self
    }
}

#[derive(Clone)]
pub struct Updates {
    dir: PathBuf,
    /// One download at a time: they'd write to the same file.
    busy: Arc<tokio::sync::Mutex<()>>,
    found: Arc<Mutex<Option<Build>>>,
}

/// The feed this app follows, and what opens it when it's the testers'.
fn ours() -> Option<(&'static str, Option<Code>)> {
    let code = match CODE {
        // A tester build whose code is no good follows nothing, never the public feed.
        Some(code) => Some(parse_code(code)?),
        None => None,
    };
    Some((FEED?, code))
}

/// The app in what was downloaded: unlocked for testers, else as it is, once it adds up.
fn unpack(code: Option<&Code>, build: &Build, got: Vec<u8>) -> Result<Vec<u8>, String> {
    if let Some(code) = code {
        return open(&key_for(code)?, got);
    }
    let sum: String = Sha256::digest(&got).iter().map(|byte| format!("{byte:02x}")).collect();
    if build.sha256.as_deref() == Some(sum.as_str()) { Ok(got) } else { Err("The newest Wisp arrived broken. Try again.".into()) }
}

impl Updates {
    pub fn new(dir: &str) -> Self {
        Self { dir: Path::new(dir).join("update"), busy: Arc::default(), found: Arc::default() }
    }

    fn file(&self, number: u64) -> PathBuf {
        self.dir.join(format!("wisp-{number}.apk"))
    }

    /// What has arrived of it so far. Android closes apps nobody looks at, also halfway.
    fn part(&self, number: u64) -> PathBuf {
        self.file(number).with_extension("part")
    }

    /// The newest app, when it's newer than `have`. `here`: it's downloaded already.
    pub async fn look(&self, have: u64) -> Result<Value, String> {
        let Some((feed, code)) = ours() else {
            return Ok(json!({ "on": false }));
        };
        let text = steady::fetch(feed, Patience::on_a_phone(), &mut |_| {}).await.map_err(|error| format!("Couldn't look for a newer Wisp: {error}."))?;
        let feed: Feed = serde_json::from_slice(&text).map_err(|_| "Couldn't read what's new. Try again in a moment.".to_string())?;
        let newer = feed.phone.filter(|build| build.number > have).map(|build| build.for_kind(KIND));
        if newer.is_some() && code.is_some_and(|code| check_for(&code).as_deref() != Some(&feed.check)) {
            return Err("Testers have a new code, so this Wisp can't update itself any more. Ask for the newest one.".into());
        }
        let here = newer.as_ref().is_some_and(|build| self.file(build.number).exists());
        self.tidy(newer.as_ref().map(|build| build.number));
        *self.found.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = newer.clone();
        Ok(json!({ "on": true, "newer": newer, "notes": feed.notes, "here": here }))
    }

    /// Brings down the app last found, and says where it is.
    pub async fn fetch(&self, tell: &Tell) -> Result<Value, String> {
        let ((_, code), Some(build)) = (ours().ok_or("This Wisp doesn't update itself.")?, self.found.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()) else {
            return Err("There's no newer Wisp right now.".into());
        };
        let _one = self.busy.lock().await;
        let (file, part) = (self.file(build.number), self.part(build.number));
        if !file.exists() {
            let mut reported = 0;
            let _ = std::fs::create_dir_all(&self.dir);
            let got = steady::fetch_kept(&build.url, &part, Patience::on_a_phone(), &mut |going| {
                let (Going::Connecting { done, .. } | Going::Got { done, .. }) = going;
                if done < reported || done - reported >= REPORT_EVERY {
                    reported = done;
                    tell(json!({ "name": "update", "payload": { "done": done, "total": build.size } }));
                }
            })
            .await
            .map_err(|error| format!("The newest Wisp isn't here yet: {error}. It goes on by itself when your connection is better."))?;
            // Whole, but not what it should be: nothing of it is any use for the next try.
            let app = unpack(code.as_ref(), &build, got).inspect_err(|_| drop(std::fs::remove_file(&part)))?;
            // Whole or not at all: a file with its real name is one that can go in.
            let half = file.with_extension("half");
            std::fs::create_dir_all(&self.dir).and_then(|()| std::fs::write(&half, app)).and_then(|()| std::fs::rename(&half, &file)).map_err(|_| "There's no room on this phone for the newest Wisp.".to_string())?;
            let _ = std::fs::remove_file(&part);
        }
        Ok(json!({ "file": file, "number": build.number, "version": build.version }))
    }

    /// Takes away downloads that aren't the one to put in.
    fn tidy(&self, keep: Option<u64>) {
        let keep = keep.map(|number| [self.file(number), self.part(number)]);
        for old in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            if !keep.as_ref().is_some_and(|keep| keep.contains(&old.path())) {
                let _ = std::fs::remove_file(old.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_feed_the_workflow_writes() {
        // As `feed` in scripts/tester-updates.mjs prints it.
        let feed: Feed = serde_json::from_str(r#"{ "version": "0.3.4+43", "notes": "New", "check": "320fde87d611aebd", "platforms": {}, "phone": { "number": 43, "version": "0.3.4+43", "url": "https://example.org/tester-43-android.bin", "size": 9 } }"#).unwrap();
        assert_eq!((feed.phone.unwrap().number, feed.check.as_str()), (43, "320fde87d611aebd"));
        // One from before the phone app had updates.
        assert!(serde_json::from_str::<Feed>(r#"{ "version": "0.3.4+42", "platforms": {} }"#).unwrap().phone.is_none());
    }

    #[test]
    fn a_phone_takes_the_app_made_for_its_kind() {
        let feed = r#"{ "number": 56, "version": "0.3.4+56", "url": "https://example.org/all.bin", "size": 22, "kinds": { "arm64-v8a": { "url": "https://example.org/arm64.bin", "size": 13 } } }"#;
        let build = || serde_json::from_str::<Build>(feed).unwrap();
        let own = build().for_kind("arm64-v8a");
        assert_eq!((own.url.as_str(), own.size), ("https://example.org/arm64.bin", 13));
        // The app's screens get the same size, and none of the rest.
        assert_eq!(serde_json::to_value(own).unwrap(), json!({ "number": 56, "version": "0.3.4+56", "url": "https://example.org/arm64.bin", "size": 13 }));
        let other = build().for_kind("armeabi-v7a");
        assert_eq!((other.url.as_str(), other.size), ("https://example.org/all.bin", 22));
    }

    #[test]
    fn a_public_app_has_to_add_up() {
        // As `android-feed` in scripts/tester-updates.mjs prints it.
        let feed: Feed = serde_json::from_str(
            r#"{ "version": "0.4.0", "notes": "New", "phone": { "number": 60, "version": "0.4.0", "url": "https://example.org/all.apk", "size": 3, "sha256": "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", "kinds": { "arm64-v8a": { "url": "https://example.org/arm64.apk", "size": 3, "sha256": "00" } } } }"#,
        )
        .unwrap();
        let build = feed.phone.unwrap();
        assert_eq!(unpack(None, &build, b"abc".to_vec()).unwrap(), b"abc");
        assert!(unpack(None, &build, b"abd".to_vec()).is_err());
        // Each kind of phone has a sum of its own, and a feed without one is no good.
        assert!(unpack(None, &build.clone().for_kind("arm64-v8a"), b"abc".to_vec()).is_err());
        assert!(unpack(None, &Build { sha256: None, ..build }, b"abc".to_vec()).is_err());
    }

    #[test]
    fn keeps_only_the_download_that_goes_in() {
        let dir = std::env::temp_dir().join(format!("wisp-phone-update-{}", std::process::id()));
        let updates = Updates::new(&dir.to_string_lossy());
        std::fs::create_dir_all(&updates.dir).unwrap();
        for name in ["wisp-42.apk", "wisp-42.part", "wisp-43.apk", "wisp-43.part", "wisp-43.half"] {
            std::fs::write(updates.dir.join(name), b"app").unwrap();
        }
        updates.tidy(Some(43));
        assert!(updates.file(43).exists() && updates.part(43).exists() && !updates.file(42).exists() && !updates.part(42).exists() && !updates.dir.join("wisp-43.half").exists());
        updates.tidy(None);
        assert!(!updates.file(43).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

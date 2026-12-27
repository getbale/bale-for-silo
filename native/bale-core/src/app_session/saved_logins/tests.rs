use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use super::*;
use crate::app_storage::memory::{MemorySecrets, MemorySettings};
use crate::app_storage::{self, names};

/// A vault that is as slow as the test wants: it tells of every refresh token before it writes it, and waits for the word.
struct SlowVault {
    kept: MemorySecrets,
    begins: Mutex<Sender<String>>,
    go_on: Mutex<Receiver<()>>,
}

impl app_storage::Secrets for SlowVault {
    fn has(&self, resource: &str, key: &str) -> bool {
        self.kept.has(resource, key)
    }

    fn read(&self, resource: &str, key: &str) -> Option<String> {
        self.kept.read(resource, key)
    }

    fn resources(&self) -> Result<Vec<String>, StoreError> {
        self.kept.resources()
    }

    fn write(&self, resource: &str, key: &str, secret: &str) -> Result<(), StoreError> {
        if resource == names::REFRESH_TOKEN {
            self.begins.lock().unwrap().send(secret.into()).unwrap();
            self.go_on.lock().unwrap().recv().unwrap();
        }
        self.kept.write(resource, key, secret)
    }

    fn forget(&self, resource: &str, key: &str) {
        self.kept.forget(resource, key);
    }
}

fn logins(secrets: impl app_storage::Secrets + 'static) -> Arc<SavedLogins> {
    let stores = Stores {
        settings: Box::new(MemorySettings::default()),
        secrets: Box::new(secrets),
        folder: Err(StoreError(0)),
    };
    Arc::new(SavedLogins::new(Box::leak(Box::new(stores))))
}

/// The logins on a slow vault, what it begins to write, and the word that lets it go on.
fn slow() -> (
    Arc<SavedLogins>,
    MemorySecrets,
    Receiver<String>,
    Sender<()>,
) {
    let (begins, begun) = channel();
    let (go, go_on) = channel();
    let kept = MemorySecrets::default();
    let vault = SlowVault {
        kept: kept.clone(),
        begins: Mutex::new(begins),
        go_on: Mutex::new(go_on),
    };
    (logins(vault), kept, begun, go)
}

fn secrets(refresh: &str, access: &str) -> Secrets {
    Secrets {
        refresh_token: refresh.into(),
        access_token: Some(access.into()),
        proof: Proof::AsBefore,
    }
}

fn refresh_token(kept: &MemorySecrets) -> Option<String> {
    app_storage::Secrets::read(kept, names::REFRESH_TOKEN, "key")
}

#[test]
fn a_login_is_kept_with_its_proof_and_forgotten_with_it() {
    let logins = logins(MemorySecrets::default());
    let with_proof = Secrets {
        proof: Proof::Is(Some("proof".into())),
        ..secrets("refresh", "access")
    };
    logins.keep("key", || with_proof).unwrap();
    assert!(logins.has_session("key"));
    assert_eq!(logins.refresh_token("key").as_deref(), Some("refresh"));
    assert_eq!(logins.access_token("key").as_deref(), Some("access"));
    assert_eq!(logins.profile_proof("key").as_deref(), Some("proof"));
    assert!(!logins.has_session("other"));
    // A renewal knows nothing of the proof.
    logins.keep("key", || secrets("next", "new")).unwrap();
    assert_eq!(logins.profile_proof("key").as_deref(), Some("proof"));
    logins.keep_proof("key", None).unwrap();
    assert_eq!(logins.profile_proof("key"), None);
    assert_eq!(logins.refresh_token("key").as_deref(), Some("next"));
    logins.forget("key");
    assert!(!logins.has_session("key"));
    assert_eq!(logins.access_token("key"), None);
}

#[test]
fn nobody_waits_for_a_slow_vault_and_the_last_word_is_what_stays() {
    let (logins, kept, begun, go) = slow();
    let first = logins.clone();
    let writer = thread::spawn(move || first.keep("key", || secrets("first", "a")));
    assert_eq!(begun.recv().unwrap(), "first");
    // The vault still thinks, and these return at once.
    logins.keep("key", || secrets("second", "b")).unwrap();
    logins.forget("key");
    assert_eq!(refresh_token(&kept), None);
    go.send(()).unwrap();
    assert_eq!(begun.recv().unwrap(), "second");
    go.send(()).unwrap();
    writer.join().unwrap().unwrap();
    assert_eq!(refresh_token(&kept), None);
}

#[test]
fn a_reader_gets_what_is_being_written() {
    let (logins, _, begun, go) = slow();
    let first = logins.clone();
    let writer = thread::spawn(move || first.keep("key", || secrets("first", "a")));
    begun.recv().unwrap();
    let second = logins.clone();
    let reader = thread::spawn(move || second.refresh_token("key"));
    thread::sleep(Duration::from_millis(30));
    assert!(!reader.is_finished());
    go.send(()).unwrap();
    assert_eq!(reader.join().unwrap().as_deref(), Some("first"));
    writer.join().unwrap().unwrap();
}

#[test]
fn a_login_is_kept_only_while_what_was_seen_still_holds() {
    let logins = logins(MemorySecrets::default());
    logins.keep("key", || secrets("sent", "a")).unwrap();
    let is_sent = || logins.refresh_token("key").as_deref() == Some("sent");
    let kept = logins.keep_if("key", || secrets("next", "b"), is_sent);
    assert_eq!(kept, Ok(true));
    let kept = logins.keep_if("key", || secrets("late", "c"), is_sent);
    assert_eq!(kept, Ok(false));
    assert_eq!(logins.refresh_token("key").as_deref(), Some("next"));

    // Somebody signs out just after it was looked at.
    logins.keep("key", || secrets("sent", "a")).unwrap();
    let overtaken = || {
        let was_sent = is_sent();
        logins.forget("key");
        was_sent
    };
    let kept = logins.keep_if("key", || secrets("next", "b"), overtaken);
    assert_eq!(kept, Ok(false));
    assert!(!logins.has_session("key"));
}

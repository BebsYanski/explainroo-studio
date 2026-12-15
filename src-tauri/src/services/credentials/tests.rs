use super::store::memory::{Fault, MemoryStore};
use super::store::{CredentialStore, KeyringStore, StoreError};
use super::vault::{CheckResult, KeyState, Vault};
use super::*;
use std::sync::Arc;

const ENV: &str = "ELEVENLABS_API_KEY";
const OLD: &str = "sk-old-0123456789abcdef";
const NEW: &str = "sk-new-fedcba9876543210";

fn setup() -> (tempfile::TempDir, Arc<MemoryStore>, Vault, crate::db::Db) {
    let t = tempfile::tempdir().unwrap();
    let db = crate::db::open(&t.path().join("studio.db")).unwrap();
    let store = Arc::new(MemoryStore::default());
    let vault = Vault::new(store.clone(), db.clone());
    (t, store, vault, db)
}

fn secret(s: &str) -> Secret {
    Secret::new(s.to_string())
}

fn state(vault: &Vault) -> KeyState {
    vault.states(&[ENV.to_string()]).unwrap().remove(0).1
}

/// Every byte of the database file (and its WAL), to prove no key ever reaches SQLite.
fn db_bytes(t: &tempfile::TempDir) -> Vec<u8> {
    let mut all = Vec::new();
    for e in std::fs::read_dir(t.path()).unwrap().flatten() {
        if e.path().is_file() {
            all.extend(std::fs::read(e.path()).unwrap());
        }
    }
    all
}

fn contains(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

#[test]
fn a_secret_never_shows_itself() {
    let s = secret(NEW);
    assert_eq!(format!("{s:?}"), "Secret([redacted])");
    assert!(s.same_as(&secret(NEW)));
    assert!(!s.same_as(&secret(OLD)));
    assert!(!s.same_as(&secret("short")));
}

#[test]
fn pasted_keys_are_trimmed_and_shaped_but_never_repeated_in_errors() {
    assert_eq!(parse_key(format!("  {NEW}\n")).unwrap().expose(), NEW);
    for bad in [
        "",
        "   ",
        "has space inside",
        "tab\tinside",
        "ünïcode-key-value",
    ] {
        let err = parse_key(bad.to_string()).unwrap_err();
        if !bad.trim().is_empty() {
            assert!(
                !err.contains(bad.trim()),
                "the error repeats the input: {err}"
            );
        }
    }
    assert!(parse_key("x".repeat(MAX_KEY_LEN + 1)).is_err());
    assert!(valid_env_name("ELEVENLABS_API_KEY"));
    for bad in ["", "lower", "1ABC", "A-B", "A B"] {
        assert!(!valid_env_name(bad), "{bad}");
    }
}

#[test]
fn saving_writes_the_key_store_and_only_metadata_to_sqlite() {
    let (t, store, vault, _db) = setup();
    assert_eq!(state(&vault), KeyState::NotSet);
    let saved = vault
        .save(ENV, "elevenlabs", &secret(NEW), CheckResult::Ok)
        .unwrap();
    assert!(!saved.replaced && saved.warning.is_none());
    assert_eq!(store.raw(ENV).as_deref(), Some(NEW));
    match state(&vault) {
        KeyState::Saved { meta } => {
            assert_eq!(meta.provider_id, "elevenlabs");
            assert_eq!(meta.check_result, CheckResult::Ok);
            assert!(meta.checked_at.is_some());
        }
        other => panic!("{other:?}"),
    }
    assert!(
        !contains(&db_bytes(&t), NEW),
        "the key reached the database files"
    );
}

#[test]
fn replacing_reports_success_only_when_the_new_key_reads_back() {
    let (_t, store, vault, _db) = setup();
    vault
        .save(ENV, "elevenlabs", &secret(OLD), CheckResult::Ok)
        .unwrap();
    let saved = vault
        .save(ENV, "elevenlabs", &secret(NEW), CheckResult::Untested)
        .unwrap();
    assert!(saved.replaced);
    assert_eq!(store.raw(ENV).as_deref(), Some(NEW));
}

#[test]
fn a_failed_write_keeps_the_previous_key() {
    let (_t, store, vault, _db) = setup();
    vault
        .save(ENV, "elevenlabs", &secret(OLD), CheckResult::Ok)
        .unwrap();
    store.with_fault(Fault::SetFails);
    let err = vault
        .save(ENV, "elevenlabs", &secret(NEW), CheckResult::Ok)
        .unwrap_err();
    assert!(err.contains("previous key is unchanged"), "{err}");
    assert!(!err.contains(NEW) && !err.contains(OLD));
    assert_eq!(store.raw(ENV).as_deref(), Some(OLD));
    store.with_fault(Fault::None);
    assert!(matches!(state(&vault), KeyState::Saved { .. }));
}

#[test]
fn a_write_that_does_not_stick_puts_the_previous_key_back() {
    let (_t, store, vault, _db) = setup();
    vault
        .save(ENV, "elevenlabs", &secret(OLD), CheckResult::Ok)
        .unwrap();
    store.with_fault(Fault::SetLies);
    let err = vault
        .save(ENV, "elevenlabs", &secret(NEW), CheckResult::Ok)
        .unwrap_err();
    // The store keeps lying, so the old key cannot be confirmed either: that is said, not hidden.
    assert!(err.contains("could not confirm"), "{err}");
    store.with_fault(Fault::None);

    // A store that drops one write only: the old key is restored and that is reported.
    struct OnceLying {
        inner: MemoryStore,
        lied: std::sync::atomic::AtomicBool,
    }
    impl CredentialStore for OnceLying {
        fn status(&self) -> Result<(), StoreError> {
            self.inner.status()
        }
        fn exists(&self, n: &str) -> Result<bool, StoreError> {
            self.inner.exists(n)
        }
        fn get(&self, n: &str) -> Result<Option<Secret>, StoreError> {
            self.inner.get(n)
        }
        fn set(&self, n: &str, v: &Secret) -> Result<(), StoreError> {
            if !self.lied.swap(true, std::sync::atomic::Ordering::SeqCst) {
                return self.inner.set(n, &Secret::new("garbage-value-xyz".into()));
            }
            self.inner.set(n, v)
        }
        fn delete(&self, n: &str) -> Result<(), StoreError> {
            self.inner.delete(n)
        }
    }
    let t = tempfile::tempdir().unwrap();
    let db = crate::db::open(&t.path().join("studio.db")).unwrap();
    let inner = MemoryStore::default();
    inner.entries.lock().unwrap().insert(ENV.into(), OLD.into());
    let lying = Arc::new(OnceLying {
        inner,
        lied: Default::default(),
    });
    let vault = Vault::new(lying.clone(), db);
    let err = vault
        .save(ENV, "elevenlabs", &secret(NEW), CheckResult::Ok)
        .unwrap_err();
    assert!(err.contains("previous key was put back"), "{err}");
    assert_eq!(lying.inner.raw(ENV).as_deref(), Some(OLD));
}

#[test]
fn a_locked_or_missing_store_saves_nothing_and_says_so() {
    for fault in [Fault::Locked, Fault::Unavailable] {
        let (t, store, vault, _db) = setup();
        store.with_fault(fault);
        let err = vault
            .save(ENV, "elevenlabs", &secret(NEW), CheckResult::Ok)
            .unwrap_err();
        assert!(err.contains("Nothing was changed"), "{err}");
        assert!(
            vault.states(&[ENV.to_string()]).is_err(),
            "never shown as 'not set'"
        );
        store.with_fault(Fault::None);
        assert_eq!(store.raw(ENV), None);
        assert_eq!(state(&vault), KeyState::NotSet);
        assert!(!contains(&db_bytes(&t), NEW));
    }
    assert!(
        StoreError::Unavailable("x".into())
            .message()
            .contains("never saves keys in plain text")
    );
}

#[test]
fn an_interrupted_save_and_stale_records_are_reconciled_with_the_key_store() {
    let (_t, store, vault, db) = setup();
    // Interrupted after the key store write, before the record: shown as saved, no record.
    store.entries.lock().unwrap().insert(ENV.into(), NEW.into());
    assert_eq!(state(&vault), KeyState::SavedNoRecord);
    db.insert_credential_meta_if_missing(ENV, "elevenlabs", CheckResult::Ok)
        .unwrap();
    assert!(matches!(state(&vault), KeyState::Saved { .. }));
    // Removed outside Studio (e.g. in Seahorse): the record goes, the state is "not set".
    store.entries.lock().unwrap().clear();
    assert_eq!(state(&vault), KeyState::NotSet);
    assert!(vault.provider_of(ENV).is_none(), "stale record deleted");
}

#[test]
fn removing_deletes_the_key_then_its_record_and_a_failure_keeps_both() {
    let (_t, store, vault, _db) = setup();
    vault
        .save(ENV, "elevenlabs", &secret(NEW), CheckResult::Ok)
        .unwrap();
    store.with_fault(Fault::DeleteFails);
    let err = vault.remove(ENV).unwrap_err();
    assert!(err.contains("Nothing was removed"), "{err}");
    store.with_fault(Fault::None);
    assert!(matches!(state(&vault), KeyState::Saved { .. }));
    vault.remove(ENV).unwrap();
    assert_eq!(store.raw(ENV), None);
    assert_eq!(state(&vault), KeyState::NotSet);
    // Removing again is fine.
    vault.remove(ENV).unwrap();
}

/// The real operating-system key store, under a test-only service name that is cleaned up.
/// Opt-in (`STUDIO_REAL_KEYRING_TESTS=1`), because it needs an unlocked store: run locally, and in
/// CI on Windows and macOS, and on Linux under a private D-Bus session with a throwaway keyring.
#[test]
fn real_key_store_round_trip() {
    if std::env::var("STUDIO_REAL_KEYRING_TESTS").as_deref() != Ok("1") {
        eprintln!("skipped: set STUDIO_REAL_KEYRING_TESTS=1 to use the real key store");
        return;
    }
    let store = KeyringStore::new("com.yan.explainroostudio.test");
    let name = "STUDIO_TEST_API_KEY";
    store.status().expect("key store available");
    let _ = store.delete(name);
    assert!(!store.exists(name).unwrap());
    store.set(name, &secret(OLD)).unwrap();
    assert!(store.exists(name).unwrap());
    assert!(store.get(name).unwrap().unwrap().same_as(&secret(OLD)));
    store.set(name, &secret(NEW)).unwrap();
    assert!(store.get(name).unwrap().unwrap().same_as(&secret(NEW)));
    store.delete(name).unwrap();
    assert!(!store.exists(name).unwrap());
    assert!(store.get(name).unwrap().is_none());
    store.delete(name).unwrap();
    // CI proof that the round trip really ran (a skipped test also "passes").
    let backend = if cfg!(target_os = "windows") {
        "Windows Credential Manager"
    } else if cfg!(target_os = "macos") {
        "macOS Keychain"
    } else {
        "Secret Service (GNOME Keyring)"
    };
    println!("KEY STORE ROUND TRIP RAN AND PASSED: {backend}");
    if let Ok(marker) = std::env::var("STUDIO_KEYRING_MARKER") {
        std::fs::write(marker, backend).unwrap();
    }
}

/// On a session bus without any Secret Service (`dbus-run-session` with no keyring daemon), the
/// store reports itself unavailable, and nothing is saved. Opt-in: `STUDIO_EXPECT_NO_KEYRING=1`.
#[test]
fn no_secret_service_means_unavailable_and_nothing_saved() {
    if std::env::var("STUDIO_EXPECT_NO_KEYRING").as_deref() != Ok("1") {
        eprintln!("skipped: run under dbus-run-session with STUDIO_EXPECT_NO_KEYRING=1");
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let db = crate::db::open(&t.path().join("studio.db")).unwrap();
    let store = Arc::new(KeyringStore::new("com.yan.explainroostudio.test"));
    let status = store.status();
    assert!(
        matches!(status, Err(StoreError::Unavailable(_))),
        "{status:?}"
    );
    let vault = Vault::new(store, db);
    let err = vault
        .save(ENV, "elevenlabs", &secret(NEW), CheckResult::Ok)
        .unwrap_err();
    assert!(err.contains("Nothing was changed"), "{err}");
    if let Ok(marker) = std::env::var("STUDIO_KEYRING_MARKER") {
        std::fs::write(marker, "reported unavailable, nothing saved").unwrap();
    }
}

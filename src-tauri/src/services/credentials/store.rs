//! The key store behind a small trait: the operating system's store in the app, an in-memory one
//! (with injectable faults) in tests.

use super::Secret;
use serde::Serialize;

/// Studio's entries: service = the app identifier, account = the variable name.
pub const SERVICE: &str = "com.yan.explainroostudio";

/// Why the key store could not do something. Messages never contain a key: the platform error
/// text is kept only for variants that cannot carry stored data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "camelCase")]
pub enum StoreError {
    /// No usable key store on this system (no Secret Service, unsupported platform).
    Unavailable(String),
    /// The store exists but refused access: locked, or the unlock prompt was dismissed.
    Locked(String),
    /// Anything else the store reported.
    Failed(String),
}

impl StoreError {
    pub fn message(&self) -> String {
        match self {
            StoreError::Unavailable(_) => "No secure key store is available on this computer, so Studio cannot keep keys. Studio never saves keys in plain text. On Linux, install and start a Secret Service provider such as GNOME Keyring or KWallet, then try again.".into(),
            StoreError::Locked(_) => "The key store is locked or refused access. Unlock it (your login keyring) and try again.".into(),
            StoreError::Failed(d) => format!("The key store reported a problem: {d}"),
        }
    }
}

pub trait CredentialStore: Send + Sync {
    /// Whether the store can be used at all (no prompt, no value read).
    fn status(&self) -> Result<(), StoreError>;
    /// Whether an entry exists, without reading its value (so macOS does not ask for access).
    fn exists(&self, name: &str) -> Result<bool, StoreError>;
    fn get(&self, name: &str) -> Result<Option<Secret>, StoreError>;
    /// Creates or replaces the entry. The platform stores replace in one operation.
    fn set(&self, name: &str, value: &Secret) -> Result<(), StoreError>;
    /// Removes the entry; removing a missing entry is not an error.
    fn delete(&self, name: &str) -> Result<(), StoreError>;
}

/// The operating system's key store (`keyring` crate: Secret Service / Credential Manager /
/// Keychain).
pub struct KeyringStore {
    service: String,
}

impl KeyringStore {
    pub fn new(service: &str) -> Self {
        KeyringStore {
            service: service.to_string(),
        }
    }

    fn entry(&self, name: &str) -> Result<keyring::Entry, StoreError> {
        keyring::Entry::new(&self.service, name).map_err(map_error)
    }
}

/// Maps keyring errors without ever formatting variants that hold stored bytes.
fn map_error(e: keyring::Error) -> StoreError {
    use keyring::Error as E;
    match e {
        E::NoDefaultStore => StoreError::Unavailable("no default key store".into()),
        E::NoStorageAccess(p) => StoreError::Locked(p.to_string()),
        E::PlatformFailure(p) => {
            let text = p.to_string();
            // No Secret Service on the session bus: the name has no owner / cannot be activated.
            let lower = text.to_ascii_lowercase();
            if lower.contains("serviceunknown")
                || lower.contains("service unknown")
                || lower.contains("name has no owner")
                || lower.contains("not provided by any .service")
                || lower.contains("no such file")
                || lower.contains("connection refused")
                || lower.contains("dbus_session_bus_address")
            {
                StoreError::Unavailable(text)
            } else {
                StoreError::Failed(text)
            }
        }
        E::Invalid(what, why) => StoreError::Failed(format!("invalid {what}: {why}")),
        E::Ambiguous(_) => StoreError::Failed("more than one entry matches".into()),
        E::TooLong(what, limit) => StoreError::Failed(format!("{what} is longer than {limit}")),
        E::NotSupportedByStore(why) => StoreError::Unavailable(why),
        // These carry the stored bytes: never format them.
        E::BadEncoding(_) | E::BadDataFormat(_, _) => {
            StoreError::Failed("the stored value could not be read".into())
        }
        E::BadStoreFormat(_) => StoreError::Failed("the key store has an unexpected format".into()),
        E::NoEntry => StoreError::Failed("no entry".into()),
        _ => StoreError::Failed("unexpected key store error".into()),
    }
}

impl CredentialStore for KeyringStore {
    fn status(&self) -> Result<(), StoreError> {
        if let Err(e) = keyring::Entry::store_status() {
            return Err(match e {
                keyring::Error::Invalid(_, why) => StoreError::Unavailable(why.clone()),
                _ => StoreError::Unavailable("the key store could not be started".into()),
            });
        }
        // A lookup of an entry that never exists: reaches the store without reading any value.
        self.exists("__studio_availability_check__").map(|_| ())
    }

    fn exists(&self, name: &str) -> Result<bool, StoreError> {
        match self.entry(name)?.inner.get_credential() {
            Ok(_) => Ok(true),
            Err(keyring::Error::NoEntry) => Ok(false),
            Err(e) => Err(map_error(e)),
        }
    }

    fn get(&self, name: &str) -> Result<Option<Secret>, StoreError> {
        match self.entry(name)?.get_password() {
            Ok(v) => Ok(Some(Secret::new(v))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(map_error(e)),
        }
    }

    fn set(&self, name: &str, value: &Secret) -> Result<(), StoreError> {
        self.entry(name)?
            .set_password(value.expose())
            .map_err(map_error)
    }

    fn delete(&self, name: &str) -> Result<(), StoreError> {
        match self.entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(map_error(e)),
        }
    }
}

#[cfg(test)]
pub mod memory {
    //! In-memory store with switchable faults, for the lifecycle tests.
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Fault {
        #[default]
        None,
        Unavailable,
        Locked,
        /// `set` fails without changing anything.
        SetFails,
        /// `set` reports success but keeps something else (a store that silently drops writes).
        SetLies,
        /// `delete` fails.
        DeleteFails,
    }

    #[derive(Default)]
    pub struct MemoryStore {
        pub entries: Mutex<HashMap<String, String>>,
        pub fault: Mutex<Fault>,
    }

    impl MemoryStore {
        pub fn with_fault(&self, f: Fault) {
            *self.fault.lock().unwrap() = f;
        }
        fn fault(&self) -> Fault {
            *self.fault.lock().unwrap()
        }
        fn gate(&self) -> Result<(), StoreError> {
            match self.fault() {
                Fault::Unavailable => Err(StoreError::Unavailable("test".into())),
                Fault::Locked => Err(StoreError::Locked("test".into())),
                _ => Ok(()),
            }
        }
        pub fn raw(&self, name: &str) -> Option<String> {
            self.entries.lock().unwrap().get(name).cloned()
        }
    }

    impl CredentialStore for MemoryStore {
        fn status(&self) -> Result<(), StoreError> {
            self.gate()
        }
        fn exists(&self, name: &str) -> Result<bool, StoreError> {
            self.gate()?;
            Ok(self.entries.lock().unwrap().contains_key(name))
        }
        fn get(&self, name: &str) -> Result<Option<Secret>, StoreError> {
            self.gate()?;
            Ok(self.raw(name).map(Secret::new))
        }
        fn set(&self, name: &str, value: &Secret) -> Result<(), StoreError> {
            self.gate()?;
            match self.fault() {
                Fault::SetFails => Err(StoreError::Failed("write refused".into())),
                Fault::SetLies => {
                    self.entries
                        .lock()
                        .unwrap()
                        .insert(name.into(), "something-else".into());
                    Ok(())
                }
                _ => {
                    self.entries
                        .lock()
                        .unwrap()
                        .insert(name.into(), value.expose().into());
                    Ok(())
                }
            }
        }
        fn delete(&self, name: &str) -> Result<(), StoreError> {
            self.gate()?;
            if self.fault() == Fault::DeleteFails {
                return Err(StoreError::Failed("delete refused".into()));
            }
            self.entries.lock().unwrap().remove(name);
            Ok(())
        }
    }
}

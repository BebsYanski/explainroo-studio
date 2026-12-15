//! Saving, replacing and removing keys reliably (PHASE_F_DESIGN 12.2).
//!
//! The key store is the source of truth; `credential_meta` is written after it and reconciled
//! when listed. Success is reported only after the new key has been read back from the store. A
//! failed replacement leaves the previous key in place (or puts it back).

use super::Secret;
use super::store::{CredentialStore, StoreError};
use crate::db::{AppError, Db};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::sync::{Arc, Mutex};

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CheckResult {
    /// The free check accepted the key.
    Ok,
    /// Saved without a check (the provider could not be reached and the owner chose to save).
    Untested,
    /// The last check with the stored key was refused by the provider.
    Refused,
}

impl CheckResult {
    fn as_str(self) -> &'static str {
        match self {
            CheckResult::Ok => "ok",
            CheckResult::Untested => "untested",
            CheckResult::Refused => "refused",
        }
    }
    fn parse(s: &str) -> CheckResult {
        match s {
            "ok" => CheckResult::Ok,
            "refused" => CheckResult::Refused,
            _ => CheckResult::Untested,
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub provider_id: String,
    pub saved_at: String,
    pub checked_at: Option<String>,
    pub check_result: CheckResult,
}

/// What Providers shows for one variable.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum KeyState {
    NotSet,
    /// In the key store, with its record.
    Saved {
        meta: Meta,
    },
    /// In the key store, but the record is missing (for example an interrupted save).
    SavedNoRecord,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub replaced: bool,
    /// Set when the key is safely stored but something secondary failed.
    pub warning: Option<String>,
}

pub struct Vault {
    store: Arc<dyn CredentialStore>,
    db: Db,
    /// One credential operation at a time.
    op: Mutex<()>,
}

impl Vault {
    pub fn new(store: Arc<dyn CredentialStore>, db: Db) -> Self {
        Vault {
            store,
            db,
            op: Mutex::new(()),
        }
    }

    pub fn status(&self) -> Result<(), StoreError> {
        self.store.status()
    }

    /// Whether a key is stored, without reading it (no access prompt).
    pub fn exists(&self, env: &str) -> Result<bool, String> {
        self.store.exists(env).map_err(|e| e.message())
    }

    /// Reads a stored key for one operation (a check). `None` when not set.
    pub fn load(&self, env: &str) -> Result<Option<Secret>, String> {
        self.store.get(env).map_err(|e| e.message())
    }

    /// Stores `key` for `env`, replacing any previous key only once the new one is confirmed.
    pub fn save(
        &self,
        env: &str,
        provider: &str,
        key: &Secret,
        result: CheckResult,
    ) -> Result<Saved, String> {
        let _guard = self.op.lock().map_err(|_| "credential lock")?;
        let old = self
            .store
            .get(env)
            .map_err(|e| format!("{} Nothing was changed.", e.message()))?;

        if let Err(e) = self.store.set(env, key) {
            return Err(format!(
                "{} {}",
                e.message(),
                self.previous_state(env, old.as_ref())
            ));
        }
        let kept = matches!(self.store.get(env), Ok(Some(ref v)) if v.same_as(key));
        if !kept {
            let restored = match &old {
                Some(previous) => {
                    self.store.set(env, previous).is_ok()
                        && matches!(self.store.get(env), Ok(Some(ref v)) if v.same_as(previous))
                }
                None => self.store.delete(env).is_ok(),
            };
            return Err(match (old.is_some(), restored) {
                (true, true) => "The key store did not keep the new key. Your previous key was put back and still works.".into(),
                (false, true) => "The key store did not keep the key, so nothing was saved.".into(),
                (_, false) => "The key store did not keep the new key, and Studio could not confirm what it holds now. Check the key in Settings › Providers before using it.".into(),
            });
        }

        let warning = self
            .db
            .upsert_credential_meta(env, provider, result)
            .err()
            .map(|e| format!("The key is saved in the key store, but its check record could not be written ({e}). Use Check now to record it."));
        Ok(Saved {
            replaced: old.is_some(),
            warning,
        })
    }

    /// Removes the key from the key store (confirmed in the UI first) and then its record.
    pub fn remove(&self, env: &str) -> Result<(), String> {
        let _guard = self.op.lock().map_err(|_| "credential lock")?;
        self.store
            .delete(env)
            .map_err(|e| format!("{} Nothing was removed.", e.message()))?;
        match self.store.exists(env) {
            Ok(false) => {}
            Ok(true) => return Err(
                "The key store still holds the key after removing it. Nothing else was changed."
                    .into(),
            ),
            Err(e) => {
                return Err(format!(
                    "{} Studio could not confirm the removal.",
                    e.message()
                ));
            }
        }
        // The key is gone; a stale record would only be reconciled away later.
        let _ = self.db.delete_credential_meta(env);
        Ok(())
    }

    /// The state of each variable, reconciling records with the key store: a record without a
    /// stored key is deleted (the key store is the truth).
    pub fn states(&self, envs: &[String]) -> Result<Vec<(String, KeyState)>, StoreError> {
        let metas = self.db.credential_metas().unwrap_or_default();
        let mut names: Vec<String> = envs.to_vec();
        for (env, _) in &metas {
            if !names.contains(env) {
                names.push(env.clone());
            }
        }
        let mut out = Vec::new();
        for env in names {
            let exists = self.store.exists(&env)?;
            let meta = metas
                .iter()
                .find(|(e, _)| *e == env)
                .map(|(_, m)| m.clone());
            let state = match (exists, meta) {
                (true, Some(meta)) => KeyState::Saved { meta },
                (true, None) => KeyState::SavedNoRecord,
                (false, Some(_)) => {
                    let _ = self.db.delete_credential_meta(&env);
                    KeyState::NotSet
                }
                (false, None) => KeyState::NotSet,
            };
            out.push((env, state));
        }
        Ok(out)
    }

    /// Which provider a stored record belongs to (for keys whose service left the catalogue).
    pub fn provider_of(&self, env: &str) -> Option<String> {
        self.db
            .credential_metas()
            .ok()?
            .into_iter()
            .find(|(e, _)| e == env)
            .map(|(_, m)| m.provider_id)
    }

    fn previous_state(&self, env: &str, old: Option<&Secret>) -> &'static str {
        let now = self.store.get(env);
        match (old, now) {
            (Some(o), Ok(Some(n))) if o.same_as(&n) => "Your previous key is unchanged.",
            (None, Ok(None)) => "Nothing was saved.",
            _ => {
                "Studio could not confirm what the key store holds now; check it in Settings › Providers."
            }
        }
    }
}

impl Db {
    fn upsert_credential_meta(
        &self,
        env: &str,
        provider: &str,
        result: CheckResult,
    ) -> Result<(), AppError> {
        let checked = matches!(result, CheckResult::Ok | CheckResult::Refused);
        self.lock()?.execute(
            "INSERT INTO credential_meta (env_name, provider_id, saved_at, checked_at, check_result)
             VALUES (?1, ?2, strftime('%Y-%m-%d %H:%M:%S', 'now'),
                     CASE WHEN ?3 THEN strftime('%Y-%m-%d %H:%M:%S', 'now') END, ?4)
             ON CONFLICT(env_name) DO UPDATE SET provider_id = excluded.provider_id,
               saved_at = excluded.saved_at, checked_at = excluded.checked_at,
               check_result = excluded.check_result",
            params![env, provider, checked, result.as_str()],
        )?;
        Ok(())
    }

    fn set_credential_check(&self, env: &str, result: CheckResult) -> Result<(), AppError> {
        let conn = self.lock()?;
        let changed = conn.execute(
            "UPDATE credential_meta SET checked_at = strftime('%Y-%m-%d %H:%M:%S', 'now'),
             check_result = ?2 WHERE env_name = ?1",
            params![env, result.as_str()],
        )?;
        if changed == 0 {
            return Err(AppError::Invalid("no record for this key".into()));
        }
        Ok(())
    }

    pub(crate) fn insert_credential_meta_if_missing(
        &self,
        env: &str,
        provider: &str,
        result: CheckResult,
    ) -> Result<(), AppError> {
        let exists: Option<i64> = self
            .lock()?
            .query_row(
                "SELECT 1 FROM credential_meta WHERE env_name = ?1",
                [env],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            self.upsert_credential_meta(env, provider, result)?;
        } else {
            self.set_credential_check(env, result)?;
        }
        Ok(())
    }

    fn delete_credential_meta(&self, env: &str) -> Result<(), AppError> {
        self.lock()?
            .execute("DELETE FROM credential_meta WHERE env_name = ?1", [env])?;
        Ok(())
    }

    fn credential_metas(&self) -> Result<Vec<(String, Meta)>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT env_name, provider_id, saved_at, checked_at, check_result
             FROM credential_meta ORDER BY env_name",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                Meta {
                    provider_id: r.get(1)?,
                    saved_at: r.get(2)?,
                    checked_at: r.get(3)?,
                    check_result: CheckResult::parse(&r.get::<_, String>(4)?),
                },
            ))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

//! Settings › Providers (Phase F.1): list Explainroo's services, and check, keep and remove keys
//! in the operating system's key store. A key reaches Rust once, on save, and never goes back to
//! the webview. Nothing here can spend money: the only command a key is used with is an
//! allow-listed free check, and no stage receives a stored key.

use crate::commands::stages::env_report;
use crate::db::{AppError, Db};
use crate::services::credentials::vault::{CheckResult, KeyState, Saved, Vault};
use crate::services::credentials::{Secret, parse_key};
use crate::services::environment::{EnvironmentCache, ExplainrooState, child_path};
use crate::services::providers::{self, Catalogue, CheckOutcome, Explainroo, Voice};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;

/// Where isolated runs get their empty folders (inside Studio's data folder).
pub struct IsolationDir(pub PathBuf);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreStatus {
    pub available: bool,
    pub message: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyRow {
    pub env: String,
    pub provider_id: String,
    #[serde(flatten)]
    pub state: KeyState,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvidersView {
    pub store: StoreStatus,
    pub catalogue: Option<Catalogue>,
    pub catalogue_error: Option<String>,
    /// States of the variables Studio may keep, plus any key it already keeps.
    pub keys: Vec<KeyRow>,
    pub keys_error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveReply {
    /// `saved`, `refused`, `unreachable` or `failed`.
    pub outcome: &'static str,
    pub message: String,
    pub saved: Option<Saved>,
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Invalid(format!("background task failed: {e}")))
}

async fn explainroo(db: &Db, cache: &EnvironmentCache) -> Result<Explainroo, String> {
    let env = env_report(db, cache).await.map_err(|e| e.to_string())?;
    if !matches!(env.explainroo.status.state, ExplainrooState::Found) {
        return Err(
            "Explainroo is not set up yet. Choose its folder in Settings › Diagnostics.".into(),
        );
    }
    let root = env
        .explainroo
        .status
        .path
        .as_deref()
        .ok_or("Explainroo is not set up yet.")?;
    let node = env
        .tools
        .iter()
        .find(|t| t.id == "node")
        .and_then(|t| t.path.clone())
        .map(PathBuf::from)
        .ok_or("Node.js was not found. Check Settings › Diagnostics.")?;
    Ok(Explainroo {
        path_env: child_path(&node),
        entry: Path::new(root).join("bin/explainroo.js"),
        node,
    })
}

#[tauri::command]
pub async fn get_providers(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    vault: State<'_, Arc<Vault>>,
    isolation: State<'_, IsolationDir>,
) -> Result<ProvidersView, AppError> {
    let (catalogue, catalogue_error) = match explainroo(&db, &cache).await {
        Ok(er) => {
            let dir = isolation.0.clone();
            match blocking(move || providers::load_catalogue(&er, &dir)).await? {
                Ok(c) => (Some(c), None),
                Err(e) => (None, Some(e)),
            }
        }
        Err(e) => (None, Some(e)),
    };
    let vault = vault.inner().clone();
    let envs: Vec<String> = providers::FREE_CHECKS
        .iter()
        .map(|c| c.env.to_string())
        .collect();
    let (store, keys, keys_error) = blocking(move || {
        let store = match vault.status() {
            Ok(()) => StoreStatus {
                available: true,
                message: None,
            },
            Err(e) => StoreStatus {
                available: false,
                message: Some(e.message()),
            },
        };
        if !store.available {
            return (store, vec![], None);
        }
        match vault.states(&envs) {
            Ok(states) => {
                let rows = states
                    .into_iter()
                    .map(|(env, state)| KeyRow {
                        provider_id: providers::FREE_CHECKS
                            .iter()
                            .find(|c| c.env == env)
                            .map(|c| c.provider.to_string())
                            .or_else(|| vault.provider_of(&env))
                            .unwrap_or_default(),
                        env,
                        state,
                    })
                    .collect();
                (store, rows, None)
            }
            Err(e) => (store, vec![], Some(e.message())),
        }
    })
    .await?;
    Ok(ProvidersView {
        store,
        catalogue,
        catalogue_error,
        keys,
        keys_error,
    })
}

/// The service must be one Studio can check for free, and the installed Explainroo must name the
/// same variable for it.
async fn checked_service(
    db: &Db,
    cache: &EnvironmentCache,
    isolation: &Path,
    provider_id: &str,
) -> Result<(Explainroo, &'static providers::FreeCheck, String), AppError> {
    let check = providers::free_check(provider_id).ok_or_else(|| {
        AppError::Invalid("Studio cannot keep keys for this service yet. Set it up with \"explainroo connect\" in a terminal.".into())
    })?;
    let er = explainroo(db, cache).await.map_err(AppError::Invalid)?;
    let (er2, dir) = (er.clone(), isolation.to_path_buf());
    let catalogue = blocking(move || providers::load_catalogue(&er2, &dir))
        .await?
        .map_err(AppError::Invalid)?;
    let service = catalogue
        .services
        .iter()
        .find(|s| s.id == provider_id && s.storable)
        .ok_or_else(|| {
            AppError::Invalid(format!(
                "The installed Explainroo does not list {provider_id} with the key Studio expects ({}), so Studio will not keep a key for it.",
                check.env
            ))
        })?;
    Ok((er, check, service.name.clone()))
}

/// Checks a pasted key for free and keeps it only if the check passes (or, when the provider
/// could not be reached, only if `save_untested` was chosen).
#[tauri::command]
pub async fn save_provider_key(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    vault: State<'_, Arc<Vault>>,
    isolation: State<'_, IsolationDir>,
    provider_id: String,
    key: String,
    save_untested: bool,
) -> Result<SaveReply, AppError> {
    // The key becomes a Secret before anything else can copy or print it.
    let key: Secret = parse_key(key).map_err(AppError::Invalid)?;
    let (er, check, name) = checked_service(&db, &cache, &isolation.0, &provider_id).await?;
    let vault = vault.inner().clone();
    let dir = isolation.0.clone();
    let provider = check.provider;
    blocking(move || {
        let outcome = providers::check_key(&er, &dir, provider, &key)?;
        let (result, verdict) = match outcome {
            CheckOutcome::Accepted { voices } => (
                CheckResult::Ok,
                format!("{name} accepted the key ({voices} voices available)."),
            ),
            CheckOutcome::Unreachable { message } if save_untested => (
                CheckResult::Untested,
                format!("{name} could not be reached ({message}), so the key was saved without a check."),
            ),
            CheckOutcome::Unreachable { message } => {
                return Ok(SaveReply {
                    outcome: "unreachable",
                    message: format!("{name} could not be reached, so the key could not be checked: {message} Nothing was saved."),
                    saved: None,
                });
            }
            CheckOutcome::Refused { message } => {
                return Ok(SaveReply {
                    outcome: "refused",
                    message: format!("{name} refused the key: {message} Nothing was saved."),
                    saved: None,
                });
            }
            CheckOutcome::Failed { message } => {
                return Ok(SaveReply {
                    outcome: "failed",
                    message: format!("The key could not be checked: {message} Nothing was saved."),
                    saved: None,
                });
            }
        };
        let saved = vault.save(check.env, provider, &key, result)?;
        Ok::<_, String>(SaveReply {
            outcome: "saved",
            message: format!(
                "{verdict} {} in your key store.",
                if saved.replaced { "It replaced the previous key" } else { "It is saved" }
            ),
            saved: Some(saved),
        })
    })
    .await?
    .map_err(AppError::Invalid)
}

/// Checks the stored key again (free) and records the result. A provider that cannot be reached
/// changes nothing.
#[tauri::command]
pub async fn check_provider_key(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    vault: State<'_, Arc<Vault>>,
    isolation: State<'_, IsolationDir>,
    provider_id: String,
) -> Result<SaveReply, AppError> {
    let (er, check, name) = checked_service(&db, &cache, &isolation.0, &provider_id).await?;
    let vault = vault.inner().clone();
    let db = db.inner().clone();
    let dir = isolation.0.clone();
    blocking(move || {
        let key = vault
            .load(check.env)?
            .ok_or_else(|| format!("No {name} key is saved in your key store."))?;
        let outcome = providers::check_key(&er, &dir, check.provider, &key)?;
        drop(key);
        let (record, reply) = match outcome {
            CheckOutcome::Accepted { voices } => (
                Some(CheckResult::Ok),
                (
                    "saved",
                    format!("{name} accepted the saved key ({voices} voices available)."),
                ),
            ),
            CheckOutcome::Refused { message } => (
                Some(CheckResult::Refused),
                (
                    "refused",
                    format!("{name} refused the saved key: {message} Replace it or remove it."),
                ),
            ),
            CheckOutcome::Unreachable { message } => (
                None,
                (
                    "unreachable",
                    format!(
                        "{name} could not be reached: {message} The saved key was not changed."
                    ),
                ),
            ),
            CheckOutcome::Failed { message } => (
                None,
                ("failed", format!("The key could not be checked: {message}")),
            ),
        };
        if let Some(result) = record {
            // A key saved before its record was written (interrupted save) gets one now.
            db.insert_credential_meta_if_missing(check.env, check.provider, result)
                .map_err(|e| e.to_string())?;
        }
        Ok::<_, String>(SaveReply {
            outcome: reply.0,
            message: reply.1,
            saved: None,
        })
    })
    .await?
    .map_err(AppError::Invalid)
}

/// Removes a key from the key store (the UI asks for confirmation first). Explainroo's own key
/// file is never touched.
#[tauri::command]
pub async fn remove_provider_key(
    vault: State<'_, Arc<Vault>>,
    provider_id: String,
) -> Result<(), AppError> {
    let env = providers::free_check(&provider_id)
        .map(|c| c.env.to_string())
        .ok_or_else(|| AppError::Invalid("unknown service".into()))?;
    let vault = vault.inner().clone();
    blocking(move || vault.remove(&env))
        .await?
        .map_err(AppError::Invalid)
}

/// For the diagnostics report: names and states only, never a value.
#[tauri::command]
pub async fn credential_summary(vault: State<'_, Arc<Vault>>) -> Result<Vec<String>, AppError> {
    let vault = vault.inner().clone();
    blocking(move || {
        if let Err(e) = vault.status() {
            return vec![format!("Key store: unavailable ({})", e.message())];
        }
        let envs: Vec<String> = providers::FREE_CHECKS
            .iter()
            .map(|c| c.env.to_string())
            .collect();
        match vault.states(&envs) {
            Ok(states) => {
                let mut lines = vec!["Key store: available".to_string()];
                for (env, state) in states {
                    let s = match state {
                        KeyState::NotSet => "not set".to_string(),
                        KeyState::SavedNoRecord => "saved (no check recorded)".to_string(),
                        KeyState::Saved { meta } => format!(
                            "saved {}, last check: {:?}",
                            meta.saved_at, meta.check_result
                        ),
                    };
                    lines.push(format!("{env}: {s}"));
                }
                lines
            }
            Err(e) => vec![format!("Key store: {}", e.message())],
        }
    })
    .await
}

/// The voices the stored key may use, for choosing a project's voice (free; names and ids only).
#[tauri::command]
pub async fn list_provider_voices(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    vault: State<'_, Arc<Vault>>,
    isolation: State<'_, IsolationDir>,
    provider_id: String,
) -> Result<Vec<Voice>, AppError> {
    let (er, check, name) = checked_service(&db, &cache, &isolation.0, &provider_id).await?;
    let vault = vault.inner().clone();
    let dir = isolation.0.clone();
    blocking(move || {
        let key = vault
            .load(check.env)?
            .ok_or_else(|| format!("No {name} key is saved in your key store."))?;
        providers::list_voices(&er, &dir, check.provider, &key)
    })
    .await?
    .map_err(AppError::Invalid)
}

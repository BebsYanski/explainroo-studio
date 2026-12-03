//! Environment detection, tool path choices and Explainroo's doctor. All read-only towards the
//! system: Studio stores the user's choices in its own settings and changes nothing else.

use crate::db::{AppError, Db};
use crate::services::environment::{
    self, DoctorReport, EnvironmentCache, EnvironmentReport, ExplainrooState, TOOL_KEYS, locate,
};
use std::path::Path;
use tauri::State;
use tauri_plugin_dialog::DialogExt;

fn settings_key(tool: &str) -> Result<&'static str, AppError> {
    TOOL_KEYS
        .iter()
        .find(|(t, _)| *t == tool)
        .map(|(_, k)| *k)
        .ok_or_else(|| AppError::Invalid(format!("unknown tool: {tool}")))
}

async fn report(
    db: &Db,
    cache: &EnvironmentCache,
    refresh: bool,
) -> Result<EnvironmentReport, AppError> {
    let settings = db.all_settings()?;
    let cache = cache.clone();
    // Version probes block; run them on the blocking pool, not the async workers.
    tauri::async_runtime::spawn_blocking(move || cache.get_or_build(&settings, refresh))
        .await
        .map_err(|e| AppError::Invalid(format!("environment check failed: {e}")))?
}

fn node_min(db: &Db) -> Result<locate::Version, AppError> {
    let settings = db.all_settings()?;
    let status =
        environment::explainroo_status(settings.get("explainroo_path").map(String::as_str));
    Ok(status
        .node_requirement
        .as_deref()
        .and_then(locate::parse_min_requirement)
        .unwrap_or(locate::DEFAULT_NODE_MIN))
}

/// The environment report. `refresh` re-probes; otherwise the last report is reused.
#[tauri::command]
pub async fn get_environment(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    refresh: Option<bool>,
) -> Result<EnvironmentReport, AppError> {
    report(&db, &cache, refresh.unwrap_or(false)).await
}

/// Stores a validated path for a tool, or clears the choice (`path: null`) to use detection.
/// Confirming a detected tool stores its detected path.
#[tauri::command]
pub async fn set_tool_path(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    tool: String,
    path: Option<String>,
) -> Result<EnvironmentReport, AppError> {
    let key = settings_key(&tool)?;
    match path {
        Some(p) => {
            let valid = environment::validate_tool_path(&tool, p.trim(), node_min(&db)?)?;
            db.put_setting(key, &valid)?;
        }
        None => db.delete_setting(key)?,
    }
    report(&db, &cache, true).await
}

/// Native file picker for a tool's executable. `None` when the user cancels.
#[tauri::command]
pub async fn choose_tool_path(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    tool: String,
) -> Result<Option<EnvironmentReport>, AppError> {
    let key = settings_key(&tool)?;
    let Some(picked) = app.dialog().file().blocking_pick_file() else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| AppError::Invalid(format!("invalid file: {e}")))?;
    let text = path
        .to_str()
        .ok_or_else(|| AppError::Invalid("path is not valid UTF-8".into()))?;
    let valid = environment::validate_tool_path(&tool, text, node_min(&db)?)?;
    db.put_setting(key, &valid)?;
    Ok(Some(report(&db, &cache, true).await?))
}

/// Stores an Explainroo folder after checking it is one (from a typed path or a suggestion).
#[tauri::command]
pub async fn set_explainroo_folder(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    path: String,
) -> Result<EnvironmentReport, AppError> {
    let trimmed = path.trim();
    let canon = dunce::canonicalize(Path::new(trimmed))
        .map_err(|e| AppError::Invalid(format!("cannot open {trimmed}: {e}")))?;
    let text = canon
        .to_str()
        .ok_or_else(|| AppError::Invalid("path is not valid UTF-8".into()))?;
    let status = environment::explainroo_status(Some(text));
    if status.state != ExplainrooState::Found {
        return Err(AppError::Invalid(format!(
            "{text} is not an Explainroo folder: {}",
            status.detail.unwrap_or_else(|| "not recognised".into())
        )));
    }
    db.set_setting("explainroo_path", text)?;
    report(&db, &cache, true).await
}

/// Native folder picker for the Explainroo folder. `None` when the user cancels.
#[tauri::command]
pub async fn choose_explainroo_folder(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
) -> Result<Option<EnvironmentReport>, AppError> {
    let Some(picked) = app.dialog().file().blocking_pick_folder() else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| AppError::Invalid(format!("invalid folder: {e}")))?;
    let text = path
        .to_str()
        .ok_or_else(|| AppError::Invalid("path is not valid UTF-8".into()))?
        .to_string();
    Ok(Some(set_explainroo_folder(db, cache, text).await?))
}

/// Runs Explainroo's own `doctor --json` (read-only; never `--fetch`).
#[tauri::command]
pub async fn run_explainroo_doctor(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
) -> Result<DoctorReport, AppError> {
    let env = report(&db, &cache, false).await?;
    let chrome = db.all_settings()?.get("chrome_path").cloned();
    tauri::async_runtime::spawn_blocking(move || environment::run_doctor(&env, chrome.as_deref()))
        .await
        .map_err(|e| AppError::Invalid(format!("doctor failed: {e}")))?
}

mod db;
mod projects;
mod scan;

use db::{AppError, Db};
use projects::{ImportOutcome, Project, ScanRoot};
use scan::ScanResult;
use serde::Serialize;
use std::collections::HashMap;
use tauri::{Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DbInfo {
    path: String,
    schema_version: usize,
}

#[tauri::command]
fn get_settings(db: State<'_, Db>) -> Result<HashMap<String, String>, AppError> {
    db.all_settings()
}

#[tauri::command]
fn set_setting(db: State<'_, Db>, key: String, value: String) -> Result<(), AppError> {
    db.set_setting(&key, &value)
}

#[tauri::command]
fn get_db_info(db: State<'_, Db>) -> Result<DbInfo, AppError> {
    Ok(DbInfo {
        path: db.path().display().to_string(),
        schema_version: db.schema_version()?,
    })
}

#[tauri::command]
fn list_scan_roots(db: State<'_, Db>) -> Result<Vec<ScanRoot>, AppError> {
    db.list_scan_roots()
}

/// Opens the native folder picker. The UI never supplies a path to register.
#[tauri::command]
async fn add_scan_root(app: tauri::AppHandle, db: State<'_, Db>) -> Result<Option<ScanRoot>, AppError> {
    let Some(picked) = app.dialog().file().blocking_pick_folder() else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| AppError::Invalid(format!("invalid folder: {e}")))?;
    Ok(Some(db.add_scan_root(&path)?))
}

#[tauri::command]
fn remove_scan_root(db: State<'_, Db>, id: i64) -> Result<bool, AppError> {
    db.remove_scan_root(id)
}

/// Read-only scan of every scan folder. Writes nothing; results are candidates, not projects.
#[tauri::command]
async fn scan_roots(db: State<'_, Db>) -> Result<ScanResult, AppError> {
    let roots = db.scan_root_paths()?;
    let registered = db.registered_paths()?;
    let mut result = tauri::async_runtime::spawn_blocking(move || scan::scan_roots(&roots))
        .await
        .map_err(|e| AppError::Invalid(format!("scan task failed: {e}")))?;
    for candidate in &mut result.candidates {
        candidate.registered = registered.contains(&candidate.path);
    }
    Ok(result)
}

#[tauri::command]
fn import_projects(db: State<'_, Db>, paths: Vec<String>) -> Result<Vec<ImportOutcome>, AppError> {
    db.import_paths(&paths)
}

/// Opens the native folder picker to register one project outside any scan folder.
#[tauri::command]
async fn add_single_project(app: tauri::AppHandle, db: State<'_, Db>) -> Result<Option<ImportOutcome>, AppError> {
    let Some(picked) = app.dialog().file().blocking_pick_folder() else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| AppError::Invalid(format!("invalid folder: {e}")))?;
    let text = path
        .to_str()
        .ok_or_else(|| AppError::Invalid("folder path is not valid UTF-8".to_string()))?
        .to_string();
    let mut outcomes = db.import_paths(&[text])?;
    Ok(outcomes.pop())
}

#[tauri::command]
fn list_projects(db: State<'_, Db>) -> Result<Vec<Project>, AppError> {
    db.list_projects()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let database = db::open(&dir.join("studio.db"))?;
            app.manage(database);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            set_setting,
            get_db_info,
            list_scan_roots,
            add_scan_root,
            remove_scan_root,
            scan_roots,
            import_projects,
            add_single_project,
            list_projects
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

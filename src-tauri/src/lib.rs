mod dashboard;
mod db;
mod detail;
mod projects;
mod scan;

use dashboard::Dashboard;
use db::{AppError, Db};
use detail::Detail;
use projects::{ImportOutcome, Project, ScanRoot};
use scan::ScanResult;
use serde::Serialize;
use std::collections::HashMap;
use tauri::{Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DbInfo {
    path: String,
    schema_version: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectDetail {
    project: Project,
    detail: Detail,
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
async fn add_scan_root(
    app: tauri::AppHandle,
    db: State<'_, Db>,
) -> Result<Option<ScanRoot>, AppError> {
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
async fn import_projects(
    db: State<'_, Db>,
    paths: Vec<String>,
) -> Result<Vec<ImportOutcome>, AppError> {
    db.import_paths(&paths)
}

/// Opens the native folder picker to register one project outside any scan folder.
#[tauri::command]
async fn add_single_project(
    app: tauri::AppHandle,
    db: State<'_, Db>,
) -> Result<Option<ImportOutcome>, AppError> {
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
async fn list_projects(db: State<'_, Db>) -> Result<Vec<Project>, AppError> {
    db.list_projects()
}

/// Read-only: existence checks plus a size-capped read of video.json.
#[tauri::command]
async fn get_project_detail(db: State<'_, Db>, id: i64) -> Result<ProjectDetail, AppError> {
    let project = db.get_project(id)?;
    let detail = detail::read_detail(std::path::Path::new(&project.path));
    Ok(ProjectDetail { project, detail })
}

/// Changes the display name stored in Studio's database only. The folder is never renamed.
#[tauri::command]
fn rename_project(db: State<'_, Db>, id: i64, name: String) -> Result<Project, AppError> {
    db.rename_project(id, &name)
}

#[tauri::command]
fn set_project_archived(db: State<'_, Db>, id: i64, archived: bool) -> Result<Project, AppError> {
    db.set_archived(id, archived)
}

#[tauri::command]
fn set_project_description(db: State<'_, Db>, id: i64, text: String) -> Result<Project, AppError> {
    db.set_description(id, &text)
}

/// Opens the project folder in the file manager. The path comes from the database by id,
/// never from the UI, and the folder must still exist.
#[tauri::command]
async fn open_project_folder(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    id: i64,
) -> Result<(), AppError> {
    let project = db.get_project(id)?;
    if !detail::is_available(std::path::Path::new(&project.path)) {
        return Err(AppError::Invalid(
            "the project folder is missing".to_string(),
        ));
    }
    app.opener()
        .open_path(project.path, None::<&str>)
        .map_err(|e| AppError::Invalid(format!("could not open the folder: {e}")))
}

/// Dashboard data: counts, recent projects and Explainroo detection. Read-only apart from
/// refreshing each project's `missing` flag.
#[tauri::command]
async fn get_dashboard(db: State<'_, Db>) -> Result<Dashboard, AppError> {
    db.dashboard()
}

/// Records that the user opened a project page (drives "recently opened").
#[tauri::command]
async fn mark_project_opened(db: State<'_, Db>, id: i64) -> Result<(), AppError> {
    db.mark_opened(id)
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
            list_projects,
            get_project_detail,
            rename_project,
            set_project_archived,
            set_project_description,
            open_project_folder,
            get_dashboard,
            mark_project_opened
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

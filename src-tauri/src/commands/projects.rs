//! Scan folders, project registration and project metadata.

use crate::db::{AppError, Db};
use crate::services::environment::EnvironmentCache;
use crate::services::projects::detail::{self, Detail};
use crate::services::projects::scan::{self, ScanResult};
use crate::services::projects::{ImportOutcome, Project, ScanRoot};
use serde::Serialize;
use tauri::State;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDetail {
    project: Project,
    detail: Detail,
}

#[tauri::command]
pub fn list_scan_roots(db: State<'_, Db>) -> Result<Vec<ScanRoot>, AppError> {
    db.list_scan_roots()
}

/// Opens the native folder picker. The UI never supplies a path to register.
#[tauri::command]
pub async fn add_scan_root(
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
pub fn remove_scan_root(db: State<'_, Db>, id: i64) -> Result<bool, AppError> {
    db.remove_scan_root(id)
}

/// Read-only scan of every scan folder. Writes nothing; results are candidates, not projects.
#[tauri::command]
pub async fn scan_roots(db: State<'_, Db>) -> Result<ScanResult, AppError> {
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
pub async fn import_projects(
    db: State<'_, Db>,
    paths: Vec<String>,
) -> Result<Vec<ImportOutcome>, AppError> {
    db.import_paths(&paths)
}

/// Opens the native folder picker to register one project outside any scan folder.
#[tauri::command]
pub async fn add_single_project(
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
pub async fn list_projects(db: State<'_, Db>) -> Result<Vec<Project>, AppError> {
    db.list_projects()
}

/// Read-only: existence checks plus a size-capped read of video.json.
#[tauri::command]
pub async fn get_project_detail(db: State<'_, Db>, id: i64) -> Result<ProjectDetail, AppError> {
    let project = db.get_project(id)?;
    let detail = detail::read_detail(std::path::Path::new(&project.path));
    Ok(ProjectDetail { project, detail })
}

/// Changes the display name stored in Studio's database only. The folder is never renamed.
#[tauri::command]
pub fn rename_project(db: State<'_, Db>, id: i64, name: String) -> Result<Project, AppError> {
    db.rename_project(id, &name)
}

#[tauri::command]
pub fn set_project_archived(
    db: State<'_, Db>,
    id: i64,
    archived: bool,
) -> Result<Project, AppError> {
    db.set_archived(id, archived)
}

#[tauri::command]
pub fn set_project_description(
    db: State<'_, Db>,
    id: i64,
    text: String,
) -> Result<Project, AppError> {
    db.set_description(id, &text)
}

/// Opens the project folder in the file manager. The path comes from the database by id,
/// never from the UI, and the folder must still exist.
#[tauri::command]
pub async fn open_project_folder(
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

/// Records that the user opened a project page (drives "recently opened").
#[tauri::command]
pub async fn mark_project_opened(db: State<'_, Db>, id: i64) -> Result<(), AppError> {
    db.mark_opened(id)
}

/// Opens the project folder in Visual Studio Code (detected). Argument-based, no shell; the editor
/// is started detached and Studio does not wait for it.
#[tauri::command]
pub async fn open_project_in_editor(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    id: i64,
) -> Result<(), AppError> {
    let project = db.get_project(id)?;
    if !detail::is_available(std::path::Path::new(&project.path)) {
        return Err(AppError::Invalid(
            "the project folder is missing".to_string(),
        ));
    }
    let settings = db.all_settings()?;
    let cache = cache.inner().clone();
    let env = tauri::async_runtime::spawn_blocking(move || cache.get_or_build(&settings, false))
        .await
        .map_err(|e| AppError::Invalid(format!("environment check failed: {e}")))??;
    let code = env
        .tools
        .iter()
        .find(|t| t.id == "vscode")
        .and_then(|t| t.path.clone())
        .ok_or_else(|| AppError::Invalid("Visual Studio Code was not found.".into()))?;
    let mut child = std::process::Command::new(code)
        .arg(&project.path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| AppError::Invalid(format!("could not start VS Code: {e}")))?;
    // Reap the launcher when it exits so it does not linger as a zombie.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

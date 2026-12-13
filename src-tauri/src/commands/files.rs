//! Project files: list, read, save (with conflict detection and backups), backups and restore.

use crate::db::{AppError, Db};
use crate::services::files::{
    self, BackupEntry, Backups, FileContent, FileEntry, SaveOutcome, Stamp, Target,
};
use std::path::PathBuf;
use tauri::State;

fn project_dir(db: &Db, id: i64) -> Result<PathBuf, AppError> {
    Ok(PathBuf::from(db.get_project(id)?.path))
}

#[tauri::command]
pub async fn list_project_files(
    db: State<'_, Db>,
    project_id: i64,
) -> Result<Vec<FileEntry>, AppError> {
    let dir = project_dir(&db, project_id)?;
    tauri::async_runtime::spawn_blocking(move || files::list(&dir))
        .await
        .map_err(|e| AppError::Invalid(format!("listing failed: {e}")))
}

#[tauri::command]
pub async fn read_project_file(
    db: State<'_, Db>,
    project_id: i64,
    rel_path: String,
) -> Result<FileContent, AppError> {
    files::read(&project_dir(&db, project_id)?, &rel_path)
}

#[tauri::command]
pub async fn project_file_stamp(
    db: State<'_, Db>,
    project_id: i64,
    rel_path: String,
) -> Result<Stamp, AppError> {
    files::stamp(&project_dir(&db, project_id)?, &rel_path)
}

/// Saves only if the file still has the hash the editor loaded (`expected`); otherwise reports a
/// conflict and writes nothing.
#[tauri::command]
pub async fn save_project_file(
    db: State<'_, Db>,
    backups: State<'_, Backups>,
    project_id: i64,
    rel_path: String,
    text: String,
    expected: String,
) -> Result<SaveOutcome, AppError> {
    let dir = project_dir(&db, project_id)?;
    backups.save(
        &Target {
            db: &db,
            project_id,
            dir: &dir,
        },
        &rel_path,
        &text,
        &expected,
        "save",
    )
}

#[tauri::command]
pub async fn list_file_backups(
    db: State<'_, Db>,
    project_id: i64,
    rel_path: String,
) -> Result<Vec<BackupEntry>, AppError> {
    db.list_backups(project_id, &rel_path)
}

#[tauri::command]
pub async fn restore_file_backup(
    db: State<'_, Db>,
    backups: State<'_, Backups>,
    project_id: i64,
    backup_id: i64,
    expected: String,
) -> Result<SaveOutcome, AppError> {
    let dir = project_dir(&db, project_id)?;
    backups.restore(
        &Target {
            db: &db,
            project_id,
            dir: &dir,
        },
        backup_id,
        &expected,
    )
}

//! Settings and database information.

use crate::db::{AppError, Db};
use crate::services::environment::EnvironmentCache;
use serde::Serialize;
use std::collections::HashMap;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DbInfo {
    path: String,
    schema_version: usize,
}

#[tauri::command]
pub fn get_settings(db: State<'_, Db>) -> Result<HashMap<String, String>, AppError> {
    db.all_settings()
}

#[tauri::command]
pub fn set_setting(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    key: String,
    value: String,
) -> Result<(), AppError> {
    db.set_setting(&key, &value)?;
    if key == "explainroo_path" {
        cache.invalidate();
    }
    Ok(())
}

#[tauri::command]
pub fn get_db_info(db: State<'_, Db>) -> Result<DbInfo, AppError> {
    Ok(DbInfo {
        path: db.path().display().to_string(),
        schema_version: db.schema_version()?,
    })
}

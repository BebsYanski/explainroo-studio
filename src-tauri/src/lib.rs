mod db;

use db::{AppError, Db};
use serde::Serialize;
use std::collections::HashMap;
use tauri::{Manager, State};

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let database = db::open(&dir.join("studio.db"))?;
            app.manage(database);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![get_settings, set_setting, get_db_info])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

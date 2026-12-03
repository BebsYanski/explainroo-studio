mod commands;
mod db;
mod services;

use tauri::Manager;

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
            commands::settings::get_settings,
            commands::settings::set_setting,
            commands::settings::get_db_info,
            commands::projects::list_scan_roots,
            commands::projects::add_scan_root,
            commands::projects::remove_scan_root,
            commands::projects::scan_roots,
            commands::projects::import_projects,
            commands::projects::add_single_project,
            commands::projects::list_projects,
            commands::projects::get_project_detail,
            commands::projects::rename_project,
            commands::projects::set_project_archived,
            commands::projects::set_project_description,
            commands::projects::open_project_folder,
            commands::dashboard::get_dashboard,
            commands::projects::mark_project_opened
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

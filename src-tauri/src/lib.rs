mod commands;
mod db;
pub mod selftest;
mod services;

use services::batch::Batches;
use services::runner::{Runner, RunnerConfig};
use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // The media server starts first so the Content Security Policy can name its exact origin.
    let media = services::media_server::MediaServer::start();
    let mut context = tauri::generate_context!();
    services::csp::apply(context.config_mut(), media.origin().as_deref());
    let dev_url = context
        .config()
        .build
        .dev_url
        .clone()
        .filter(|_| tauri::is_dev());
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            // The main window is built here (`create: false` in tauri.conf.json) so it can refuse
            // navigation away from the app and new windows; see services::csp.
            let main = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == "main")
                .cloned()
                .ok_or("tauri.conf.json has no main window")?;
            tauri::WebviewWindowBuilder::from_config(app.handle(), &main)?
                .on_navigation(move |url| {
                    let allowed = services::csp::is_app_url(url, dev_url.as_ref());
                    if !allowed {
                        eprintln!("[studio] refused navigation to {url}");
                    }
                    allowed
                })
                .on_new_window(|url, _| {
                    eprintln!("[studio] refused a new window for {url}");
                    tauri::webview::NewWindowResponse::Deny
                })
                .build()?;
            let dir = app.path().app_data_dir()?;
            let database = db::open(&dir.join("studio.db"))?;
            let observer = Arc::new(commands::runs::TauriObserver(app.handle().clone()));
            let runner = Runner::new(
                database.clone(),
                observer,
                RunnerConfig::new(dir.join("logs")),
            )?;
            let cache = services::environment::EnvironmentCache::default();
            // Provider keys (Phase F): only in the operating system's key store.
            let vault = Arc::new(services::credentials::vault::Vault::new(
                Arc::new(services::credentials::store::KeyringStore::new(
                    services::credentials::store::SERVICE,
                )),
                database.clone(),
            ));
            // Empty folders for isolated Explainroo runs; leftovers of an interrupted run go.
            let isolation = dir.join("isolation");
            let _ = std::fs::remove_dir_all(&isolation);
            let stage_keys = Arc::new(services::credentials::stage_keys::StageKeys::new(
                vault.clone(),
                isolation.clone(),
            ));
            app.manage(vault);
            app.manage(commands::providers::IsolationDir(isolation));
            app.manage(stage_keys.clone());
            let batches = Batches::new(
                database.clone(),
                Arc::new(commands::batches::AppLauncher {
                    db: database.clone(),
                    cache: cache.clone(),
                    keys: stage_keys,
                    runner: runner.clone(),
                }),
                Arc::new(commands::batches::TauriBatchObserver(app.handle().clone())),
            )?;
            app.manage(database.clone());
            app.manage(runner);
            app.manage(batches);
            app.manage(cache);
            app.manage(services::files::Backups {
                root: dir.join("backups").join("files"),
            });
            app.manage(media);
            app.manage(Arc::new(services::assets::thumbs::Thumbs::new(
                dir.join("cache").join("thumbnails"),
            )));
            app.manage(Arc::new(services::assets::DetailsCache::default()));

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
            commands::runs::list_runner_tasks,
            commands::runs::start_run,
            commands::runs::cancel_run,
            commands::runs::list_runs,
            commands::runs::get_active_runs,
            commands::runs::get_run_output,
            commands::runs::save_run_log,
            commands::projects::mark_project_opened,
            commands::projects::open_project_in_editor,
            commands::environment::get_environment,
            commands::environment::set_tool_path,
            commands::environment::choose_tool_path,
            commands::environment::set_explainroo_folder,
            commands::environment::choose_explainroo_folder,
            commands::environment::run_explainroo_doctor,
            commands::stages::list_stages,
            commands::stages::preflight_stage,
            commands::stages::acknowledge_explainroo_version,
            commands::stages::start_stage,
            commands::stages::get_project_spend,
            commands::stages::list_stage_images,
            commands::stages::read_output_image,
            commands::stages::open_output_image,
            commands::stages::video_preview,
            commands::stages::open_video,
            commands::create::get_create_catalog,
            commands::create::pick_location,
            commands::create::create_project,
            commands::batches::preflight_batch,
            commands::batches::start_batch,
            commands::batches::get_batch,
            commands::batches::decide_batch,
            commands::batches::cancel_batch,
            commands::files::list_project_files,
            commands::files::read_project_file,
            commands::files::project_file_stamp,
            commands::files::save_project_file,
            commands::files::list_file_backups,
            commands::files::restore_file_backup,
            commands::assets::list_project_assets,
            commands::assets::project_assets_signature,
            commands::assets::asset_details,
            commands::assets::asset_thumbnail,
            commands::assets::asset_media_url,
            commands::assets::open_asset,
            commands::assets::reveal_asset,
            commands::providers::get_providers,
            commands::providers::save_provider_key,
            commands::providers::check_provider_key,
            commands::providers::remove_provider_key,
            commands::providers::credential_summary,
            commands::providers::list_provider_voices
        ])
        .build(context)
        .expect("error while building tauri application")
        .run(|app, event| {
            // No process may outlive Studio: stop active runs when the app exits.
            if let tauri::RunEvent::Exit = event {
                // Batches first, so none starts another stage while its run is being stopped.
                if let Some(batches) = app.try_state::<Arc<Batches>>() {
                    batches.shutdown();
                }
                if let Some(runner) = app.try_state::<Arc<Runner>>() {
                    runner.shutdown();
                }
            }
        });
}

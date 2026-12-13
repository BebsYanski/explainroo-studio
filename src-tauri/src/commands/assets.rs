//! Asset browser commands. Read-only towards projects (see services/assets.rs); the webview gets
//! data URLs and loopback media URLs, never file-system access.

use crate::commands::stages::env_report;
use crate::db::{AppError, Db};
use crate::services::assets::{
    self, AssetDetails, AssetListing, DetailsCache, Kind, thumbs::Thumbs,
};
use crate::services::environment::EnvironmentCache;
use crate::services::media_server::MediaServer;
use std::path::{Path, PathBuf};
use tauri::State;

fn project_dir(db: &Db, id: i64) -> Result<PathBuf, AppError> {
    Ok(PathBuf::from(db.get_project(id)?.path))
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Invalid(format!("asset task failed: {e}")))
}

async fn tool(db: &Db, cache: &EnvironmentCache, id: &str) -> Option<PathBuf> {
    env_report(db, cache)
        .await
        .ok()?
        .tools
        .into_iter()
        .find(|t| t.id == id)
        .and_then(|t| t.path)
        .map(PathBuf::from)
}

#[tauri::command]
pub async fn list_project_assets(
    db: State<'_, Db>,
    project_id: i64,
) -> Result<AssetListing, AppError> {
    let dir = project_dir(&db, project_id)?;
    blocking(move || assets::list(&dir)).await
}

/// Cheap fingerprint for noticing outside changes (names, sizes, times).
#[tauri::command]
pub async fn project_assets_signature(
    db: State<'_, Db>,
    project_id: i64,
) -> Result<String, AppError> {
    let dir = project_dir(&db, project_id)?;
    blocking(move || assets::signature(&dir)).await
}

#[tauri::command]
pub async fn asset_details(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    details: State<'_, std::sync::Arc<DetailsCache>>,
    project_id: i64,
    rel_path: String,
) -> Result<AssetDetails, AppError> {
    let path = assets::resolve(&project_dir(&db, project_id)?, &rel_path)?;
    let ffprobe = match assets::kind_of(&rel_path) {
        Kind::Audio | Kind::Video => tool(&db, &cache, "ffprobe").await,
        _ => None,
    };
    let details = details.inner().clone();
    blocking(move || {
        details.get_or(&path, || {
            assets::details(&path, &rel_path, ffprobe.as_deref())
        })
    })
    .await
}

/// A small preview image as a data URL, or `None` for files without one (audio, fonts, ...).
#[tauri::command]
pub async fn asset_thumbnail(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    thumbs: State<'_, std::sync::Arc<Thumbs>>,
    project_id: i64,
    rel_path: String,
) -> Result<Option<String>, AppError> {
    let path = assets::resolve(&project_dir(&db, project_id)?, &rel_path)?;
    let ffmpeg = match assets::kind_of(&rel_path) {
        Kind::Video => tool(&db, &cache, "ffmpeg").await,
        _ => None,
    };
    let thumbs = thumbs.inner().clone();
    blocking(move || thumbs.get(&path, ffmpeg.as_deref()))
        .await?
        .map_err(AppError::Invalid)
}

/// Loopback URL for the full image, audio or video in the preview panel.
#[tauri::command]
pub async fn asset_media_url(
    db: State<'_, Db>,
    media: State<'_, MediaServer>,
    project_id: i64,
    rel_path: String,
) -> Result<String, AppError> {
    if !matches!(
        assets::kind_of(&rel_path),
        Kind::Image | Kind::Audio | Kind::Video
    ) {
        return Err(AppError::Invalid(format!(
            "{rel_path}: no preview for this kind of file"
        )));
    }
    let path = assets::resolve(&project_dir(&db, project_id)?, &rel_path)?;
    media.url_for(&path).map_err(AppError::Invalid)
}

fn opened(r: Result<(), tauri_plugin_opener::Error>, what: &str) -> Result<(), AppError> {
    r.map_err(|e| AppError::Invalid(format!("could not {what}: {e}")))
}

/// Opens the asset in the system's default application for its type.
#[tauri::command]
pub async fn open_asset(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    project_id: i64,
    rel_path: String,
) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    let path = assets::resolve(&project_dir(&db, project_id)?, &rel_path)?;
    opened(
        app.opener()
            .open_path(path.display().to_string(), None::<&str>),
        "open the file",
    )
}

/// Shows the asset in the system's file manager.
#[tauri::command]
pub async fn reveal_asset(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    project_id: i64,
    rel_path: String,
) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    let path = assets::resolve(&project_dir(&db, project_id)?, &rel_path)?;
    opened(
        app.opener().reveal_item_in_dir(Path::new(&path)),
        "show the file",
    )
}

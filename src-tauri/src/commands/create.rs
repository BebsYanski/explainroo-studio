//! New project via `explainroo init`: catalog of choices, folder picker, creation + registration.

use crate::db::{AppError, Db};
use crate::services::create::{self, Catalog, NewProject};
use crate::services::environment::{
    self, EnvironmentCache, EnvironmentReport, ExplainrooState, ToolSource, ToolState,
};
use crate::services::projects::{ImportStatus, Project};
use crate::services::stages::preflight::ACK_VERSION_KEY;
use std::path::{Path, PathBuf};
use tauri::State;
use tauri_plugin_dialog::DialogExt;

pub const DEFAULT_DIR_KEY: &str = "default_project_dir";

async fn env_report(db: &Db, cache: &EnvironmentCache) -> Result<EnvironmentReport, AppError> {
    let settings = db.all_settings()?;
    let cache = cache.clone();
    tauri::async_runtime::spawn_blocking(move || cache.get_or_build(&settings, false))
        .await
        .map_err(|e| AppError::Invalid(format!("environment check failed: {e}")))?
}

/// Node and the entry script, or why they cannot be used. `confirmed` requires a Node chosen in Studio.
fn tools(
    env: &EnvironmentReport,
    db: &Db,
    confirmed: bool,
) -> Result<(PathBuf, PathBuf), AppError> {
    let ex = &env.explainroo;
    let root = match (&ex.status.state, &ex.status.path) {
        (ExplainrooState::Found, Some(p)) => PathBuf::from(p),
        _ => {
            return Err(AppError::Invalid(
                "Set the Explainroo folder in Diagnostics first.".into(),
            ));
        }
    };
    if confirmed && ex.version_matches != Some(true) {
        let v = ex.status.version.clone().unwrap_or_default();
        if db.all_settings()?.get(ACK_VERSION_KEY) != Some(&v) {
            return Err(AppError::Invalid(format!(
                "Explainroo {v} is untested with Studio. Acknowledge it on a project's Production stages first."
            )));
        }
    }
    let node = env
        .tools
        .iter()
        .find(|t| {
            t.id == "node"
                && t.state == ToolState::Ready
                && (!confirmed || t.source == ToolSource::Configured)
        })
        .and_then(|t| t.path.clone())
        .ok_or_else(|| {
            AppError::Invalid(
                if confirmed {
                    "Confirm which Node.js to use in Diagnostics first."
                } else {
                    "No suitable Node.js was found."
                }
                .into(),
            )
        })?;
    Ok((PathBuf::from(node), root.join("bin/explainroo.js")))
}

/// Themes, sizes, languages and free voices, as the installed Explainroo lists them.
#[tauri::command]
pub async fn get_create_catalog(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
) -> Result<Catalog, AppError> {
    let env = env_report(&db, &cache).await?;
    let (node, entry) = tools(&env, &db, false)?;
    tauri::async_runtime::spawn_blocking(move || {
        let path = environment::child_path(&node);
        let themes = create::listing(&node, &entry, &["themes", "--json"], path.clone())?;
        let formats = create::listing(&node, &entry, &["formats", "--json"], path.clone())?;
        let voices = create::listing(
            &node,
            &entry,
            &["voices", "--provider=kokoro", "--json"],
            path,
        )?;
        create::parse_catalog(&themes, &formats, &voices)
    })
    .await
    .map_err(|e| AppError::Invalid(format!("catalog failed: {e}")))?
    .map_err(AppError::Invalid)
}

/// Native folder picker for where a new project goes. `None` when cancelled.
#[tauri::command]
pub async fn pick_location(app: tauri::AppHandle) -> Result<Option<String>, AppError> {
    let Some(picked) = app.dialog().file().blocking_pick_folder() else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| AppError::Invalid(format!("invalid folder: {e}")))?;
    Ok(Some(
        path.to_str()
            .ok_or_else(|| AppError::Invalid("path is not valid UTF-8".into()))?
            .to_string(),
    ))
}

/// Creates a new project folder with `explainroo init` and registers it. Never touches an
/// existing folder; never deletes anything, even after a failure.
#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "one Tauri argument per form field keeps the IPC contract explicit"
)]
pub async fn create_project(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    parent: String,
    folder: String,
    title: String,
    theme: String,
    size: String,
    language: String,
    voice: String,
) -> Result<Project, AppError> {
    let env = env_report(&db, &cache).await?;
    let (node, entry) = tools(&env, &db, true)?;
    let catalog = get_create_catalog(db.clone(), cache.clone()).await?;
    let req = NewProject {
        parent: PathBuf::from(parent.trim()),
        folder,
        title,
        theme,
        size,
        language,
        voice,
    };
    let target = create::validate(&req, &catalog)?;
    let target_for_run = target.clone();
    let req_for_run = req.clone();
    tauri::async_runtime::spawn_blocking(move || {
        create::run_init(
            &node,
            &entry,
            &target_for_run,
            &req_for_run,
            environment::child_path(&node),
        )
    })
    .await
    .map_err(|e| AppError::Invalid(format!("init failed: {e}")))??;

    let text = target
        .to_str()
        .ok_or_else(|| AppError::Invalid("path is not valid UTF-8".into()))?
        .to_string();
    let outcome = db
        .import_paths(&[text])?
        .pop()
        .ok_or_else(|| AppError::Invalid("registration failed".into()))?;
    if matches!(outcome.status, ImportStatus::Rejected) {
        return Err(AppError::Invalid(format!(
            "The project was created at {}, but could not be registered: {}",
            target.display(),
            outcome.message.unwrap_or_default()
        )));
    }
    if let Some(parent) = target.parent().and_then(Path::to_str) {
        db.put_setting(DEFAULT_DIR_KEY, parent)?;
    }
    db.list_projects()?
        .into_iter()
        .find(|p| Path::new(&p.path) == target)
        .ok_or_else(|| {
            AppError::Invalid("the new project was not found after registering it".into())
        })
}

//! Dashboard data.

use crate::db::{AppError, Db};
use crate::services::dashboard::{Dashboard, DependencyBrief};
use crate::services::environment::EnvironmentCache;
use tauri::State;

/// Dashboard data: counts, recent projects and Explainroo detection. Read-only apart from
/// refreshing each project's `missing` flag.
#[tauri::command]
pub async fn get_dashboard(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
) -> Result<Dashboard, AppError> {
    let mut dashboard = db.dashboard()?;
    let settings = db.all_settings()?;
    let cache = cache.inner().clone();
    // Probes run once and are cached; Re-check on the Diagnostics page refreshes them.
    if let Ok(Ok(env)) =
        tauri::async_runtime::spawn_blocking(move || cache.get_or_build(&settings, false)).await
    {
        dashboard.dependencies = env
            .tools
            .iter()
            .map(|t| DependencyBrief {
                id: t.id,
                label: t.label,
                state: t.state,
                required: t.required,
            })
            .collect();
    }
    Ok(dashboard)
}

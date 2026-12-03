//! Dashboard data.

use crate::db::{AppError, Db};
use crate::services::dashboard::Dashboard;
use tauri::State;

/// Dashboard data: counts, recent projects and Explainroo detection. Read-only apart from
/// refreshing each project's `missing` flag.
#[tauri::command]
pub async fn get_dashboard(db: State<'_, Db>) -> Result<Dashboard, AppError> {
    db.dashboard()
}

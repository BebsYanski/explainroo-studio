//! Process runs. In M4.1 only built-in diagnostic tasks can be started (no generic command endpoint).

use crate::db::{AppError, Db};
use crate::services::projects::detail;
use crate::services::runner::output::OutputLine;
use crate::services::runner::tasks::{self, TaskInfo};
use crate::services::runner::{RunObserver, RunOutput, RunRecord, Runner};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

pub const OUTPUT_EVENT: &str = "run-output";
pub const STATE_EVENT: &str = "run-state";

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct OutputEvent<'a> {
    run_id: i64,
    lines: &'a [OutputLine],
}

/// Forwards runner events to every window. The UI filters by run id.
pub struct TauriObserver(pub AppHandle);

impl RunObserver for TauriObserver {
    fn on_output(&self, run_id: i64, lines: &[OutputLine]) {
        let _ = self.0.emit(OUTPUT_EVENT, OutputEvent { run_id, lines });
    }
    fn on_state(&self, run: &RunRecord) {
        let _ = self.0.emit(STATE_EVENT, run);
    }
}

#[tauri::command]
pub fn list_runner_tasks() -> Vec<TaskInfo> {
    tasks::TASKS.to_vec()
}

/// Starts a built-in diagnostic task for a project. Fails if the project already has an active run.
#[tauri::command]
pub async fn start_run(
    db: State<'_, Db>,
    runner: State<'_, Arc<Runner>>,
    project_id: i64,
    task: String,
) -> Result<RunRecord, AppError> {
    let project = db.get_project(project_id)?;
    let dir = std::path::Path::new(&project.path);
    if !detail::is_available(dir) {
        return Err(AppError::Invalid("the project folder is missing".into()));
    }
    let spec = tasks::spec(&task, dir)?;
    runner.start(project_id, &tasks::stage_name(&task), "guided", spec)
}

#[tauri::command]
pub async fn cancel_run(
    runner: State<'_, Arc<Runner>>,
    run_id: i64,
) -> Result<RunRecord, AppError> {
    runner.cancel(run_id)
}

#[tauri::command]
pub async fn list_runs(
    runner: State<'_, Arc<Runner>>,
    project_id: i64,
    limit: Option<usize>,
) -> Result<Vec<RunRecord>, AppError> {
    runner.list_runs(project_id, limit.unwrap_or(20))
}

#[tauri::command]
pub async fn get_active_runs(runner: State<'_, Arc<Runner>>) -> Result<Vec<RunRecord>, AppError> {
    runner.active_runs()
}

#[tauri::command]
pub async fn get_run_output(
    runner: State<'_, Arc<Runner>>,
    run_id: i64,
) -> Result<RunOutput, AppError> {
    runner.output(run_id)
}

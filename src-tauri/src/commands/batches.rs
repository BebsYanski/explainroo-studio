//! Automatic mode: whole-batch preflight, start, decisions and cancel.

use crate::commands::stages::{self as stage_commands, Launch};
use crate::db::{AppError, Db};
use crate::services::batch::{
    self, BatchObserver, BatchPreflight, BatchView, Batches, Decision, LaunchRequest,
    StageLauncher, Step,
};
use crate::services::credentials::stage_keys::StageKeys;
use crate::services::environment::EnvironmentCache;
use crate::services::runner::{RunRecord, RunStatus, Runner};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

pub struct TauriBatchObserver(pub AppHandle);

impl BatchObserver for TauriBatchObserver {
    fn on_batch(&self, batch: &BatchView) {
        let _ = self.0.emit("batch-state", batch);
    }
}

/// Runs stages through the same checks and runner as guided mode.
pub struct AppLauncher {
    pub db: Db,
    pub cache: EnvironmentCache,
    pub keys: Arc<StageKeys>,
    pub runner: Arc<Runner>,
}

impl StageLauncher for AppLauncher {
    fn launch(&self, req: &LaunchRequest) -> Result<RunRecord, String> {
        tauri::async_runtime::block_on(stage_commands::launch(
            &self.db,
            &self.cache,
            &self.keys,
            &self.runner,
            Launch {
                project_id: req.project_id,
                stage: req.step.stage.clone(),
                options: req.step.options.clone(),
                confirmed: req.confirmed.clone(),
                batch_id: Some(req.batch_id.clone()),
            },
        ))
        .map_err(|e| e.to_string())
    }

    /// Waits until the runner has let go of the run, not just until its row is final: only then
    /// can the next stage start.
    fn wait(&self, run_id: i64) -> Result<RunRecord, String> {
        loop {
            let active = self.runner.active_runs().map_err(|e| e.to_string())?;
            if !active.iter().any(|r| r.id == run_id) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let run = self.runner.output(run_id).map_err(|e| e.to_string())?.run;
        if run.status == RunStatus::Running {
            return Err("The run ended, but its result could not be saved.".into());
        }
        Ok(run)
    }

    fn cancel(&self, run_id: i64) {
        // Fails only when the run has already ended.
        let _ = self.runner.cancel(run_id);
    }
}

async fn check(
    db: &Db,
    cache: &EnvironmentCache,
    keys: &Arc<StageKeys>,
    runner: &Runner,
    project_id: i64,
    steps: &[Step],
) -> Result<BatchPreflight, AppError> {
    let selected = batch::normalize(steps)?;
    let mut reports = Vec::new();
    for (step, _) in &selected {
        reports.push(
            stage_commands::prepare(
                db,
                cache,
                keys,
                runner,
                project_id,
                &step.stage,
                &step.options,
            )
            .await?
            .report,
        );
    }
    Ok(batch::combine(&selected, &reports))
}

#[tauri::command]
pub async fn preflight_batch(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    keys: State<'_, Arc<StageKeys>>,
    runner: State<'_, Arc<Runner>>,
    project_id: i64,
    steps: Vec<Step>,
) -> Result<BatchPreflight, AppError> {
    check(&db, &cache, &keys, &runner, project_id, &steps).await
}

/// Starts an automatic run after a fresh preflight of every selected stage.
#[tauri::command]
#[expect(clippy::too_many_arguments, reason = "five of them are Tauri state")]
pub async fn start_batch(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    keys: State<'_, Arc<StageKeys>>,
    runner: State<'_, Arc<Runner>>,
    batches: State<'_, Arc<Batches>>,
    project_id: i64,
    steps: Vec<Step>,
    confirmed: Vec<String>,
) -> Result<BatchView, AppError> {
    let report = check(&db, &cache, &keys, &runner, project_id, &steps).await?;
    if !report.ready {
        let why: Vec<&str> = report.blockers.iter().map(|b| b.message.as_str()).collect();
        return Err(AppError::Invalid(format!("Not ready: {}", why.join(" "))));
    }
    if let Some(c) = report
        .confirmations
        .iter()
        .find(|c| !confirmed.iter().any(|x| x == c.code))
    {
        return Err(AppError::Invalid(format!(
            "Needs your confirmation: {}",
            c.message
        )));
    }
    // Only what this preflight asked counts as confirmed; nothing can be approved in advance.
    let confirmed = confirmed
        .into_iter()
        .filter(|x| report.confirmations.iter().any(|c| c.code == x))
        .collect();
    batches.start(project_id, report.steps, confirmed)
}

#[tauri::command]
pub fn get_batch(
    batches: State<'_, Arc<Batches>>,
    project_id: i64,
) -> Result<Option<BatchView>, AppError> {
    batches.latest(project_id)
}

#[tauri::command]
pub fn decide_batch(
    batches: State<'_, Arc<Batches>>,
    batch_id: String,
    decision: Decision,
) -> Result<(), AppError> {
    batches.decide(&batch_id, decision)
}

#[tauri::command]
pub fn cancel_batch(batches: State<'_, Arc<Batches>>, batch_id: String) -> Result<(), AppError> {
    batches.cancel(&batch_id)
}

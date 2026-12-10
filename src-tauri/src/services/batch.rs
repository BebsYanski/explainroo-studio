//! Automatic mode (ARCHITECTURE 4.10): selected stages run one after another in dependency order.
//!
//! - Execution or verification failure: the batch is `halted`. The owner may retry that stage or
//!   end the batch; the stage is never skipped and never retried automatically.
//! - Check findings: the batch is `paused`. The owner continues, re-runs Check, or stops.
//! - A cancelled run cancels the batch.
//! - Decisions are stored. Nothing is resumed after a restart: open batches are closed.

use crate::db::{AppError, Db};
use crate::services::runner::{RunRecord, RunStatus};
use crate::services::stages::preflight::{Item, PreflightReport};
use crate::services::stages::{self, Stage};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const CHECK_FINDINGS: &str = "checkFindings";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub stage: String,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BatchStatus {
    Running,
    Paused,
    Halted,
    Completed,
    Cancelled,
}

impl BatchStatus {
    fn as_db(self) -> &'static str {
        match self {
            BatchStatus::Running => "running",
            BatchStatus::Paused => "paused",
            BatchStatus::Halted => "halted",
            BatchStatus::Completed => "completed",
            BatchStatus::Cancelled => "cancelled",
        }
    }
    fn from_db(s: &str) -> Self {
        match s {
            "running" => BatchStatus::Running,
            "paused" => BatchStatus::Paused,
            "completed" => BatchStatus::Completed,
            "cancelled" => BatchStatus::Cancelled,
            _ => BatchStatus::Halted,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    Continue,
    Retry,
    Stop,
}

impl Decision {
    fn as_db(self) -> &'static str {
        match self {
            Decision::Continue => "continue",
            Decision::Retry => "retry",
            Decision::Stop => "stop",
        }
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    #[serde(flatten)]
    pub step: Step,
    /// The latest run of this stage within the batch.
    pub run: Option<RunRecord>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BatchView {
    pub id: String,
    pub project_id: i64,
    pub status: BatchStatus,
    /// Why the batch is paused, halted or cancelled.
    pub reason: Option<String>,
    /// Index of the step that is running or waiting for a decision.
    pub position: usize,
    pub steps: Vec<StepView>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

pub struct LaunchRequest {
    pub batch_id: String,
    pub project_id: i64,
    pub step: Step,
    pub confirmed: Vec<String>,
}

/// Starts and waits for stage runs. All calls happen on the batch's own thread and may block.
pub trait StageLauncher: Send + Sync {
    /// Runs a fresh preflight and starts the stage; an error says why it was refused.
    fn launch(&self, req: &LaunchRequest) -> Result<RunRecord, String>;
    /// Blocks until the run is over and the project is free again.
    fn wait(&self, run_id: i64) -> Result<RunRecord, String>;
    fn cancel(&self, run_id: i64);
}

pub trait BatchObserver: Send + Sync {
    fn on_batch(&self, batch: &BatchView);
}

// ---------- selection and whole-batch preflight ----------

/// Validates the ticked stages and sorts them into the fixed order.
pub fn normalize(steps: &[Step]) -> Result<Vec<(Step, &'static Stage)>, AppError> {
    let mut out: Vec<(Step, &'static Stage)> = Vec::new();
    for s in steps {
        let stage = stages::stage(&s.stage)?;
        if !stage.in_batches {
            return Err(AppError::Invalid(format!(
                "{} cannot be part of an automatic run",
                stage.label
            )));
        }
        if out.iter().any(|(x, _)| x.stage == s.stage) {
            return Err(AppError::Invalid(format!(
                "{} is selected twice",
                stage.label
            )));
        }
        out.push((s.clone(), stage));
    }
    if out.is_empty() {
        return Err(AppError::Invalid("Select at least one stage.".into()));
    }
    out.sort_by_key(|(_, s)| s.order);
    Ok(out)
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BatchPreflight {
    pub ready: bool,
    /// Stages in the order they will run.
    pub steps: Vec<Step>,
    pub blockers: Vec<Item>,
    pub warnings: Vec<Item>,
    pub confirmations: Vec<Item>,
}

/// Merges the stages' preflight reports (same order as `steps`). What an earlier stage of the
/// batch provides is not demanded up front; every stage is checked again before it runs.
pub fn combine(steps: &[(Step, &'static Stage)], reports: &[PreflightReport]) -> BatchPreflight {
    let has = |id: &str| steps.iter().any(|(s, _)| s.stage == id);
    let draft_render = steps
        .iter()
        .any(|(s, _)| s.stage == "render" && s.options.iter().any(|o| o == "draft"));
    let final_render = has("render") && !draft_render;
    let mut out = BatchPreflight {
        ready: false,
        steps: steps.iter().map(|(s, _)| s.clone()).collect(),
        blockers: vec![],
        warnings: vec![],
        confirmations: vec![],
    };
    let add = |list: &mut Vec<Item>, item: &Item| {
        if !list.contains(item) {
            list.push(item.clone());
        }
    };
    for r in reports {
        for b in &r.blockers {
            // Verify needs the final video; a final render in this batch makes it.
            if !(b.code == "noVideo" && final_render) {
                add(&mut out.blockers, b);
            }
        }
        for w in &r.warnings {
            if !(w.code == "narrationMissing" && has("voice")) {
                add(&mut out.warnings, w);
            }
        }
        for c in &r.confirmations {
            // A Check inside the batch gives its own, newer verdict and pauses if needed.
            if !(c.code == CHECK_FINDINGS && has("check")) {
                add(&mut out.confirmations, c);
            }
        }
    }
    if draft_render && has("verify") {
        out.warnings.push(Item {
            code: "draftVerify",
            message: "Verify checks the final video (out/video.mp4), not the draft this run makes."
                .into(),
            action: None,
        });
    }
    out.ready = out.blockers.is_empty();
    out
}

// ---------- engine ----------

struct Ctl {
    id: String,
    project_id: i64,
    steps: Vec<Step>,
    cancel: AtomicBool,
    state: Mutex<State>,
}

struct State {
    position: usize,
    status: BatchStatus,
    current_run: Option<i64>,
    /// The run a pending decision is about.
    last_run: Option<i64>,
    confirmed: Vec<String>,
}

pub struct Batches {
    db: Db,
    launcher: Arc<dyn StageLauncher>,
    observer: Arc<dyn BatchObserver>,
    /// Open batches (running or waiting for a decision) by project.
    open: Mutex<HashMap<i64, Arc<Ctl>>>,
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Batches {
    /// Closes batches a previous session left open: they are never resumed silently.
    pub fn new(
        db: Db,
        launcher: Arc<dyn StageLauncher>,
        observer: Arc<dyn BatchObserver>,
    ) -> Result<Arc<Self>, AppError> {
        db.close_open_batches()?;
        Ok(Arc::new(Batches {
            db,
            launcher,
            observer,
            open: Mutex::default(),
        }))
    }

    pub fn is_open(&self, project_id: i64) -> bool {
        locked(&self.open).contains_key(&project_id)
    }

    pub fn latest(&self, project_id: i64) -> Result<Option<BatchView>, AppError> {
        let Some(mut view) = self.db.latest_batch(project_id)? else {
            return Ok(None);
        };
        if let Some(ctl) = locked(&self.open)
            .get(&project_id)
            .filter(|c| c.id == view.id)
        {
            view.position = locked(&ctl.state).position;
        }
        Ok(Some(view))
    }

    /// Starts a batch. The caller has already run the whole-batch preflight; `confirmed` holds
    /// only confirmations that preflight showed and the owner accepted.
    pub fn start(
        self: &Arc<Self>,
        project_id: i64,
        steps: Vec<Step>,
        confirmed: Vec<String>,
    ) -> Result<BatchView, AppError> {
        let id = crate::services::media_server::token().map_err(AppError::Invalid)?;
        let ctl = Arc::new(Ctl {
            id: id.clone(),
            project_id,
            steps,
            cancel: AtomicBool::new(false),
            state: Mutex::new(State {
                position: 0,
                status: BatchStatus::Running,
                current_run: None,
                last_run: None,
                confirmed,
            }),
        });
        {
            let mut open = locked(&self.open);
            if open.contains_key(&project_id) {
                return Err(AppError::Busy(
                    "An automatic run is already open for this project.".into(),
                ));
            }
            self.db.insert_batch(&id, project_id, &ctl.steps)?;
            open.insert(project_id, ctl.clone());
        }
        self.emit(&ctl);
        self.spawn(ctl);
        self.latest(project_id)?
            .ok_or_else(|| AppError::Invalid("the automatic run was not recorded".into()))
    }

    fn spawn(self: &Arc<Self>, ctl: Arc<Ctl>) {
        let me = Arc::clone(self);
        std::thread::spawn(move || me.drive(&ctl));
    }

    fn find(&self, batch_id: &str) -> Result<Arc<Ctl>, AppError> {
        locked(&self.open)
            .values()
            .find(|c| c.id == batch_id)
            .cloned()
            .ok_or_else(|| AppError::Invalid("This automatic run is over.".into()))
    }

    /// Runs stages until the batch completes, waits for a decision, or is cancelled.
    fn drive(&self, ctl: &Arc<Ctl>) {
        loop {
            let (step, confirmed) = {
                let state = locked(&ctl.state);
                match ctl.steps.get(state.position) {
                    None => {
                        drop(state);
                        return self.finish(ctl, BatchStatus::Completed, None);
                    }
                    Some(s) => (s.clone(), state.confirmed.clone()),
                }
            };
            if ctl.cancel.load(Ordering::SeqCst) {
                return self.finish(
                    ctl,
                    BatchStatus::Cancelled,
                    Some("Cancelled before the next stage."),
                );
            }
            let request = LaunchRequest {
                batch_id: ctl.id.clone(),
                project_id: ctl.project_id,
                step,
                confirmed,
            };
            let run = match self.launcher.launch(&request) {
                Ok(run) => run,
                Err(why) => return self.hold(ctl, BatchStatus::Halted, None, &why),
            };
            locked(&ctl.state).current_run = Some(run.id);
            self.emit(ctl);
            // cancel() sets the flag before it reads current_run, so one of the two sides sees it.
            if ctl.cancel.load(Ordering::SeqCst) {
                self.launcher.cancel(run.id);
            }
            let done = self.launcher.wait(run.id);
            locked(&ctl.state).current_run = None;
            let done = match done {
                Ok(d) => d,
                Err(why) => return self.hold(ctl, BatchStatus::Halted, Some(run.id), &why),
            };
            let summary = done.summary.clone().unwrap_or_default();
            match done.status {
                RunStatus::Succeeded => {
                    locked(&ctl.state).position += 1;
                    self.emit(ctl);
                }
                RunStatus::Cancelled => {
                    return self.finish(ctl, BatchStatus::Cancelled, Some(&summary));
                }
                _ if ctl.cancel.load(Ordering::SeqCst) => {
                    return self.finish(ctl, BatchStatus::Cancelled, Some(&summary));
                }
                RunStatus::Findings => {
                    return self.hold(ctl, BatchStatus::Paused, Some(run.id), &summary);
                }
                _ => return self.hold(ctl, BatchStatus::Halted, Some(run.id), &summary),
            }
        }
    }

    /// Stops and waits for the owner's decision.
    fn hold(&self, ctl: &Arc<Ctl>, status: BatchStatus, run: Option<i64>, reason: &str) {
        if ctl.cancel.load(Ordering::SeqCst) {
            return self.finish(ctl, BatchStatus::Cancelled, Some(reason));
        }
        {
            let mut state = locked(&ctl.state);
            state.status = status;
            state.last_run = run;
        }
        let _ = self.db.update_batch(&ctl.id, status, Some(reason), false);
        self.emit(ctl);
    }

    fn finish(&self, ctl: &Arc<Ctl>, status: BatchStatus, reason: Option<&str>) {
        locked(&ctl.state).status = status;
        let _ = self.db.update_batch(&ctl.id, status, reason, true);
        {
            let mut open = locked(&self.open);
            if open.get(&ctl.project_id).is_some_and(|c| c.id == ctl.id) {
                open.remove(&ctl.project_id);
            }
        }
        self.emit(ctl);
    }

    fn emit(&self, ctl: &Ctl) {
        if let Ok(Some(view)) = self.latest(ctl.project_id) {
            self.observer.on_batch(&view);
        }
    }

    /// Records and applies the owner's decision about a paused or halted batch.
    pub fn decide(self: &Arc<Self>, batch_id: &str, decision: Decision) -> Result<(), AppError> {
        let ctl = self.find(batch_id)?;
        let was;
        {
            let mut state = locked(&ctl.state);
            was = state.status;
            if !matches!(was, BatchStatus::Paused | BatchStatus::Halted) {
                return Err(AppError::Invalid(
                    "This automatic run is not waiting for a decision.".into(),
                ));
            }
            // Findings are never execution errors: only findings can be continued past.
            if decision == Decision::Continue && was != BatchStatus::Paused {
                return Err(AppError::Invalid(
                    "A failed stage cannot be skipped. Retry it or end the run.".into(),
                ));
            }
            self.db.insert_decision(&ctl.id, state.last_run, decision)?;
            if decision == Decision::Continue {
                state.position += 1;
                if !state.confirmed.iter().any(|c| c == CHECK_FINDINGS) {
                    state.confirmed.push(CHECK_FINDINGS.into());
                }
            }
            // Leaving the waiting state under the lock makes a second click a no-op error.
            state.status = BatchStatus::Running;
        }
        if decision == Decision::Stop {
            let end = if was == BatchStatus::Paused {
                BatchStatus::Cancelled
            } else {
                BatchStatus::Halted
            };
            self.finish(&ctl, end, Some("Ended by you."));
            return Ok(());
        }
        self.db
            .update_batch(&ctl.id, BatchStatus::Running, None, false)?;
        self.emit(&ctl);
        self.spawn(ctl);
        Ok(())
    }

    /// Cancels a batch: the active run is cancelled and no further stage starts.
    pub fn cancel(self: &Arc<Self>, batch_id: &str) -> Result<(), AppError> {
        let ctl = self.find(batch_id)?;
        if matches!(
            locked(&ctl.state).status,
            BatchStatus::Paused | BatchStatus::Halted
        ) {
            return self.decide(batch_id, Decision::Stop);
        }
        ctl.cancel.store(true, Ordering::SeqCst);
        let current = locked(&ctl.state).current_run;
        if let Some(run) = current {
            self.launcher.cancel(run);
        }
        Ok(())
    }

    /// Studio is closing: no batch may start another stage.
    pub fn shutdown(&self) {
        for ctl in locked(&self.open).values() {
            ctl.cancel.store(true, Ordering::SeqCst);
        }
    }
}

// ---------- storage ----------

impl Db {
    fn close_open_batches(&self) -> Result<(), AppError> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE batches SET status = 'halted', reason = 'Studio was closed before this run ended.',
                    finished_at = strftime('%Y-%m-%d %H:%M:%f', 'now')
             WHERE finished_at IS NULL",
            [],
        )?;
        Ok(())
    }

    fn insert_batch(&self, id: &str, project_id: i64, steps: &[Step]) -> Result<(), AppError> {
        let json = serde_json::to_string(steps).map_err(|e| AppError::Invalid(e.to_string()))?;
        self.lock()?.execute(
            "INSERT INTO batches (id, project_id, stages_json, status, started_at)
             VALUES (?1, ?2, ?3, 'running', strftime('%Y-%m-%d %H:%M:%f', 'now'))",
            params![id, project_id, json],
        )?;
        Ok(())
    }

    fn update_batch(
        &self,
        id: &str,
        status: BatchStatus,
        reason: Option<&str>,
        finished: bool,
    ) -> Result<(), AppError> {
        self.lock()?.execute(
            "UPDATE batches SET status = ?2, reason = ?3,
                    finished_at = CASE WHEN ?4 THEN strftime('%Y-%m-%d %H:%M:%f', 'now') END
             WHERE id = ?1",
            params![id, status.as_db(), reason, finished],
        )?;
        Ok(())
    }

    fn insert_decision(
        &self,
        batch: &str,
        run: Option<i64>,
        decision: Decision,
    ) -> Result<(), AppError> {
        self.lock()?.execute(
            "INSERT INTO batch_decisions (batch_id, run_id, decision, decided_at)
             VALUES (?1, ?2, ?3, strftime('%Y-%m-%d %H:%M:%f', 'now'))",
            params![batch, run, decision.as_db()],
        )?;
        Ok(())
    }

    fn latest_batch(&self, project_id: i64) -> Result<Option<BatchView>, AppError> {
        let row = self
            .lock()?
            .query_row(
                "SELECT id, stages_json, status, reason, started_at, finished_at FROM batches
                 WHERE project_id = ?1 ORDER BY started_at DESC, rowid DESC LIMIT 1",
                [project_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, Option<String>>(5)?,
                    ))
                },
            )
            .optional()?;
        let Some((id, json, status, reason, started_at, finished_at)) = row else {
            return Ok(None);
        };
        let steps: Vec<Step> = serde_json::from_str(&json).unwrap_or_default();
        let runs = self.batch_runs(&id)?;
        let steps: Vec<StepView> = steps
            .into_iter()
            .map(|step| StepView {
                run: runs
                    .iter()
                    .rev()
                    .find(|r| r.stage == format!("stage:{}", step.stage))
                    .cloned(),
                step,
            })
            .collect();
        let position = steps
            .iter()
            .position(|s| {
                s.run
                    .as_ref()
                    .is_none_or(|r| r.status != RunStatus::Succeeded)
            })
            .unwrap_or(steps.len());
        Ok(Some(BatchView {
            id,
            project_id,
            status: BatchStatus::from_db(&status),
            reason,
            position,
            steps,
            started_at,
            finished_at,
        }))
    }
}

#[cfg(test)]
mod tests;

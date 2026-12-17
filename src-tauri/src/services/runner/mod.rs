//! Process runner (ARCHITECTURE sections 4.7 to 4.9).
//!
//! - Processes are started from an argv array (`CommandSpec`), never through a shell.
//! - Each run leads its own process group, so cancellation reaches grandchildren.
//! - At most one active run per project, enforced here under a lock.
//! - stdout and stderr are read on their own threads, cleaned and redacted, numbered, written to a
//!   capped log file and delivered to the observer (the UI) in batches, so the UI never blocks.
//! - Cancel = interrupt the group, then terminate, then kill, with grace periods in between.
//! - A run's outcome is decided when the main process exits, not when its pipes close, so a
//!   leftover grandchild holding stdout cannot keep a run "running" forever.

pub mod child_env;
pub mod output;
pub mod process;
mod store;
pub mod tasks;

/// Run rows for other modules' tests.
#[cfg(test)]
pub mod store_test {
    pub use super::store::test_support::{finish, insert};
}

use crate::db::{AppError, Db};
use output::{OutputBuffer, OutputLine, Stream};
use process::Signal;
use serde::Serialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};
use store::NewRun;

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Running,
    Succeeded,
    Failed,
    Findings,
    Cancelled,
    Interrupted,
    Unverified,
}

impl RunStatus {
    pub fn as_db(self) -> &'static str {
        match self {
            RunStatus::Running => "running",
            RunStatus::Succeeded => "succeeded",
            RunStatus::Failed => "failed",
            RunStatus::Findings => "findings",
            RunStatus::Cancelled => "cancelled",
            RunStatus::Interrupted => "interrupted",
            RunStatus::Unverified => "unverified",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "running" => RunStatus::Running,
            "succeeded" => RunStatus::Succeeded,
            "findings" => RunStatus::Findings,
            "cancelled" => RunStatus::Cancelled,
            "interrupted" => RunStatus::Interrupted,
            "unverified" => RunStatus::Unverified,
            _ => RunStatus::Failed,
        }
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RunRecord {
    pub id: i64,
    pub project_id: i64,
    pub mode: String,
    pub stage: String,
    pub argv: Vec<String>,
    pub status: RunStatus,
    pub exit_code: Option<i32>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub duration_ms: Option<i64>,
    #[serde(skip)]
    pub log_path: Option<String>,
    pub log_truncated: bool,
    pub summary: Option<String>,
    pub explainroo_version: Option<String>,
    /// Verification details (checks, findings, facts) for stage runs.
    pub result: Option<serde_json::Value>,
    /// Runtime only: a cancel was requested and is in progress.
    pub cancel_requested: bool,
}

/// What the UI needs to show a run's output: a snapshot that live events continue from.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunOutput {
    pub run: RunRecord,
    pub lines: Vec<OutputLine>,
    /// Sequence number of the first line in `lines`; earlier lines are only in the log file.
    pub first_seq: u64,
    /// The log file was capped, or older lines were left out of this view.
    pub truncated: bool,
    pub active: bool,
}

/// Receives output batches and state changes (the Tauri event bridge, or a test recorder).
pub trait RunObserver: Send + Sync {
    fn on_output(&self, run_id: i64, lines: &[OutputLine]);
    fn on_state(&self, run: &RunRecord);
}

/// An argv-based command. There is deliberately no shell form.
#[derive(Clone, Debug)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    /// Credentials for this run only (Phase F): passed to the child after inherited credentials
    /// are scrubbed, never stored or shown, and removed exactly from all of the run's output.
    /// Nothing passes any in F.1.
    pub secret_env: Vec<(String, crate::services::credentials::Secret)>,
}

/// What a verifier sees when the main process has exited (not called after a cancel).
pub struct FinishInfo<'a> {
    pub exit_code: Option<i32>,
    /// Full stdout when the run captured it (JSON stages), otherwise empty.
    pub stdout: &'a str,
    /// Wall-clock start, for "written by this run" checks.
    pub started: SystemTime,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VerificationCheck {
    pub name: String,
    pub passed: bool,
    pub detail: String,
}

/// A verifier's verdict. It replaces the exit-code outcome (ARCHITECTURE D5).
pub struct Outcome {
    pub status: RunStatus,
    pub summary: String,
    pub checks: Vec<VerificationCheck>,
    /// Findings and facts for display, stored as `runs.result_json`.
    pub result: serde_json::Value,
}

pub type Verifier = Box<dyn FnOnce(&FinishInfo<'_>) -> Outcome + Send>;

/// Optional parts of a run: stage runs capture stdout and verify; diagnostics use neither.
#[derive(Default)]
pub struct RunExtras {
    /// Studio lines written to the console and log right after the command line.
    pub notes: Vec<String>,
    pub capture_stdout: bool,
    pub verifier: Option<Verifier>,
    pub explainroo_version: Option<String>,
    /// The automatic run this stage belongs to.
    pub batch_id: Option<String>,
}

/// Most stdout kept for a verifier (JSON stages print far less).
const MAX_CAPTURE: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct RunnerConfig {
    pub log_dir: PathBuf,
    pub log_cap_bytes: u64,
    pub memory_lines: usize,
    pub interrupt_grace: Duration,
    pub terminate_grace: Duration,
    pub batch_interval: Duration,
    /// How long to wait for the pipes to drain after the main process exits.
    pub drain_timeout: Duration,
}

impl RunnerConfig {
    pub fn new(log_dir: PathBuf) -> Self {
        RunnerConfig {
            log_dir,
            log_cap_bytes: 20 * 1024 * 1024,
            memory_lines: 5_000,
            interrupt_grace: Duration::from_secs(5),
            terminate_grace: Duration::from_secs(3),
            batch_interval: Duration::from_millis(50),
            drain_timeout: Duration::from_secs(1),
        }
    }
}

struct Active {
    record: RunRecord,
    pid: u32,
    started: Instant,
    started_wall: SystemTime,
    stdout_capture: Option<Mutex<String>>,
    verifier: Mutex<Option<Verifier>>,
    cancel_requested: AtomicBool,
    finished: AtomicBool,
    closing: AtomicBool,
    output: Mutex<OutputBuffer>,
    redactor: output::Redactor,
}

impl Active {
    fn push(&self, stream: Stream, text: impl Into<String>) {
        if let Ok(mut out) = self.output.lock() {
            out.push(stream, text.into());
        }
    }

    fn current(&self) -> RunRecord {
        let mut r = self.record.clone();
        r.cancel_requested = self.cancel_requested.load(Ordering::SeqCst);
        r
    }

    /// Sleeps up to `d`, returning early (true) once the run has finished.
    fn wait_finished(&self, d: Duration) -> bool {
        let end = Instant::now() + d;
        while Instant::now() < end {
            if self.finished.load(Ordering::SeqCst) {
                return true;
            }
            thread::sleep(Duration::from_millis(25));
        }
        self.finished.load(Ordering::SeqCst)
    }
}

pub struct Runner {
    db: Db,
    observer: Arc<dyn RunObserver>,
    cfg: RunnerConfig,
    /// Active runs by project id: the per-project mutex.
    active: Mutex<HashMap<i64, Arc<Active>>>,
    /// Process groups of runs that ended recently. A finished run's processes can take a moment to
    /// exit; they are still Studio's own, not "Explainroo running outside Studio".
    recent_groups: Mutex<std::collections::VecDeque<u32>>,
}

/// How many ended runs' process groups stay excluded from the external-process scan.
const RECENT_GROUPS: usize = 32;

impl Runner {
    /// Creates the runner and marks runs left over from a previous session as interrupted.
    pub fn new(
        db: Db,
        observer: Arc<dyn RunObserver>,
        cfg: RunnerConfig,
    ) -> Result<Arc<Self>, AppError> {
        db.mark_stale_runs_interrupted()?;
        Ok(Arc::new(Runner {
            db,
            observer,
            cfg,
            active: Mutex::new(HashMap::new()),
            recent_groups: Mutex::new(std::collections::VecDeque::new()),
        }))
    }

    fn lock_active(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, HashMap<i64, Arc<Active>>>, AppError> {
        self.active.lock().map_err(|_| AppError::Lock)
    }

    fn find(&self, run_id: i64) -> Result<Option<Arc<Active>>, AppError> {
        Ok(self
            .lock_active()?
            .values()
            .find(|a| a.record.id == run_id)
            .cloned())
    }

    /// Process groups Studio started: active runs and the most recently ended ones (excluded from
    /// the external-process scan).
    pub fn own_groups(&self) -> Result<Vec<u32>, AppError> {
        let mut groups: Vec<u32> = self.lock_active()?.values().map(|a| a.pid).collect();
        if let Ok(recent) = self.recent_groups.lock() {
            groups.extend(recent.iter().copied());
        }
        Ok(groups)
    }

    /// The active run of a project, if any.
    pub fn active_for(&self, project_id: i64) -> Result<Option<RunRecord>, AppError> {
        Ok(self.lock_active()?.get(&project_id).map(|a| a.current()))
    }

    pub fn latest_by_stage(&self, project_id: i64) -> Result<Vec<RunRecord>, AppError> {
        self.db.latest_runs_by_stage(project_id)
    }

    pub fn active_runs(&self) -> Result<Vec<RunRecord>, AppError> {
        Ok(self.lock_active()?.values().map(|a| a.current()).collect())
    }

    pub fn list_runs(&self, project_id: i64, limit: usize) -> Result<Vec<RunRecord>, AppError> {
        let active = self.lock_active()?;
        let mut runs = self.db.list_runs(project_id, limit)?;
        for r in &mut runs {
            if let Some(a) = active.values().find(|a| a.record.id == r.id) {
                r.cancel_requested = a.cancel_requested.load(Ordering::SeqCst);
            }
        }
        Ok(runs)
    }

    /// Starts a process for a project. Fails with `Busy` if the project already has an active run.
    /// A program that cannot be started is recorded as a failed run (and returned), not an error.
    pub fn start(
        self: &Arc<Self>,
        project_id: i64,
        stage: &str,
        mode: &str,
        spec: CommandSpec,
    ) -> Result<RunRecord, AppError> {
        self.start_with(project_id, stage, mode, spec, RunExtras::default())
    }

    /// Like `start`, with stdout capture, a verifier and the Explainroo version for stage runs.
    pub fn start_with(
        self: &Arc<Self>,
        project_id: i64,
        stage: &str,
        mode: &str,
        spec: CommandSpec,
        extras: RunExtras,
    ) -> Result<RunRecord, AppError> {
        // Holding the map lock from the check until insertion makes "one run per project" atomic.
        let mut active = self.lock_active()?;
        if let Some(a) = active.get(&project_id) {
            return Err(AppError::Busy(format!(
                "Run #{} is still active for this project. Wait for it to finish or cancel it.",
                a.record.id
            )));
        }

        // Stored and displayed argv is redacted (exact secrets of this run, then patterns); the
        // process itself receives the real arguments. Credentials go in the environment only.
        let redactor = output::Redactor::new(spec.secret_env.iter().map(|(_, v)| v.clone()));
        let mut argv = vec![redactor.all(&spec.program.display().to_string())];
        argv.extend(spec.args.iter().map(|a| redactor.all(a)));
        let mut record = self.db.insert_run(&NewRun {
            project_id,
            mode,
            stage,
            argv: &argv,
            explainroo_version: extras.explainroo_version.as_deref(),
            batch_id: extras.batch_id.as_deref(),
        })?;

        let log_file = fs::create_dir_all(&self.cfg.log_dir).ok().and_then(|_| {
            let path = self.cfg.log_dir.join(format!("run-{}.log", record.id));
            let file = File::create(&path).ok()?;
            let text = path.display().to_string();
            self.db.set_run_log_path(record.id, &text).ok()?;
            record.log_path = Some(text);
            Some(file)
        });
        let mut buffer = OutputBuffer::new(log_file, self.cfg.log_cap_bytes, self.cfg.memory_lines)
            .with_redactor(redactor.clone());
        buffer.push(Stream::Studio, format!("$ {}", shell_words(&argv)));
        for note in &extras.notes {
            buffer.push(Stream::Studio, note.clone());
        }

        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args)
            .current_dir(&spec.cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        child_env::scrub(&mut cmd);
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }
        for (k, v) in &spec.secret_env {
            cmd.env(k, v.expose());
        }
        process::configure(&mut cmd);

        let started = Instant::now();
        let started_wall = SystemTime::now();
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let msg = redactor.all(&format!("Could not start {}: {e}", spec.program.display()));
                buffer.push(Stream::Studio, msg.clone());
                buffer.finish_log();
                let rec = self
                    .db
                    .finish_run(record.id, RunStatus::Failed, None, 0, false, &msg)?
                    .unwrap_or(record);
                drop(active);
                self.observer.on_state(&rec);
                return Ok(rec);
            }
        };

        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let act = Arc::new(Active {
            record: record.clone(),
            pid,
            started,
            started_wall,
            stdout_capture: extras.capture_stdout.then(|| Mutex::new(String::new())),
            verifier: Mutex::new(extras.verifier),
            cancel_requested: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            closing: AtomicBool::new(false),
            output: Mutex::new(buffer),
            redactor,
        });
        active.insert(project_id, act.clone());
        drop(active);

        let (done_tx, done_rx) = mpsc::channel::<()>();
        if let Some(p) = stdout {
            spawn_reader(p, Stream::Stdout, act.clone(), done_tx.clone());
        } else {
            let _ = done_tx.send(());
        }
        if let Some(p) = stderr {
            spawn_reader(p, Stream::Stderr, act.clone(), done_tx.clone());
        } else {
            let _ = done_tx.send(());
        }
        drop(done_tx);
        let batcher = self.spawn_batcher(act.clone());

        self.observer.on_state(&record);
        let runner = Arc::clone(self);
        thread::Builder::new()
            .name(format!("run-{}-wait", record.id))
            .spawn(move || runner.wait_and_finish(child, act, done_rx, batcher))
            .map_err(|e| AppError::Invalid(format!("could not start the run monitor: {e}")))?;
        Ok(record)
    }

    fn spawn_batcher(&self, act: Arc<Active>) -> JoinHandle<()> {
        let observer = Arc::clone(&self.observer);
        let interval = self.cfg.batch_interval;
        thread::spawn(move || {
            while !act.closing.load(Ordering::SeqCst) {
                thread::sleep(interval);
                let lines = act
                    .output
                    .lock()
                    .map(|mut o| o.take_pending())
                    .unwrap_or_default();
                if !lines.is_empty() {
                    observer.on_output(act.record.id, &lines);
                }
            }
        })
    }

    fn wait_and_finish(
        self: Arc<Self>,
        mut child: Child,
        act: Arc<Active>,
        done_rx: mpsc::Receiver<()>,
        batcher: JoinHandle<()>,
    ) {
        let status = child.wait();
        let duration = act.started.elapsed();

        // Let the readers drain what the process wrote. When nothing of the run is left, every
        // writer is gone and the pipes will end, so keep reading however slow the machine is
        // (capped at DRAIN_CAP). Only pipes held open by leftover grandchildren get the short
        // `drain_timeout`, so they cannot keep the run open.
        const DRAIN_CAP: Duration = Duration::from_secs(30);
        let drain_start = Instant::now();
        let mut drained = 0;
        while drained < 2 {
            match done_rx.recv_timeout(Duration::from_millis(50)) {
                Ok(()) => drained += 1,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let waited = drain_start.elapsed();
                    // Windows cannot see leftovers (no process groups here), so it keeps a fixed,
                    // longer window instead of waiting for the cap.
                    let (leftovers, short) = if cfg!(unix) {
                        (process::group_alive(act.pid), self.cfg.drain_timeout)
                    } else {
                        (true, self.cfg.drain_timeout.max(Duration::from_secs(5)))
                    };
                    if waited >= DRAIN_CAP || (leftovers && waited >= short) {
                        break;
                    }
                }
            }
        }

        let cancelled = act.cancel_requested.load(Ordering::SeqCst);
        // Group members that got the same signal may need a moment to exit and be reaped; only
        // processes still there after that count as leftovers.
        let settle = Instant::now() + Duration::from_millis(300);
        while process::group_alive(act.pid) && Instant::now() < settle {
            thread::sleep(Duration::from_millis(20));
        }
        if process::group_alive(act.pid) {
            if cancelled {
                act.push(
                    Stream::Studio,
                    "Other processes of this run are still running: stopping them.",
                );
                process::signal_group(act.pid, Signal::Terminate);
                let end = Instant::now() + Duration::from_secs(1);
                while process::group_alive(act.pid) && Instant::now() < end {
                    thread::sleep(Duration::from_millis(25));
                }
                if process::group_alive(act.pid) {
                    process::signal_group(act.pid, Signal::Kill);
                }
            } else {
                act.push(
                    Stream::Studio,
                    "Warning: the main process ended but left other processes running in its group. \
                     Studio did not stop them.",
                );
            }
        }

        let lost = status.is_err();
        let (mut status, exit_code, mut summary) = outcome(&status, cancelled, duration);
        act.push(Stream::Studio, summary.clone());

        // Stage runs: the verifier decides success; the exit code alone never does.
        let verifier = act.verifier.lock().ok().and_then(|mut v| v.take());
        if let Some(verify) = verifier
            && !cancelled
            && !lost
        {
            let stdout = act
                .stdout_capture
                .as_ref()
                .and_then(|c| c.lock().ok().map(|s| s.clone()))
                .unwrap_or_default();
            let verdict = verify(&FinishInfo {
                exit_code,
                stdout: &stdout,
                started: act.started_wall,
            });
            for c in &verdict.checks {
                act.push(
                    Stream::Studio,
                    format!(
                        "{} {}: {}",
                        if c.passed { "✓" } else { "✗" },
                        c.name,
                        c.detail
                    ),
                );
            }
            // Verdicts are built from the output: they get the same exact redaction before they
            // are shown or stored.
            let mut verdict = verdict;
            verdict.summary = act.redactor.all(&verdict.summary);
            for c in &mut verdict.checks {
                c.name = act.redactor.all(&c.name);
                c.detail = act.redactor.all(&c.detail);
            }
            act.push(Stream::Studio, format!("Result: {}", verdict.summary));
            if let Err(e) =
                self.db
                    .record_verification(act.record.id, &verdict.checks, &verdict.result)
            {
                act.push(
                    Stream::Studio,
                    format!("Could not save the verification: {e}"),
                );
            }
            status = verdict.status;
            summary = verdict.summary;
        }

        let truncated = act
            .output
            .lock()
            .map(|mut o| {
                o.finish_log();
                o.truncated()
            })
            .unwrap_or(false);

        act.closing.store(true, Ordering::SeqCst);
        let _ = batcher.join();
        let rest = act
            .output
            .lock()
            .map(|mut o| o.take_pending())
            .unwrap_or_default();
        if !rest.is_empty() {
            self.observer.on_output(act.record.id, &rest);
        }

        let summary = act.redactor.all(&summary);
        let millis = i64::try_from(duration.as_millis()).unwrap_or(i64::MAX);
        let final_record = self
            .db
            .finish_run(
                act.record.id,
                status,
                exit_code,
                millis,
                truncated,
                &summary,
            )
            .ok()
            .flatten()
            .unwrap_or_else(|| {
                let mut r = act.current();
                r.status = status;
                r.exit_code = exit_code;
                r.summary = Some(summary.clone());
                r
            });

        if let Ok(mut active) = self.active.lock()
            && active
                .get(&act.record.project_id)
                .is_some_and(|a| a.record.id == act.record.id)
        {
            active.remove(&act.record.project_id);
        }
        if let Ok(mut recent) = self.recent_groups.lock() {
            recent.push_back(act.pid);
            while recent.len() > RECENT_GROUPS {
                recent.pop_front();
            }
        }
        act.finished.store(true, Ordering::SeqCst);
        self.observer.on_state(&final_record);
    }

    /// Requests cancellation: interrupt, then terminate, then kill the process group.
    /// Calling it again while a cancel is in progress is harmless.
    pub fn cancel(self: &Arc<Self>, run_id: i64) -> Result<RunRecord, AppError> {
        let Some(act) = self.find(run_id)? else {
            let run = self.db.get_run(run_id)?;
            return Err(AppError::Invalid(format!(
                "Run #{} is not active (status: {}).",
                run.id,
                run.status.as_db()
            )));
        };
        if act.cancel_requested.swap(true, Ordering::SeqCst) {
            return Ok(act.current());
        }
        act.push(
            Stream::Studio,
            format!(
                "Cancel requested: sending {} to the process group.",
                Signal::Interrupt.label()
            ),
        );
        process::signal_group(act.pid, Signal::Interrupt);
        let current = act.current();
        self.observer.on_state(&current);

        let (int_grace, term_grace) = (self.cfg.interrupt_grace, self.cfg.terminate_grace);
        thread::spawn(move || {
            for (grace, next) in [(int_grace, Signal::Terminate), (term_grace, Signal::Kill)] {
                if act.wait_finished(grace) {
                    return;
                }
                act.push(
                    Stream::Studio,
                    format!(
                        "Still running after {:.1} s: sending {}.",
                        grace.as_secs_f32(),
                        next.label()
                    ),
                );
                process::signal_group(act.pid, next);
            }
        });
        Ok(current)
    }

    /// Output of a run: the live in-memory tail for an active run, otherwise its log file.
    pub fn output(&self, run_id: i64) -> Result<RunOutput, AppError> {
        if let Some(act) = self.find(run_id)? {
            let out = act.output.lock().map_err(|_| AppError::Lock)?;
            let (lines, first_seq) = out.snapshot();
            return Ok(RunOutput {
                run: act.current(),
                lines,
                first_seq,
                truncated: out.truncated() || first_seq > 0,
                active: true,
            });
        }
        let run = self.db.get_run(run_id)?;
        let (lines, dropped) = match run.log_path.as_deref() {
            Some(p) => output::read_log(std::path::Path::new(p), self.cfg.memory_lines)
                .unwrap_or_else(|e| {
                    (
                        vec![OutputLine {
                            seq: 0,
                            stream: Stream::Studio,
                            text: format!("The log file could not be read: {e}"),
                        }],
                        false,
                    )
                }),
            None => (Vec::new(), false),
        };
        let first_seq = lines.first().map(|l| l.seq).unwrap_or(0);
        Ok(RunOutput {
            truncated: run.log_truncated || dropped,
            run,
            lines,
            first_seq,
            active: false,
        })
    }

    /// Copies a finished run's log file to `dest` (chosen by the user in a save dialog).
    /// Refused while the run is active: its log is still being written.
    pub fn copy_log(&self, run_id: i64, dest: &std::path::Path) -> Result<u64, AppError> {
        if self.find(run_id)?.is_some() {
            return Err(AppError::Busy(
                "The run is still active; save its log when it has finished.".into(),
            ));
        }
        let run = self.db.get_run(run_id)?;
        let src = run
            .log_path
            .ok_or_else(|| AppError::Invalid("This run has no log file.".into()))?;
        let src = std::path::Path::new(&src);
        if dunce::canonicalize(src).ok() == dunce::canonicalize(dest).ok() {
            return Err(AppError::Invalid(
                "Choose another file than the log itself.".into(),
            ));
        }
        Ok(fs::copy(src, dest)?)
    }

    /// Stops every active run when Studio exits, so no process outlives the app. Waits briefly;
    /// runs that do not finish in time are marked interrupted at the next start.
    pub fn shutdown(&self) {
        let runs: Vec<Arc<Active>> = match self.active.lock() {
            Ok(a) => a.values().cloned().collect(),
            Err(_) => return,
        };
        for act in &runs {
            act.cancel_requested.store(true, Ordering::SeqCst);
            act.push(Stream::Studio, "Studio is closing: stopping this run.");
            process::signal_group(act.pid, Signal::Terminate);
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        for act in &runs {
            act.wait_finished(deadline.saturating_duration_since(Instant::now()));
        }
        for act in runs.iter().filter(|a| !a.finished.load(Ordering::SeqCst)) {
            process::signal_group(act.pid, Signal::Kill);
            act.wait_finished(Duration::from_millis(500));
        }
    }
}

fn outcome(
    status: &std::io::Result<ExitStatus>,
    cancelled: bool,
    duration: Duration,
) -> (RunStatus, Option<i32>, String) {
    let secs = duration.as_secs_f64();
    match status {
        Err(e) => (
            RunStatus::Failed,
            None,
            format!("Studio lost track of the process: {e}"),
        ),
        Ok(s) => {
            let code = s.code();
            let how = match code {
                Some(c) => format!("exit code {c}"),
                None => signal_text(s),
            };
            if cancelled {
                (
                    RunStatus::Cancelled,
                    code,
                    format!("Cancelled after {secs:.1} s ({how})."),
                )
            } else if s.success() {
                (
                    RunStatus::Succeeded,
                    code,
                    format!("Finished in {secs:.1} s ({how})."),
                )
            } else {
                (
                    RunStatus::Failed,
                    code,
                    format!("Failed after {secs:.1} s ({how})."),
                )
            }
        }
    }
}

#[cfg(unix)]
fn signal_text(s: &ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match s.signal() {
        Some(sig) => format!("stopped by signal {sig}"),
        None => "no exit code".into(),
    }
}

#[cfg(not(unix))]
fn signal_text(_s: &ExitStatus) -> String {
    "no exit code".into()
}

/// For display only: quotes arguments that contain spaces. Nothing is ever executed from it.
fn shell_words(argv: &[String]) -> String {
    argv.iter()
        .map(|a| {
            if a.is_empty() || a.contains(char::is_whitespace) {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Keeps stdout (lossy UTF-8, never shown) for a verifier, up to a cap. The run's exact secrets
/// are removed; pattern redaction is left out so JSON stays parseable.
fn capture(act: &Active, stream: Stream, raw: &[u8]) {
    if stream != Stream::Stdout {
        return;
    }
    if let Some(cap) = &act.stdout_capture
        && let Ok(mut text) = cap.lock()
        && text.len() < MAX_CAPTURE
    {
        text.push_str(&act.redactor.exact(&String::from_utf8_lossy(raw)));
    }
}

/// Reads one pipe line by line. Very long lines without a newline are split at 64 KiB so memory
/// stays bounded.
fn spawn_reader<R: Read + Send + 'static>(
    pipe: R,
    stream: Stream,
    act: Arc<Active>,
    done: mpsc::Sender<()>,
) {
    const MAX_PENDING: usize = 64 * 1024;
    thread::spawn(move || {
        let mut reader = BufReader::new(pipe);
        let mut line: Vec<u8> = Vec::new();
        loop {
            let buf = match reader.fill_buf() {
                Ok(b) => b,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            if buf.is_empty() {
                if !line.is_empty() {
                    capture(&act, stream, &line);
                    act.push(stream, output::clean_line_with(&line, &act.redactor));
                }
                break;
            }
            let used = match buf.iter().position(|b| *b == b'\n') {
                Some(i) => {
                    line.extend_from_slice(&buf[..=i]);
                    capture(&act, stream, &line);
                    act.push(stream, output::clean_line_with(&line, &act.redactor));
                    line.clear();
                    i + 1
                }
                None => {
                    line.extend_from_slice(buf);
                    buf.len()
                }
            };
            reader.consume(used);
            if line.len() > MAX_PENDING {
                // Split without cutting through a secret whose rest has not arrived yet.
                let cut = act.redactor.safe_cut(&line).max(1);
                let rest = line.split_off(cut);
                capture(&act, stream, &line);
                act.push(stream, output::clean_line_with(&line, &act.redactor));
                line = rest;
            }
        }
        let _ = done.send(());
    });
}

#[cfg(all(test, unix))]
mod tests;

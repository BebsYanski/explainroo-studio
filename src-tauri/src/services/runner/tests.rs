//! Runner tests. Only harmless commands (sh, echo, sleep, trap) are used.

use super::*;
use std::sync::Condvar;

#[derive(Default)]
struct Recorder {
    lines: Mutex<Vec<(i64, OutputLine)>>,
    states: Mutex<Vec<RunRecord>>,
    // One condition variable per mutex: macOS refuses a condvar used with two mutexes.
    lines_changed: Condvar,
    states_changed: Condvar,
}

impl RunObserver for Recorder {
    fn on_output(&self, run_id: i64, lines: &[OutputLine]) {
        self.lines
            .lock()
            .unwrap()
            .extend(lines.iter().map(|l| (run_id, l.clone())));
        self.lines_changed.notify_all();
    }
    fn on_state(&self, run: &RunRecord) {
        self.states.lock().unwrap().push(run.clone());
        self.states_changed.notify_all();
    }
}

impl Recorder {
    /// Waits until the run reaches a final state and returns it.
    fn wait_final(&self, run_id: i64, timeout: Duration) -> RunRecord {
        let end = Instant::now() + timeout;
        let mut states = self.states.lock().unwrap();
        loop {
            if let Some(r) = states
                .iter()
                .find(|r| r.id == run_id && r.status != RunStatus::Running)
            {
                return r.clone();
            }
            let left = end.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero(),
                "run {run_id} did not finish within {timeout:?}"
            );
            states = self.states_changed.wait_timeout(states, left).unwrap().0;
        }
    }

    fn texts(&self, run_id: i64, stream: Stream) -> Vec<String> {
        self.lines
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, l)| *id == run_id && l.stream == stream)
            .map(|(_, l)| l.text.clone())
            .collect()
    }

    /// Waits until some output line of the run satisfies `pred`.
    fn wait_line(&self, run_id: i64, pred: impl Fn(&str) -> bool, timeout: Duration) -> String {
        let end = Instant::now() + timeout;
        let mut lines = self.lines.lock().unwrap();
        loop {
            if let Some((_, l)) = lines.iter().find(|(id, l)| *id == run_id && pred(&l.text)) {
                return l.text.clone();
            }
            let left = end.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "expected output did not appear");
            lines = self.lines_changed.wait_timeout(lines, left).unwrap().0;
        }
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    db: Db,
    rec: Arc<Recorder>,
    runner: Arc<Runner>,
    project: i64,
    other_project: i64,
    cwd: PathBuf,
}

fn fixture_with(cfg: impl FnOnce(&mut RunnerConfig)) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = crate::db::open(&dir.path().join("studio.db")).unwrap();
    let mut ids = vec![];
    for name in ["p1", "p2"] {
        let p = dir.path().join(name);
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("video.json"), "{}").unwrap();
        db.import_paths(&[p.display().to_string()]).unwrap();
    }
    for p in db.list_projects().unwrap() {
        ids.push(p.id);
    }
    let mut config = RunnerConfig::new(dir.path().join("logs"));
    config.interrupt_grace = Duration::from_millis(400);
    config.terminate_grace = Duration::from_millis(400);
    config.batch_interval = Duration::from_millis(10);
    config.drain_timeout = Duration::from_millis(300);
    cfg(&mut config);
    let rec = Arc::new(Recorder::default());
    let runner = Runner::new(db.clone(), rec.clone(), config).unwrap();
    let cwd = dir.path().join("p1");
    Fixture {
        _dir: dir,
        db,
        rec,
        runner,
        project: ids[0],
        other_project: ids[1],
        cwd,
    }
}

fn fixture() -> Fixture {
    fixture_with(|_| {})
}

fn sh(f: &Fixture, script: &str) -> CommandSpec {
    CommandSpec {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), script.into()],
        cwd: f.cwd.clone(),
        env: vec![],
        secret_env: vec![],
    }
}

const T: Duration = Duration::from_secs(10);

#[test]
fn captures_stdout_and_stderr_separately_and_records_success() {
    let f = fixture();
    let run = f
        .runner
        .start(
            f.project,
            "test:echo",
            "guided",
            sh(&f, "echo one; echo two >&2; echo three"),
        )
        .unwrap();
    assert_eq!(run.status, RunStatus::Running);
    let done = f.rec.wait_final(run.id, T);
    assert_eq!(done.status, RunStatus::Succeeded);
    assert_eq!(done.exit_code, Some(0));
    assert!(done.duration_ms.is_some() && done.finished_at.is_some());
    assert_eq!(f.rec.texts(run.id, Stream::Stdout), ["one", "three"]);
    assert_eq!(f.rec.texts(run.id, Stream::Stderr), ["two"]);

    // Sequence numbers are unique and increasing across streams.
    let seqs: Vec<u64> = f
        .rec
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|(_, l)| l.seq)
        .collect();
    assert!(seqs.windows(2).all(|w| w[0] < w[1]), "{seqs:?}");

    // Persisted, and the log file can be read back after the run.
    assert_eq!(f.db.get_run(run.id).unwrap().status, RunStatus::Succeeded);
    let out = f.runner.output(run.id).unwrap();
    assert!(!out.active);
    let texts: Vec<&str> = out.lines.iter().map(|l| l.text.as_str()).collect();
    assert!(texts.contains(&"two") && texts.contains(&"three"));
    assert!(f.runner.active_runs().unwrap().is_empty());
}

#[test]
fn nonzero_exit_is_a_failure_with_its_code() {
    let f = fixture();
    let run = f
        .runner
        .start(
            f.project,
            "test:fail",
            "guided",
            sh(&f, "echo oops >&2; exit 3"),
        )
        .unwrap();
    let done = f.rec.wait_final(run.id, T);
    assert_eq!(done.status, RunStatus::Failed);
    assert_eq!(done.exit_code, Some(3));
    assert!(done.summary.unwrap().contains("exit code 3"));
}

#[test]
fn a_program_that_cannot_start_is_a_recorded_failure_and_releases_the_project() {
    let f = fixture();
    let spec = CommandSpec {
        program: "/definitely/not/here".into(),
        args: vec![],
        cwd: f.cwd.clone(),
        env: vec![],
        secret_env: vec![],
    };
    let run = f
        .runner
        .start(f.project, "test:missing", "guided", spec)
        .unwrap();
    assert_eq!(run.status, RunStatus::Failed);
    assert!(run.summary.unwrap().contains("Could not start"));
    // The project is free again.
    let next = f
        .runner
        .start(f.project, "test:echo", "guided", sh(&f, "true"))
        .unwrap();
    assert_eq!(f.rec.wait_final(next.id, T).status, RunStatus::Succeeded);
}

#[test]
fn only_one_active_run_per_project() {
    let f = fixture();
    let long = f
        .runner
        .start(f.project, "test:sleep", "guided", sh(&f, "sleep 30"))
        .unwrap();
    let err = f
        .runner
        .start(f.project, "test:echo", "guided", sh(&f, "echo hi"))
        .unwrap_err();
    assert!(matches!(err, AppError::Busy(_)), "{err}");
    // A different project is not blocked.
    let other = f
        .runner
        .start(f.other_project, "test:echo", "guided", sh(&f, "echo hi"))
        .unwrap();
    assert_eq!(f.rec.wait_final(other.id, T).status, RunStatus::Succeeded);
    assert_eq!(f.runner.active_runs().unwrap().len(), 1);

    f.runner.cancel(long.id).unwrap();
    assert_eq!(f.rec.wait_final(long.id, T).status, RunStatus::Cancelled);
    // Free again after the cancel.
    let again = f
        .runner
        .start(f.project, "test:echo", "guided", sh(&f, "echo again"))
        .unwrap();
    assert_eq!(f.rec.wait_final(again.id, T).status, RunStatus::Succeeded);
}

#[test]
fn start_returns_immediately_while_the_process_runs() {
    let f = fixture();
    let t0 = Instant::now();
    let run = f
        .runner
        .start(
            f.project,
            "test:sleep",
            "guided",
            sh(&f, "sleep 2; echo late"),
        )
        .unwrap();
    assert!(
        t0.elapsed() < Duration::from_millis(500),
        "start blocked for {:?}",
        t0.elapsed()
    );
    assert_eq!(f.runner.active_runs().unwrap()[0].id, run.id);
    f.runner.cancel(run.id).unwrap();
    f.rec.wait_final(run.id, T);
}

#[test]
fn output_streams_while_the_process_is_still_running() {
    let f = fixture();
    let run = f
        .runner
        .start(
            f.project,
            "test:stream",
            "guided",
            sh(&f, "echo first; sleep 30"),
        )
        .unwrap();
    f.rec.wait_line(run.id, |t| t == "first", T);
    let snap = f.runner.output(run.id).unwrap();
    assert!(snap.active);
    assert!(snap.lines.iter().any(|l| l.text == "first"));
    f.runner.cancel(run.id).unwrap();
    f.rec.wait_final(run.id, T);
}

/// Parses "pids: 123 456" printed by a script.
fn pids(line: &str) -> Vec<u32> {
    line.trim_start_matches("pids:")
        .split_whitespace()
        .filter_map(|p| p.parse().ok())
        .collect()
}

#[test]
fn cancel_stops_the_whole_process_group_including_grandchildren() {
    let f = fixture();
    let script = "sleep 60 & a=$!; sleep 60 & b=$!; echo \"pids: $a $b\"; wait";
    let run = f
        .runner
        .start(f.project, "test:tree", "guided", sh(&f, script))
        .unwrap();
    let line = f.rec.wait_line(run.id, |t| t.starts_with("pids:"), T);
    let children = pids(&line);
    assert_eq!(children.len(), 2);
    assert!(children.iter().all(|p| process::process_alive(*p)));

    let state = f.runner.cancel(run.id).unwrap();
    assert!(state.cancel_requested);
    let done = f.rec.wait_final(run.id, T);
    assert_eq!(done.status, RunStatus::Cancelled);
    thread::sleep(Duration::from_millis(100));
    for p in children {
        assert!(
            !process::process_alive(p),
            "grandchild {p} survived the cancel"
        );
    }
    let studio = f.rec.texts(run.id, Stream::Studio);
    assert!(studio.iter().any(|t| t.contains("SIGINT")), "{studio:?}");
}

#[test]
fn cancel_escalates_to_terminate_and_kill_when_signals_are_ignored() {
    let f = fixture();
    // Ignores SIGINT and SIGTERM: only SIGKILL can stop it.
    let run = f
        .runner
        .start(
            f.project,
            "test:stubborn",
            "guided",
            sh(
                &f,
                "trap '' INT TERM; echo ready; while :; do sleep 0.1; done",
            ),
        )
        .unwrap();
    f.rec.wait_line(run.id, |t| t == "ready", T);
    f.runner.cancel(run.id).unwrap();
    let done = f.rec.wait_final(run.id, T);
    assert_eq!(done.status, RunStatus::Cancelled);
    let studio = f.rec.texts(run.id, Stream::Studio).join("\n");
    assert!(studio.contains("SIGTERM"), "{studio}");
    assert!(studio.contains("SIGKILL"), "{studio}");
}

#[test]
fn a_second_cancel_is_harmless_and_a_finished_run_cannot_be_cancelled() {
    let f = fixture();
    let run = f
        .runner
        .start(f.project, "test:sleep", "guided", sh(&f, "sleep 30"))
        .unwrap();
    f.runner.cancel(run.id).unwrap();
    assert!(f.runner.cancel(run.id).unwrap().cancel_requested);
    f.rec.wait_final(run.id, T);
    assert!(f.runner.cancel(run.id).is_err());
}

#[test]
fn a_leftover_grandchild_holding_stdout_does_not_keep_the_run_open() {
    let f = fixture();
    let run = f
        .runner
        .start(
            f.project,
            "test:orphan",
            "guided",
            sh(&f, "sleep 30 & echo \"pids: $!\"; echo done"),
        )
        .unwrap();
    let t0 = Instant::now();
    let done = f.rec.wait_final(run.id, T);
    assert_eq!(done.status, RunStatus::Succeeded);
    assert!(t0.elapsed() < Duration::from_secs(5));
    let studio = f.rec.texts(run.id, Stream::Studio).join("\n");
    assert!(studio.contains("left other processes running"), "{studio}");
    // Clean up the deliberate orphan.
    let line = f
        .rec
        .texts(run.id, Stream::Stdout)
        .into_iter()
        .find(|t| t.starts_with("pids:"))
        .unwrap();
    assert!(f.runner.active_runs().unwrap().is_empty());
    // /proc exists only on Linux.
    #[cfg(target_os = "linux")]
    {
        // The leftover is still in the run's process group, which stays Studio's own: the scan for
        // Explainroo running outside Studio must not mistake it for someone else's run.
        let orphan = pids(&line)[0];
        let stat = std::fs::read_to_string(format!("/proc/{orphan}/stat")).unwrap();
        let pgid: u32 = stat
            .rsplit(')')
            .next()
            .unwrap()
            .split_whitespace()
            .nth(2)
            .unwrap()
            .parse()
            .unwrap();
        assert!(f.runner.own_groups().unwrap().contains(&pgid));
    }
    for p in pids(&line) {
        unsafe { libc::kill(p as i32, libc::SIGKILL) };
    }
}

#[test]
fn secrets_are_redacted_before_reaching_the_ui_or_the_log() {
    let f = fixture();
    let run = f
        .runner
        .start(
            f.project,
            "test:secret",
            "guided",
            sh(&f, "echo ELEVENLABS_API_KEY=abcd1234efgh"),
        )
        .unwrap();
    f.rec.wait_final(run.id, T);
    let out = f.rec.texts(run.id, Stream::Stdout);
    assert_eq!(out, ["ELEVENLABS_API_KEY=[redacted]"]);
    let stored = f.db.get_run(run.id).unwrap();
    let log = fs::read_to_string(stored.log_path.unwrap()).unwrap();
    assert!(!log.contains("abcd1234efgh"), "{log}");
    assert!(
        !stored.argv.join(" ").contains("abcd1234efgh"),
        "argv is stored redacted"
    );
}

#[test]
fn a_runs_own_secrets_are_removed_exactly_everywhere_and_inherited_ones_never_arrive() {
    use crate::services::credentials::Secret;
    let f = fixture();
    // No pattern matches this value: only exact redaction can catch it.
    let key = "zq-canary-7f3a9c1e5b82d4";
    let script = r#"k="$STUDIO_RUN_API_KEY"
echo "out $k"
echo "err $k" >&2
head -c 65530 /dev/zero | tr '\0' x; printf '%s\n' "$k"
head -c 7990 /dev/zero | tr '\0' y; printf '%s tail\n' "$k"
printf 'progress %s\rdone\n' "$k"
env | cut -d= -f1 | sed 's/^/name /'
exit 3"#;
    let mut spec = sh(&f, script);
    spec.args.push(format!("argument-{key}"));
    spec.secret_env = vec![("STUDIO_RUN_API_KEY".into(), Secret::new(key.into()))];
    let run = f
        .runner
        .start(f.project, "test:secret-env", "guided", spec)
        .unwrap();
    let done = f.rec.wait_final(run.id, T);
    let mut all = f.rec.texts(run.id, Stream::Stdout);
    all.extend(f.rec.texts(run.id, Stream::Stderr));
    all.extend(f.rec.texts(run.id, Stream::Studio));
    let stored = f.db.get_run(run.id).unwrap();
    let log = fs::read_to_string(stored.log_path.clone().unwrap()).unwrap();
    let everything = format!(
        "{}\n{log}\n{}\n{:?}",
        all.join("\n"),
        stored.argv.join(" "),
        done.summary
    );
    // Neither the key nor any 8-character piece of it (a split or a cut) survives anywhere.
    for i in 0..=key.len() - 8 {
        assert!(
            !everything.contains(&key[i..i + 8]),
            "piece {:?} survived",
            &key[i..i + 8]
        );
    }
    assert!(all.iter().any(|l| l == "out [redacted]"));
    assert!(all.iter().any(|l| l == "err [redacted]"));
    // Only the credential Studio passed is in the child's environment.
    let names: Vec<&str> = all.iter().filter_map(|l| l.strip_prefix("name ")).collect();
    assert!(names.contains(&"PATH"), "{names:?}");
    let creds: Vec<&&str> = names
        .iter()
        .filter(|n| crate::services::runner::child_env::is_withheld(n))
        .collect();
    assert_eq!(creds, [&"STUDIO_RUN_API_KEY"]);
}

#[test]
fn output_written_just_before_exit_is_never_cut_off_by_the_drain_timeout() {
    // A tiny drain timeout and a slow reader stand-in: lots of output, then exit. With no
    // leftover process, every line must arrive however long reading takes.
    let f = fixture_with(|c| c.drain_timeout = Duration::from_millis(1));
    let run = f
        .runner
        .start(
            f.project,
            "test:drain",
            "guided",
            sh(
                &f,
                "i=0; while [ $i -lt 3000 ]; do echo \"line $i\"; i=$((i+1)); done; echo last-line",
            ),
        )
        .unwrap();
    f.rec.wait_final(run.id, T);
    let out = f.rec.texts(run.id, Stream::Stdout);
    assert_eq!(out.len(), 3001, "lines lost: got {}", out.len());
    assert_eq!(out.last().map(String::as_str), Some("last-line"));
}

#[test]
fn stage_like_runs_without_credentials_get_none() {
    let f = fixture();
    let run = f
        .runner
        .start(
            f.project,
            "test:no-secret",
            "guided",
            sh(&f, "env | cut -d= -f1 | sed 's/^/name /'"),
        )
        .unwrap();
    f.rec.wait_final(run.id, T);
    let out = f.rec.texts(run.id, Stream::Stdout);
    let creds: Vec<&String> = out
        .iter()
        .filter(|l| {
            l.strip_prefix("name ")
                .is_some_and(crate::services::runner::child_env::is_withheld)
        })
        .collect();
    assert!(creds.is_empty(), "{creds:?}");
}

#[test]
fn large_output_is_capped_in_the_log_and_bounded_in_memory() {
    let f = fixture_with(|c| {
        c.log_cap_bytes = 2_000;
        c.memory_lines = 50;
    });
    let run = f
        .runner
        .start(
            f.project,
            "test:flood",
            "guided",
            sh(
                &f,
                "i=0; while [ $i -lt 2000 ]; do echo line $i; i=$((i+1)); done",
            ),
        )
        .unwrap();
    let done = f.rec.wait_final(run.id, T);
    assert_eq!(done.status, RunStatus::Succeeded);
    assert!(done.log_truncated);
    assert_eq!(
        f.rec.texts(run.id, Stream::Stdout).len(),
        2000,
        "the UI still receives every line"
    );
    let log = fs::read_to_string(f.db.get_run(run.id).unwrap().log_path.unwrap()).unwrap();
    assert!(
        log.starts_with("[studio] $ /bin/sh"),
        "the log keeps its head"
    );
    assert!(log.contains("lines omitted"));
    let out = f.runner.output(run.id).unwrap();
    assert!(out.truncated);
    assert!(out.lines.len() <= 50, "the view is bounded");
    let texts: Vec<&str> = out.lines.iter().map(|l| l.text.as_str()).collect();
    assert!(
        texts.last().unwrap().starts_with("Finished in"),
        "{:?}",
        texts.last()
    );
    assert!(texts.contains(&"line 1999"));
}

#[test]
fn runs_left_running_by_a_previous_session_become_interrupted() {
    let f = fixture();
    let stale =
        f.db.insert_run(&NewRun {
            project_id: f.project,
            mode: "guided",
            stage: "test:x",
            argv: &["x".into()],
            explainroo_version: None,
            batch_id: None,
        })
        .unwrap();
    // A new runner (next app start) sweeps it.
    let _again = Runner::new(
        f.db.clone(),
        f.rec.clone(),
        RunnerConfig::new(f.cwd.join("logs")),
    )
    .unwrap();
    let r = f.db.get_run(stale.id).unwrap();
    assert_eq!(r.status, RunStatus::Interrupted);
    assert!(r.finished_at.is_some());
}

#[test]
fn shutdown_stops_active_runs() {
    let f = fixture();
    let run = f
        .runner
        .start(
            f.project,
            "test:sleep",
            "guided",
            sh(&f, "echo up; sleep 30"),
        )
        .unwrap();
    f.rec.wait_line(run.id, |t| t == "up", T);
    let t0 = Instant::now();
    f.runner.shutdown();
    assert!(t0.elapsed() < Duration::from_secs(4));
    assert_eq!(f.rec.wait_final(run.id, T).status, RunStatus::Cancelled);
}

#[test]
fn runs_are_listed_newest_first_per_project() {
    let f = fixture();
    let a = f
        .runner
        .start(f.project, "test:a", "guided", sh(&f, "true"))
        .unwrap();
    f.rec.wait_final(a.id, T);
    let b = f
        .runner
        .start(f.project, "test:b", "guided", sh(&f, "true"))
        .unwrap();
    f.rec.wait_final(b.id, T);
    let c = f
        .runner
        .start(f.other_project, "test:c", "guided", sh(&f, "true"))
        .unwrap();
    f.rec.wait_final(c.id, T);
    let runs = f.runner.list_runs(f.project, 10).unwrap();
    assert_eq!(runs.iter().map(|r| r.id).collect::<Vec<_>>(), [b.id, a.id]);
    assert_eq!(runs[0].argv, ["/bin/sh", "-c", "true"]);
}

#[test]
fn a_verifier_decides_the_outcome_and_its_checks_are_stored() {
    let f = fixture();
    let extras = RunExtras {
        notes: vec!["a note for the log".into()],
        capture_stdout: true,
        explainroo_version: Some("0.5.0".into()),
        batch_id: None,
        verifier: Some(Box::new(|info: &FinishInfo<'_>| {
            let parsed: serde_json::Value =
                serde_json::from_str(info.stdout.trim()).unwrap_or_default();
            let ok = parsed["estimate"]["seconds"].as_f64().is_some();
            Outcome {
                status: if ok {
                    RunStatus::Unverified
                } else {
                    RunStatus::Failed
                },
                summary: format!("saw {}", parsed["estimate"]["seconds"]),
                checks: vec![VerificationCheck {
                    name: "estimate".into(),
                    passed: ok,
                    detail: "parsed".into(),
                }],
                result: serde_json::json!({"facts": parsed["estimate"]}),
            }
        })),
    };
    let run = f
        .runner
        .start_with(
            f.project,
            "stage:estimate",
            "guided",
            sh(&f, r#"echo '{"estimate":'; echo '{"seconds": 12.5}}'"#),
            extras,
        )
        .unwrap();
    let done = f.rec.wait_final(run.id, T);
    // Exit code 0, but the verifier's verdict wins.
    assert_eq!(done.status, RunStatus::Unverified);
    assert_eq!(done.summary.as_deref(), Some("saw 12.5"));
    assert_eq!(done.explainroo_version.as_deref(), Some("0.5.0"));
    assert_eq!(done.result.unwrap()["facts"]["seconds"], 12.5);
    let studio = f.rec.texts(run.id, Stream::Studio).join("\n");
    assert!(studio.contains("✓ estimate: parsed"), "{studio}");
    let log = fs::read_to_string(f.db.get_run(run.id).unwrap().log_path.unwrap()).unwrap();
    assert!(
        log.contains("[studio] a note for the log"),
        "notes reach the log"
    );
    let latest = f.runner.latest_by_stage(f.project).unwrap();
    assert_eq!(latest.len(), 1);
}

#[test]
fn a_cancelled_run_is_never_verified() {
    let f = fixture();
    let called = Arc::new(AtomicBool::new(false));
    let flag = called.clone();
    let extras = RunExtras {
        notes: vec![],
        capture_stdout: true,
        explainroo_version: None,
        batch_id: None,
        verifier: Some(Box::new(move |_: &FinishInfo<'_>| {
            flag.store(true, Ordering::SeqCst);
            Outcome {
                status: RunStatus::Succeeded,
                summary: String::new(),
                checks: vec![],
                result: serde_json::Value::Null,
            }
        })),
    };
    let run = f
        .runner
        .start_with(
            f.project,
            "stage:x",
            "guided",
            sh(&f, "echo up; sleep 30"),
            extras,
        )
        .unwrap();
    f.rec.wait_line(run.id, |t| t == "up", T);
    f.runner.cancel(run.id).unwrap();
    assert_eq!(f.rec.wait_final(run.id, T).status, RunStatus::Cancelled);
    assert!(!called.load(Ordering::SeqCst));
}

#[test]
fn a_finished_runs_log_can_be_saved_but_not_while_running() {
    let f = fixture();
    let run = f
        .runner
        .start(
            f.project,
            "test:log",
            "guided",
            sh(&f, "echo saved line; sleep 30"),
        )
        .unwrap();
    f.rec.wait_line(run.id, |t| t == "saved line", T);
    let dest = f.cwd.join("copy.log");
    assert!(matches!(
        f.runner.copy_log(run.id, &dest),
        Err(AppError::Busy(_))
    ));
    f.runner.cancel(run.id).unwrap();
    f.rec.wait_final(run.id, T);
    f.runner.copy_log(run.id, &dest).unwrap();
    let text = fs::read_to_string(&dest).unwrap();
    assert!(text.contains("[stdout] saved line"), "{text}");
    let log = f.db.get_run(run.id).unwrap().log_path.unwrap();
    assert!(
        f.runner
            .copy_log(run.id, std::path::Path::new(&log))
            .is_err(),
        "never overwrite the log with itself"
    );
}

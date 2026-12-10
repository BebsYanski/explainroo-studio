//! Batch engine tests with a scripted launcher: no processes are started.

use super::*;
use crate::services::runner::store_test::{finish, insert};
use crate::services::stages::cost::{CostAssessment, VoiceCost};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

enum Act {
    End(RunStatus),
    Refuse(&'static str),
    /// Runs until it is cancelled.
    Hang,
}

struct Fake {
    db: Db,
    script: Mutex<VecDeque<Act>>,
    launched: Mutex<Vec<(String, Vec<String>)>>,
    hanging: Mutex<Option<i64>>,
}

impl StageLauncher for Fake {
    fn launch(&self, req: &LaunchRequest) -> Result<RunRecord, String> {
        locked(&self.launched).push((req.step.stage.clone(), req.confirmed.clone()));
        let act = locked(&self.script).pop_front().expect("unexpected launch");
        if let Act::Refuse(why) = act {
            return Err(why.into());
        }
        let run = insert(
            &self.db,
            req.project_id,
            &format!("stage:{}", req.step.stage),
            &req.batch_id,
        );
        match act {
            Act::End(status) => finish(&self.db, run.id, status),
            _ => *locked(&self.hanging) = Some(run.id),
        }
        Ok(run)
    }
    fn wait(&self, run_id: i64) -> Result<RunRecord, String> {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            let run = self.db.get_run(run_id).map_err(|e| e.to_string())?;
            if run.status != RunStatus::Running {
                return Ok(run);
            }
            assert!(Instant::now() < end, "run never ended");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn cancel(&self, run_id: i64) {
        finish(&self.db, run_id, RunStatus::Cancelled);
    }
}

struct Quiet;
impl BatchObserver for Quiet {
    fn on_batch(&self, _: &BatchView) {}
}

struct Fx {
    _dir: tempfile::TempDir,
    db: Db,
    fake: Arc<Fake>,
    batches: Arc<Batches>,
    project: i64,
}

fn fx(script: Vec<Act>) -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let db = crate::db::open(&dir.path().join("s.db")).unwrap();
    let p = dir.path().join("p");
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(p.join("video.json"), "{}").unwrap();
    db.import_paths(&[p.display().to_string()]).unwrap();
    let project = db.list_projects().unwrap()[0].id;
    let fake = Arc::new(Fake {
        db: db.clone(),
        script: Mutex::new(script.into()),
        launched: Mutex::default(),
        hanging: Mutex::default(),
    });
    let batches = Batches::new(db.clone(), fake.clone(), Arc::new(Quiet)).unwrap();
    Fx {
        _dir: dir,
        db,
        fake,
        batches,
        project,
    }
}

fn steps(ids: &[&str]) -> Vec<Step> {
    ids.iter()
        .map(|s| Step {
            stage: s.to_string(),
            options: vec![],
        })
        .collect()
}

impl Fx {
    fn view(&self) -> BatchView {
        self.batches.latest(self.project).unwrap().unwrap()
    }
    fn wait(&self, status: BatchStatus) -> BatchView {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            let v = self.view();
            if v.status == status {
                return v;
            }
            assert!(
                Instant::now() < end,
                "expected {status:?}, is {:?}",
                v.status
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn launched(&self) -> Vec<String> {
        locked(&self.fake.launched)
            .iter()
            .map(|(s, _)| s.clone())
            .collect()
    }
    fn decisions(&self) -> Vec<(String, Option<i64>)> {
        let conn = self.db.lock().unwrap();
        let mut q = conn
            .prepare("SELECT decision, run_id FROM batch_decisions ORDER BY id")
            .unwrap();
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }
}

use RunStatus::*;

#[test]
fn runs_every_stage_in_order_and_completes() {
    let f = fx(vec![Act::End(Succeeded), Act::End(Succeeded)]);
    f.batches
        .start(f.project, steps(&["voice", "check"]), vec![])
        .unwrap();
    let v = f.wait(BatchStatus::Completed);
    assert_eq!(f.launched(), ["voice", "check"]);
    assert!(v.finished_at.is_some() && v.steps.iter().all(|s| s.run.is_some()));
    assert!(!f.batches.is_open(f.project));
}

#[test]
fn a_failure_halts_and_is_never_skipped() {
    for bad in [Failed, Unverified, Interrupted] {
        let f = fx(vec![
            Act::End(bad),
            Act::End(Succeeded),
            Act::End(Succeeded),
        ]);
        f.batches
            .start(f.project, steps(&["voice", "sheet"]), vec![])
            .unwrap();
        let v = f.wait(BatchStatus::Halted);
        assert_eq!(f.launched(), ["voice"], "nothing runs after a failure");
        assert!(v.finished_at.is_none() && f.batches.is_open(f.project));
        assert!(
            f.batches.decide(&v.id, Decision::Continue).is_err(),
            "no continue-anyway for errors"
        );
        assert!(
            f.decisions().is_empty(),
            "a refused decision is not recorded"
        );
        f.batches.decide(&v.id, Decision::Retry).unwrap();
        f.wait(BatchStatus::Completed);
        assert_eq!(f.launched(), ["voice", "voice", "sheet"]);
        assert_eq!(f.decisions().len(), 1);
    }
}

#[test]
fn findings_pause_and_continuing_is_recorded_and_passed_on() {
    let f = fx(vec![Act::End(Findings), Act::End(Succeeded)]);
    f.batches
        .start(
            f.project,
            steps(&["check", "render"]),
            vec!["maySpend".into()],
        )
        .unwrap();
    let v = f.wait(BatchStatus::Paused);
    assert_eq!(v.position, 0);
    let run = v.steps[0].run.as_ref().unwrap().id;
    f.batches.decide(&v.id, Decision::Continue).unwrap();
    f.wait(BatchStatus::Completed);
    assert_eq!(f.decisions(), [("continue".to_string(), Some(run))]);
    let launched = locked(&f.fake.launched);
    assert!(
        !launched[0].1.contains(&CHECK_FINDINGS.to_string()),
        "never confirmed up front"
    );
    assert_eq!(launched[1].1, ["maySpend", CHECK_FINDINGS]);
}

#[test]
fn check_can_be_run_again_after_findings() {
    let f = fx(vec![
        Act::End(Findings),
        Act::End(Findings),
        Act::End(Succeeded),
        Act::End(Succeeded),
    ]);
    f.batches
        .start(f.project, steps(&["check", "sheet"]), vec![])
        .unwrap();
    let v = f.wait(BatchStatus::Paused);
    f.batches.decide(&v.id, Decision::Retry).unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while f.launched().len() < 2 {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
    f.wait(BatchStatus::Paused);
    f.batches.decide(&v.id, Decision::Retry).unwrap();
    f.wait(BatchStatus::Completed);
    assert!(
        !locked(&f.fake.launched)[3]
            .1
            .contains(&CHECK_FINDINGS.to_string())
    );
}

#[test]
fn stopping_ends_the_batch() {
    let f = fx(vec![Act::End(Findings)]);
    f.batches
        .start(f.project, steps(&["check", "render"]), vec![])
        .unwrap();
    let v = f.wait(BatchStatus::Paused);
    f.batches.decide(&v.id, Decision::Stop).unwrap();
    let v = f.wait(BatchStatus::Cancelled);
    assert!(v.finished_at.is_some());
    assert!(
        f.batches.decide(&v.id, Decision::Continue).is_err(),
        "over is over"
    );

    let f = fx(vec![Act::End(Failed)]);
    f.batches
        .start(f.project, steps(&["voice"]), vec![])
        .unwrap();
    let v = f.wait(BatchStatus::Halted);
    f.batches.cancel(&v.id).unwrap();
    assert!(f.view().finished_at.is_some());
    assert_eq!(
        f.decisions(),
        [("stop".to_string(), v.steps[0].run.as_ref().map(|r| r.id))]
    );
}

#[test]
fn a_refused_launch_halts_with_the_reason() {
    let f = fx(vec![
        Act::End(Succeeded),
        Act::Refuse("Needs your confirmation: paid voice"),
    ]);
    f.batches
        .start(f.project, steps(&["voice", "check"]), vec![])
        .unwrap();
    let v = f.wait(BatchStatus::Halted);
    assert!(v.reason.unwrap().contains("paid voice"));
    f.batches.decide(&v.id, Decision::Stop).unwrap();
    assert_eq!(f.decisions(), [("stop".to_string(), None)]);
}

#[test]
fn cancelling_stops_the_active_run_and_everything_after_it() {
    let f = fx(vec![Act::Hang]);
    let v = f
        .batches
        .start(f.project, steps(&["voice", "check", "render"]), vec![])
        .unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while locked(&f.fake.hanging).is_none() {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
    f.batches.cancel(&v.id).unwrap();
    f.wait(BatchStatus::Cancelled);
    assert_eq!(f.launched(), ["voice"]);
}

#[test]
fn one_open_batch_per_project_and_nothing_resumes_after_a_restart() {
    let f = fx(vec![Act::End(Findings)]);
    f.batches
        .start(f.project, steps(&["check"]), vec![])
        .unwrap();
    f.wait(BatchStatus::Paused);
    assert!(matches!(
        f.batches.start(f.project, steps(&["voice"]), vec![]),
        Err(AppError::Busy(_))
    ));
    let again = Batches::new(f.db.clone(), f.fake.clone(), Arc::new(Quiet)).unwrap();
    assert!(!again.is_open(f.project));
    let v = again.latest(f.project).unwrap().unwrap();
    assert_eq!(v.status, BatchStatus::Halted);
    assert!(v.finished_at.is_some() && v.reason.unwrap().contains("closed"));
    assert!(again.decide(&v.id, Decision::Continue).is_err());
    assert_eq!(f.launched(), ["check"]);
}

#[test]
fn selection_is_sorted_and_validated() {
    let order: Vec<String> = normalize(&steps(&["verify", "voice", "render"]))
        .unwrap()
        .into_iter()
        .map(|(s, _)| s.stage)
        .collect();
    assert_eq!(order, ["voice", "render", "verify"]);
    assert!(normalize(&[]).is_err());
    assert!(
        normalize(&steps(&["estimate"])).is_err(),
        "estimate is not part of batches"
    );
    assert!(normalize(&steps(&["voice", "voice"])).is_err());
    assert!(normalize(&steps(&["publish"])).is_err());
}

fn report(items: &[(&'static str, char)]) -> PreflightReport {
    let pick = |kind| {
        items
            .iter()
            .filter(|(_, k)| *k == kind)
            .map(|(code, _)| Item {
                code,
                message: format!("{code} message"),
                action: None,
            })
            .collect::<Vec<_>>()
    };
    PreflightReport {
        stage: String::new(),
        ready: true,
        blockers: pick('b'),
        warnings: pick('w'),
        confirmations: pick('c'),
        cost: CostAssessment {
            voice: VoiceCost::Free,
            providers: vec![],
            may_spend: false,
            explanation: String::new(),
        },
        command: vec![],
    }
}

#[test]
fn whole_batch_preflight_merges_and_waives_only_what_the_batch_provides() {
    let sel = normalize(&steps(&["voice", "check", "render", "verify"])).unwrap();
    let reports = [
        report(&[("maySpend", 'c')]),
        report(&[("maySpend", 'c')]),
        report(&[
            ("maySpend", 'c'),
            ("checkFindings", 'c'),
            ("narrationMissing", 'w'),
        ]),
        report(&[("noVideo", 'b'), ("checkFindings", 'c')]),
    ];
    let p = combine(&sel, &reports);
    assert!(p.ready && p.warnings.is_empty());
    assert_eq!(
        p.confirmations.iter().map(|c| c.code).collect::<Vec<_>>(),
        ["maySpend"],
        "asked once, findings left to Check"
    );

    // Without Voice, Check or a final render in the batch, nothing is waived.
    let sel = normalize(&steps(&["sheet", "verify"])).unwrap();
    let p = combine(
        &sel,
        &[
            report(&[("narrationMissing", 'w'), ("checkFindings", 'c')]),
            report(&[("noVideo", 'b'), ("checkFindings", 'c')]),
        ],
    );
    assert!(!p.ready);
    assert_eq!((p.warnings.len(), p.confirmations.len()), (1, 1));

    // A draft is not the video Verify checks.
    let mut draft = steps(&["render", "verify"]);
    draft[0].options = vec!["draft".into()];
    let sel = normalize(&draft).unwrap();
    let p = combine(&sel, &[report(&[]), report(&[("noVideo", 'b')])]);
    assert!(!p.ready);
    assert!(p.warnings.iter().any(|w| w.code == "draftVerify"));
}

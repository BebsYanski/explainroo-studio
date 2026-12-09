//! Verification: what "succeeded" means for each stage (ARCHITECTURE 4.5 and the M4.3 addendum).
//! The exit code alone never decides success. Output Studio cannot interpret is `unverified`,
//! never a pass, and `check` findings are kept apart from execution errors.

use crate::services::media;
use crate::services::runner::{Outcome, RunStatus, VerificationCheck};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub level: String,
    pub scene: Option<String>,
    pub t: Option<f64>,
    pub message: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Verification {
    pub status: RunStatus,
    pub summary: String,
    pub checks: Vec<VerificationCheck>,
    /// `check` issues (errors, warnings, hints). Warnings never block, but are always shown.
    pub findings: Vec<Finding>,
    /// Facts gathered on the way (estimate seconds, media info), for display.
    pub facts: Value,
}

impl From<Verification> for Outcome {
    fn from(v: Verification) -> Self {
        let result =
            serde_json::json!({ "checks": v.checks, "findings": v.findings, "facts": v.facts });
        Outcome {
            status: v.status,
            summary: v.summary,
            checks: v.checks,
            result,
        }
    }
}

pub struct Context<'a> {
    pub project_dir: &'a Path,
    pub started: SystemTime,
    pub exit_code: Option<i32>,
    /// Full stdout, for JSON stages.
    pub stdout: &'a str,
    pub scene_ids: &'a [String],
    pub ffprobe: Option<&'a Path>,
    /// Parsed `history --json`, when the caller fetched it (render and verify).
    pub history: Option<&'a Value>,
    pub draft: bool,
}

fn check(name: &str, passed: bool, detail: impl Into<String>) -> VerificationCheck {
    VerificationCheck {
        name: name.into(),
        passed,
        detail: detail.into(),
    }
}

fn fresh(path: &Path, since: SystemTime) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|m| m >= since)
        .unwrap_or(false)
}

fn nonempty(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.len() > 0)
        .unwrap_or(false)
}

fn json_tail(stdout: &str) -> Option<Value> {
    let start = stdout.find('{')?;
    serde_json::from_str(stdout[start..].trim()).ok()
}

fn finish(
    checks: Vec<VerificationCheck>,
    ok_summary: &str,
    findings: Vec<Finding>,
    facts: Value,
) -> Verification {
    let failed: Vec<&VerificationCheck> = checks.iter().filter(|c| !c.passed).collect();
    let (status, summary) = if failed.is_empty() {
        (RunStatus::Succeeded, ok_summary.to_string())
    } else {
        (
            RunStatus::Unverified,
            format!(
                "Not verified: {}",
                failed
                    .iter()
                    .map(|c| c.detail.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        )
    };
    Verification {
        status,
        summary,
        checks,
        findings,
        facts,
    }
}

fn exit_zero(ctx: &Context<'_>) -> Option<Verification> {
    match ctx.exit_code {
        Some(0) => None,
        code => {
            let error = json_tail(ctx.stdout)
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string));
            let detail = match (code, error) {
                (_, Some(e)) => e,
                (Some(c), None) => format!("exit code {c}"),
                (None, None) => "the process was stopped".into(),
            };
            Some(Verification {
                status: RunStatus::Failed,
                summary: format!("Failed: {detail}"),
                checks: vec![check("exit code", false, detail)],
                findings: vec![],
                facts: Value::Null,
            })
        }
    }
}

pub fn verify(rule: &str, ctx: &Context<'_>) -> Verification {
    match rule {
        "check" => verify_check(ctx),
        _ => {
            if let Some(failed) = exit_zero(ctx) {
                return failed;
            }
            match rule {
                "estimate" => verify_estimate(ctx),
                "voice" => verify_voice(ctx),
                "sheet" => verify_sheet(ctx),
                "stills" => verify_stills(ctx),
                "render" => verify_render(ctx),
                "verify" => verify_verify(ctx),
                other => finish(
                    vec![check(
                        "rule",
                        false,
                        format!("unknown verification rule {other}"),
                    )],
                    "",
                    vec![],
                    Value::Null,
                ),
            }
        }
    }
}

fn verify_estimate(ctx: &Context<'_>) -> Verification {
    let parsed = json_tail(ctx.stdout);
    let seconds = parsed
        .as_ref()
        .and_then(|v| v.pointer("/estimate/seconds"))
        .and_then(|s| s.as_f64());
    let no_narration = parsed
        .as_ref()
        .is_some_and(|v| v.get("estimate").is_some_and(Value::is_null));
    if no_narration {
        return finish(
            vec![check("estimate", true, "the script has no narration yet")],
            "No estimate: the script has no narration yet.",
            vec![],
            Value::Null,
        );
    }
    let facts = parsed
        .as_ref()
        .and_then(|v| v.get("estimate").cloned())
        .unwrap_or(Value::Null);
    match seconds {
        Some(s) => finish(
            vec![check("estimate", true, format!("{s:.1} s"))],
            &format!(
                "About {}:{:02} long (an estimate).",
                (s / 60.0) as u64,
                (s % 60.0).round() as u64
            ),
            vec![],
            facts,
        ),
        None => finish(
            vec![check(
                "estimate",
                false,
                "the output did not contain estimate.seconds",
            )],
            "",
            vec![],
            Value::Null,
        ),
    }
}

fn verify_voice(ctx: &Context<'_>) -> Verification {
    let voice = ctx.project_dir.join("build/voice");
    let mut missing = Vec::new();
    for id in ctx.scene_ids {
        for ext in ["wav", "json"] {
            if !nonempty(&voice.join(format!("{id}.{ext}"))) {
                missing.push(format!("{id}.{ext}"));
            }
        }
    }
    let timeline = ctx.project_dir.join("build/timeline.json");
    let checks = vec![
        check(
            "scenes",
            !ctx.scene_ids.is_empty(),
            format!("{} scenes in script.md", ctx.scene_ids.len()),
        ),
        check(
            "narration files",
            missing.is_empty(),
            if missing.is_empty() {
                "every scene has build/voice/<scene>.wav and .json".into()
            } else {
                format!("missing in build/voice: {}", missing.join(", "))
            },
        ),
        check(
            "timeline",
            fresh(&timeline, ctx.started),
            if fresh(&timeline, ctx.started) {
                "build/timeline.json was written by this run".into()
            } else {
                "build/timeline.json was not written by this run".to_string()
            },
        ),
    ];
    finish(
        checks,
        &format!("Narration ready for {} scenes.", ctx.scene_ids.len()),
        vec![],
        Value::Null,
    )
}

/// Exit 0: passed (warnings and hints are shown, never hidden). Exit 1 with an issue list that has
/// errors: findings (review required). An `error` key: execution failure. Anything else: unverified.
fn verify_check(ctx: &Context<'_>) -> Verification {
    let parsed = json_tail(ctx.stdout);
    let issues = parsed
        .as_ref()
        .and_then(|v| v.get("issues"))
        .and_then(|i| i.as_array());
    let findings: Vec<Finding> = issues
        .map(|list| {
            list.iter()
                .map(|i| Finding {
                    level: i
                        .get("level")
                        .and_then(|x| x.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    scene: i.get("scene").and_then(|x| x.as_str()).map(str::to_string),
                    t: i.get("t").and_then(|x| x.as_f64()),
                    message: crate::services::runner::output::redact(
                        i.get("message").and_then(|x| x.as_str()).unwrap_or(""),
                    ),
                })
                .collect()
        })
        .unwrap_or_default();
    let errors = findings.iter().filter(|f| f.level == "error").count();
    let others = findings.len() - errors;
    let scenes = parsed
        .as_ref()
        .and_then(|v| v.get("scenes"))
        .and_then(|x| x.as_u64());
    let mk = |status, summary: String, checks| Verification {
        status,
        summary,
        checks,
        findings: findings.clone(),
        facts: Value::Null,
    };

    if let Some(err) = parsed
        .as_ref()
        .and_then(|v| v.get("error"))
        .and_then(|e| e.as_str())
    {
        return mk(
            RunStatus::Failed,
            format!("Check could not run: {err}"),
            vec![check("execution", false, err)],
        );
    }
    match (ctx.exit_code, issues.is_some()) {
        (Some(0), true) if errors == 0 => mk(
            RunStatus::Succeeded,
            if others == 0 {
                format!(
                    "No problems found{}.",
                    scenes
                        .map(|s| format!(" in {s} scenes"))
                        .unwrap_or_default()
                )
            } else {
                format!("No errors; {others} warning(s) or hint(s) to look at.")
            },
            vec![check("check", true, "no errors")],
        ),
        (Some(1), true) if errors > 0 => mk(
            RunStatus::Findings,
            format!("{errors} error(s) and {others} other finding(s) need your review."),
            vec![check("check", false, format!("{errors} error(s)"))],
        ),
        (Some(0), false) | (Some(1), false) | (Some(_), true) => mk(
            RunStatus::Unverified,
            "Check finished, but its result could not be read reliably.".into(),
            vec![check(
                "output",
                false,
                "unexpected check output for this exit code",
            )],
        ),
        (code @ (Some(_) | None), _) => mk(
            RunStatus::Failed,
            format!(
                "Check failed ({}).",
                code.map(|c| format!("exit code {c}"))
                    .unwrap_or_else(|| "stopped".into())
            ),
            vec![check("exit code", false, "no usable output")],
        ),
    }
}

fn verify_sheet(ctx: &Context<'_>) -> Verification {
    let sheet = ctx.project_dir.join("out/sheet.jpg");
    let ok = nonempty(&sheet) && fresh(&sheet, ctx.started);
    finish(
        vec![check(
            "out/sheet.jpg",
            ok,
            if ok {
                "written by this run"
            } else {
                "out/sheet.jpg was not written by this run"
            },
        )],
        "Contact sheet written: out/sheet.jpg.",
        vec![],
        Value::Null,
    )
}

fn verify_stills(ctx: &Context<'_>) -> Verification {
    // One still per scene, named like Explainroo names it (out/stills/<scene>@end.png).
    let mut missing = Vec::new();
    for id in ctx.scene_ids {
        let name = crate::services::outputs::still_name(id);
        let file = ctx.project_dir.join("out/stills").join(&name);
        if !(nonempty(&file) && fresh(&file, ctx.started)) {
            missing.push(name);
        }
    }
    let n = ctx.scene_ids.len();
    let checks = vec![
        check("scenes", n > 0, format!("{n} scenes in script.md")),
        check(
            "out/stills",
            missing.is_empty(),
            if missing.is_empty() {
                format!("{n} new still(s), one per scene")
            } else {
                format!("not written by this run: {}", missing.join(", "))
            },
        ),
    ];
    finish(
        checks,
        &format!("{n} still(s) written to out/stills."),
        vec![],
        Value::Null,
    )
}

/// History versions whose file matches `rel` (e.g. "out/video.mp4").
fn history_versions<'a>(history: &'a Value, rel: &str) -> Vec<&'a Value> {
    history
        .get("versions")
        .and_then(|v| v.as_array())
        .map(|vs| {
            vs.iter()
                .filter(|v| v.get("file").and_then(|f| f.as_str()) == Some(rel))
                .collect()
        })
        .unwrap_or_default()
}

fn verify_render(ctx: &Context<'_>) -> Verification {
    let rel = if ctx.draft {
        "out/draft.mp4"
    } else {
        "out/video.mp4"
    };
    let file: PathBuf = ctx.project_dir.join(rel);
    let mut checks = vec![check(
        rel,
        nonempty(&file),
        if nonempty(&file) {
            "exists"
        } else {
            "missing or empty"
        },
    )];
    if !nonempty(&file) {
        return finish(checks, "", vec![], Value::Null);
    }
    let mut facts = serde_json::json!({ "file": rel, "draft": ctx.draft });
    match ctx.ffprobe {
        Some(fp) => match media::ffprobe(fp, &file) {
            Ok(m) => {
                let ok = m.duration_seconds > 0.0 && m.width.is_some();
                checks.push(check(
                    "media",
                    ok,
                    format!(
                        "{:.1} s, {}x{}",
                        m.duration_seconds,
                        m.width.unwrap_or(0),
                        m.height.unwrap_or(0)
                    ),
                ));
                facts["media"] = serde_json::to_value(&m).unwrap_or(Value::Null);
            }
            Err(e) => checks.push(check("media", false, e)),
        },
        None => checks.push(check("media", false, "ffprobe is not available")),
    }
    let hash = media::sha256_file(&file).ok();
    facts["sha256"] = serde_json::json!(hash);
    let is_fresh = fresh(&file, ctx.started);
    if ctx.draft {
        // Drafts are not recorded as full versions; a fresh, readable file is enough.
        checks.push(check(
            "written by this run",
            is_fresh,
            if is_fresh {
                "yes"
            } else {
                "the draft file is older than this run"
            },
        ));
        return finish(checks, &format!("Draft written: {rel}."), vec![], facts);
    }
    // A final must be the current version in history (hash match). The file may be older than the
    // run when Explainroo only re-made the cover of an identical video.
    let recorded = ctx.history.map(|h| {
        history_versions(h, rel).into_iter().any(|v| {
            v.get("full").and_then(|f| f.as_bool()) == Some(true)
                && hash.is_some()
                && v.get("sha256").and_then(|s| s.as_str()) == hash.as_deref()
        })
    });
    match recorded {
        Some(true) => checks.push(check(
            "history",
            true,
            if is_fresh {
                "recorded as a full render with this file's hash"
            } else {
                "unchanged video confirmed by history (only the cover was re-made)"
            },
        )),
        Some(false) => checks.push(check(
            "history",
            false,
            "explainroo history has no full render with this file's hash",
        )),
        None => checks.push(check(
            "history",
            false,
            "explainroo history was not available",
        )),
    }
    finish(
        checks,
        &format!("Video rendered and verified: {rel}."),
        vec![],
        facts,
    )
}

fn verify_verify(ctx: &Context<'_>) -> Verification {
    let file = ctx.project_dir.join("out/video.mp4");
    let hash = media::sha256_file(&file).ok();
    let mut checks = vec![check(
        "out/video.mp4",
        hash.is_some(),
        if hash.is_some() { "exists" } else { "missing" },
    )];
    let version = ctx.history.and_then(|h| {
        history_versions(h, "out/video.mp4")
            .into_iter()
            .rev()
            .find(|v| hash.is_some() && v.get("sha256").and_then(|s| s.as_str()) == hash.as_deref())
    });
    let block = version.and_then(|v| v.get("verify"));
    match block.and_then(|b| b.get("ok")).and_then(|o| o.as_bool()) {
        Some(true) => checks.push(check(
            "verify",
            true,
            "explainroo recorded ok for this file",
        )),
        Some(false) => checks.push(check(
            "verify",
            false,
            "explainroo recorded problems for this file",
        )),
        None => checks.push(check(
            "verify",
            false,
            "no verify result recorded for the current file",
        )),
    }
    let warnings: Vec<Finding> = block
        .and_then(|b| b.get("warnings"))
        .and_then(|w| w.as_array())
        .map(|ws| {
            ws.iter()
                .filter_map(|w| w.as_str())
                .map(|m| Finding {
                    level: "warn".into(),
                    scene: None,
                    t: None,
                    message: m.to_string(),
                })
                .collect()
        })
        .unwrap_or_default();
    finish(
        checks,
        "Video verified.",
        warnings,
        block.cloned().unwrap_or(Value::Null),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;

    struct P {
        dir: tempfile::TempDir,
        start: SystemTime,
    }

    fn project() -> P {
        let dir = tempfile::tempdir().unwrap();
        // Files written before the "run" start count as old.
        let start = SystemTime::now() + Duration::from_millis(1);
        std::thread::sleep(Duration::from_millis(20));
        P { dir, start }
    }

    fn ctx<'a>(p: &'a P, exit: Option<i32>, stdout: &'a str, scenes: &'a [String]) -> Context<'a> {
        Context {
            project_dir: p.dir.path(),
            started: p.start,
            exit_code: exit,
            stdout,
            scene_ids: scenes,
            ffprobe: None,
            history: None,
            draft: false,
        }
    }

    fn write(p: &P, rel: &str, body: &str) {
        let path = p.dir.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    #[test]
    fn a_nonzero_exit_fails_and_shows_explainroos_error() {
        let p = project();
        let v = verify(
            "voice",
            &ctx(
                &p,
                Some(1),
                "{\n  \"error\": \"script.md is missing\"\n}",
                &[],
            ),
        );
        assert_eq!(v.status, RunStatus::Failed);
        assert!(v.summary.contains("script.md is missing"));
        assert_eq!(
            verify("sheet", &ctx(&p, None, "", &[])).status,
            RunStatus::Failed
        );
    }

    #[test]
    fn estimate_reads_seconds_or_reports_no_narration() {
        let p = project();
        let ok = verify(
            "estimate",
            &ctx(
                &p,
                Some(0),
                r#"{"estimate":{"seconds":237.7,"words":600}}"#,
                &[],
            ),
        );
        assert_eq!(ok.status, RunStatus::Succeeded);
        assert!(ok.summary.contains("3:58"), "{}", ok.summary);
        assert_eq!(ok.facts["words"], 600);
        let none = verify("estimate", &ctx(&p, Some(0), r#"{"estimate":null}"#, &[]));
        assert_eq!(none.status, RunStatus::Succeeded);
        assert_eq!(
            verify("estimate", &ctx(&p, Some(0), "Nothing was made.", &[])).status,
            RunStatus::Unverified
        );
    }

    #[test]
    fn voice_needs_every_scene_and_a_fresh_timeline() {
        let p = project();
        let scenes = vec!["intro".to_string(), "end".to_string()];
        write(&p, "build/voice/intro.wav", "x");
        write(&p, "build/voice/intro.json", "{}");
        write(&p, "build/timeline.json", "{}");
        let v = verify("voice", &ctx(&p, Some(0), "", &scenes));
        assert_eq!(v.status, RunStatus::Unverified);
        assert!(v.summary.contains("end.wav"), "{}", v.summary);
        write(&p, "build/voice/end.wav", "x");
        write(&p, "build/voice/end.json", "{}");
        assert_eq!(
            verify("voice", &ctx(&p, Some(0), "", &scenes)).status,
            RunStatus::Succeeded
        );
    }

    #[test]
    fn voice_with_an_old_timeline_is_not_verified() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("build/voice")).unwrap();
        fs::write(dir.path().join("build/voice/a.wav"), "x").unwrap();
        fs::write(dir.path().join("build/voice/a.json"), "{}").unwrap();
        fs::write(dir.path().join("build/timeline.json"), "{}").unwrap();
        std::thread::sleep(Duration::from_millis(20));
        let p = P {
            start: SystemTime::now(),
            dir,
        };
        let scenes = vec!["a".to_string()];
        assert_eq!(
            verify("voice", &ctx(&p, Some(0), "", &scenes)).status,
            RunStatus::Unverified
        );
    }

    const CHECK_CLEAN: &str = r#"{"issues":[],"scenes":6,"duration":232.4}"#;
    const CHECK_WARN: &str = r#"{"issues":[{"level":"warn","scene":"intro","t":1.5,"message":"text close to the edge"},{"level":"hint","scene":null,"t":null,"message":"consider a pause"}],"scenes":6,"duration":232.4}"#;
    const CHECK_ERR: &str = r#"{"issues":[{"level":"error","scene":"data-types","t":3.25,"message":"text overflows the safe area"},{"level":"warn","scene":"intro","t":1,"message":"x"}],"scenes":6,"duration":232.4}"#;

    #[test]
    fn check_separates_findings_from_execution_errors() {
        let p = project();
        let clean = verify("check", &ctx(&p, Some(0), CHECK_CLEAN, &[]));
        assert_eq!(
            (clean.status, clean.summary.as_str()),
            (RunStatus::Succeeded, "No problems found in 6 scenes.")
        );

        let warn = verify("check", &ctx(&p, Some(0), CHECK_WARN, &[]));
        assert_eq!(warn.status, RunStatus::Succeeded);
        assert_eq!(warn.findings.len(), 2, "warnings are never hidden");

        let err = verify("check", &ctx(&p, Some(1), CHECK_ERR, &[]));
        assert_eq!(err.status, RunStatus::Findings);
        assert_eq!(err.findings[0].scene.as_deref(), Some("data-types"));
        assert_eq!(err.findings[0].t, Some(3.25));

        let crash = verify(
            "check",
            &ctx(
                &p,
                Some(1),
                r#"{"error":"Chrome closed unexpectedly","stack":"..."}"#,
                &[],
            ),
        );
        assert_eq!(crash.status, RunStatus::Failed);
        assert!(crash.summary.contains("Chrome closed"));
    }

    /// Real `check --json` output from Explainroo 0.5.0 (2026-12-05), with paths scrubbed:
    /// a clean project, one with a deliberate overflow, and one with a scenes.js syntax error.
    #[test]
    fn real_check_output_is_classified_correctly() {
        let p = project();
        let clean = verify(
            "check",
            &ctx(&p, Some(0), include_str!("fixtures/check-clean.json"), &[]),
        );
        assert_eq!(
            (clean.status, clean.summary.as_str()),
            (RunStatus::Succeeded, "No problems found in 3 scenes.")
        );
        let found = verify(
            "check",
            &ctx(
                &p,
                Some(1),
                include_str!("fixtures/check-findings.json"),
                &[],
            ),
        );
        assert_eq!(found.status, RunStatus::Findings);
        assert_eq!(found.findings.len(), 1);
        assert_eq!(
            (found.findings[0].scene.as_deref(), found.findings[0].t),
            (Some("main"), Some(0.25))
        );
        assert!(found.findings[0].message.contains("runs off the frame"));
        let crash = verify(
            "check",
            &ctx(&p, Some(1), include_str!("fixtures/check-crash.json"), &[]),
        );
        assert_eq!(crash.status, RunStatus::Failed);
        assert!(
            crash.summary.contains("engine failed to start"),
            "{}",
            crash.summary
        );
    }

    #[test]
    fn check_output_that_does_not_fit_is_unverified_never_passed() {
        let p = project();
        assert_eq!(
            verify("check", &ctx(&p, Some(1), CHECK_WARN, &[])).status,
            RunStatus::Unverified,
            "exit 1 without errors"
        );
        assert_eq!(
            verify("check", &ctx(&p, Some(0), CHECK_ERR, &[])).status,
            RunStatus::Unverified,
            "exit 0 with errors"
        );
        assert_eq!(
            verify("check", &ctx(&p, Some(0), "no problems found", &[])).status,
            RunStatus::Unverified
        );
        assert_eq!(
            verify("check", &ctx(&p, Some(2), "", &[])).status,
            RunStatus::Failed
        );
    }

    #[test]
    fn sheet_and_stills_need_files_from_this_run() {
        let p = project();
        assert_eq!(
            verify("sheet", &ctx(&p, Some(0), "", &[])).status,
            RunStatus::Unverified
        );
        write(&p, "out/sheet.jpg", "jpg");
        assert_eq!(
            verify("sheet", &ctx(&p, Some(0), "", &[])).status,
            RunStatus::Succeeded
        );
        let scenes = vec!["intro".to_string(), "end".to_string()];
        assert_eq!(
            verify("stills", &ctx(&p, Some(0), "", &scenes)).status,
            RunStatus::Unverified
        );
        write(&p, "out/stills/intro@end.png", "png");
        let partial = verify("stills", &ctx(&p, Some(0), "", &scenes));
        assert_eq!(partial.status, RunStatus::Unverified);
        assert!(
            partial.summary.contains("end@end.png"),
            "{}",
            partial.summary
        );
        write(&p, "out/stills/end@end.png", "png");
        let v = verify("stills", &ctx(&p, Some(0), "", &scenes));
        assert_eq!(v.status, RunStatus::Succeeded);
        assert!(v.summary.starts_with("2 still"));
    }

    fn history_with(file: &str, sha: &str, full: bool, verify_ok: Option<bool>) -> Value {
        let mut v =
            serde_json::json!({"time":"2026-12-05T10:00:00Z","file":file,"full":full,"sha256":sha});
        if let Some(ok) = verify_ok {
            v["verify"] = serde_json::json!({"ok": ok, "warnings": ["loudness slightly low"]});
        }
        serde_json::json!({"open":[],"spend":{"usd":0},"versions":[v],"jobs":[]})
    }

    #[test]
    fn a_final_render_must_match_history_and_an_unchanged_video_is_accepted() {
        let p = project();
        write(&p, "out/video.mp4", "video-bytes");
        let sha = media::sha256_file(&p.dir.path().join("out/video.mp4")).unwrap();
        let mut c = ctx(&p, Some(0), "", &[]);
        // Without ffprobe the media check cannot pass: unverified, never succeeded.
        let h = history_with("out/video.mp4", &sha, true, None);
        c.history = Some(&h);
        let v = verify("render", &c);
        assert_eq!(v.status, RunStatus::Unverified);
        assert!(v.checks.iter().any(|x| x.name == "history" && x.passed));
        assert!(v.checks.iter().any(|x| x.name == "media" && !x.passed));
        // History with another hash or a partial render does not confirm the file.
        let wrong = history_with("out/video.mp4", "0000", true, None);
        c.history = Some(&wrong);
        assert!(
            verify("render", &c)
                .checks
                .iter()
                .any(|x| x.name == "history" && !x.passed)
        );
        let partial = history_with("out/video.mp4", &sha, false, None);
        c.history = Some(&partial);
        assert!(
            verify("render", &c)
                .checks
                .iter()
                .any(|x| x.name == "history" && !x.passed)
        );
    }

    #[test]
    fn verify_stage_needs_an_ok_verify_block_for_the_current_file() {
        let p = project();
        write(&p, "out/video.mp4", "v");
        let sha = media::sha256_file(&p.dir.path().join("out/video.mp4")).unwrap();
        let mut c = ctx(&p, Some(0), "", &[]);
        let ok = history_with("out/video.mp4", &sha, true, Some(true));
        c.history = Some(&ok);
        let v = verify("verify", &c);
        assert_eq!(v.status, RunStatus::Succeeded);
        assert_eq!(v.findings[0].message, "loudness slightly low");
        let bad = history_with("out/video.mp4", &sha, true, Some(false));
        c.history = Some(&bad);
        assert_eq!(verify("verify", &c).status, RunStatus::Unverified);
        let stale = history_with("out/video.mp4", "other", true, Some(true));
        c.history = Some(&stale);
        assert_eq!(
            verify("verify", &c).status,
            RunStatus::Unverified,
            "a verify of an older file does not count"
        );
    }
}

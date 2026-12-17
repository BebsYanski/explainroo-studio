//! Preflight (ARCHITECTURE 4.3): everything that must be true before a stage may run, plus what
//! the user must knowingly accept. Blockers stop a run; warnings inform; confirmations must be
//! explicitly accepted at run time. Nothing is checked by running Explainroo.

use super::cost::{self, CostAssessment, VoiceCost};
use super::procscan::ScanResult;
use super::{Stage, scene_ids};
use crate::services::environment::{EnvironmentReport, ExplainrooState, ToolSource, ToolState};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

pub const ACK_VERSION_KEY: &str = "acknowledged_explainroo_version";
pub const ALLOW_PAID_KEY: &str = "allow_paid_voice";

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub code: &'static str,
    pub message: String,
    /// A UI action that resolves it: "diagnostics", "acknowledgeVersion", "settings".
    pub action: Option<&'static str>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PreflightReport {
    pub stage: String,
    pub ready: bool,
    pub blockers: Vec<Item>,
    pub warnings: Vec<Item>,
    pub confirmations: Vec<Item>,
    pub cost: CostAssessment,
    /// The exact command that would run (display only).
    pub command: Vec<String>,
}

pub struct Inputs<'a> {
    pub stage: &'a Stage,
    pub options: &'a [String],
    pub project_dir: &'a Path,
    pub project_available: bool,
    pub video: Option<&'a Value>,
    pub env: &'a EnvironmentReport,
    pub settings: &'a HashMap<String, String>,
    pub studio_active_run: Option<i64>,
    pub external: &'a ScanResult,
    pub command: Vec<String>,
    /// The latest Check run of this project: (run id, status, summary).
    pub latest_check: Option<(i64, crate::services::runner::RunStatus, String)>,
    /// Stored keys and whether Explainroo can be isolated from its `.env` files (Phase F.2).
    pub keys: &'a crate::services::credentials::stage_keys::KeyPlan,
}

fn provider_name(id: &str) -> String {
    match id {
        "elevenlabs" => "ElevenLabs".into(),
        "cartesia" => "Cartesia".into(),
        other => other.to_string(),
    }
}

fn item(code: &'static str, message: impl Into<String>, action: Option<&'static str>) -> Item {
    Item {
        code,
        message: message.into(),
        action,
    }
}

pub fn evaluate(i: &Inputs<'_>) -> PreflightReport {
    let mut blockers = Vec::new();
    let mut warnings = Vec::new();
    let mut confirmations = Vec::new();
    let s = i.stage;

    // The project itself.
    if !i.project_available {
        blockers.push(item(
            "projectMissing",
            "The project folder or its video.json cannot be found.",
            None,
        ));
    }
    let script = std::fs::read_to_string(i.project_dir.join("script.md")).ok();
    if i.project_available && script.is_none() {
        blockers.push(item("scriptMissing", "script.md is missing.", None));
    }
    if i.project_available && i.video.is_none() {
        blockers.push(item(
            "videoJsonUnreadable",
            "video.json cannot be read as JSON.",
            None,
        ));
    }

    // Explainroo and its version.
    let ex = &i.env.explainroo;
    if ex.status.state != ExplainrooState::Found {
        blockers.push(item(
            "explainrooMissing",
            "Explainroo has not been found. Set its folder in Diagnostics.",
            Some("diagnostics"),
        ));
    } else if ex.version_matches != Some(true) {
        let version = ex
            .status
            .version
            .clone()
            .unwrap_or_else(|| "unknown".into());
        if i.settings.get(ACK_VERSION_KEY).map(String::as_str) != Some(version.as_str()) {
            blockers.push(item(
                "versionNotAcknowledged",
                format!("Explainroo {version} is installed, but Studio was tested with {}. Its output may differ. Acknowledge this to continue.", ex.tested_version),
                Some("acknowledgeVersion"),
            ));
        } else {
            warnings.push(item(
                "untestedVersion",
                format!(
                    "Running with Explainroo {version} (acknowledged; tested with {}).",
                    ex.tested_version
                ),
                None,
            ));
        }
    }

    // Tools.
    for need in &s.needs {
        let Some(tool) = i.env.tools.iter().find(|t| t.id == need.as_str()) else {
            continue;
        };
        if tool.state != ToolState::Ready {
            blockers.push(item(
                "toolMissing",
                format!(
                    "{} is needed for {} ({}).",
                    tool.label, s.label, tool.detail
                ),
                Some("diagnostics"),
            ));
        } else if need == "node" && tool.source != ToolSource::Configured {
            blockers.push(item(
                "nodeNotConfirmed",
                format!(
                    "Confirm which Node.js Studio should use (detected: {} {}).",
                    tool.version.clone().unwrap_or_default(),
                    tool.path.clone().unwrap_or_default()
                ),
                Some("diagnostics"),
            ));
        }
    }

    // Concurrency.
    if let Some(run) = i.studio_active_run {
        blockers.push(item(
            "studioRunActive",
            format!("Run #{run} is still active for this project."),
            None,
        ));
    }
    if !i.external.processes.is_empty() {
        let pids: Vec<String> = i
            .external
            .processes
            .iter()
            .map(|p| p.pid.to_string())
            .collect();
        blockers.push(item(
            "externalRun",
            format!("Explainroo is already working on this project outside Studio (process {}). Wait for it to finish.", pids.join(", ")),
            None,
        ));
    } else if !i.external.supported {
        warnings.push(item("externalUnchecked", "Studio cannot check for Explainroo commands started outside it on this system. Make sure none is running for this project.", None));
    }

    // Stage-specific prerequisites.
    if s.id == "verify" && !i.project_dir.join("out/video.mp4").is_file() {
        blockers.push(item(
            "noVideo",
            "There is no out/video.mp4 to verify. Render first.",
            None,
        ));
    }
    if s.may_buy_speech
        && s.id != "voice"
        && let Some(text) = &script
    {
        let missing = scene_ids(text)
            .iter()
            .filter(|id| {
                !i.project_dir
                    .join(format!("build/voice/{id}.wav"))
                    .is_file()
            })
            .count();
        if missing > 0 {
            warnings.push(item(
                "narrationMissing",
                format!("{missing} scene(s) have no narration yet; {} will make it first (that is the Voice stage's work).", s.label),
                None,
            ));
        }
    }
    if let Some(v) = i.video
        && (v.get("sizes").is_some() || v.get("languages").is_some())
    {
        warnings.push(item("variants", "This project defines extra sizes or languages. Studio runs the default size and language only.", None));
    }

    // Unresolved Check findings are never bypassed silently (ARCHITECTURE 4.10).
    if let Some((run, crate::services::runner::RunStatus::Findings, summary)) = &i.latest_check
        && ["sheet", "still", "render", "verify"].contains(&s.id.as_str())
    {
        confirmations.push(item(
            "checkFindings",
            format!("The latest Check (run #{run}) needs review: {summary} Continuing does not fix them."),
            None,
        ));
    }

    // Cost.
    let cost = cost::assess(i.video, s.may_buy_speech);
    if cost.may_spend {
        let allowed = i.settings.get(ALLOW_PAID_KEY).map(String::as_str) == Some("true");
        if !allowed {
            blockers.push(item(
                "paidVoiceBlocked",
                match cost.voice {
                    VoiceCost::Unknown => "Studio cannot tell whether this voice is free. Paid voices are blocked in Settings.".to_string(),
                    _ => format!("This project uses a paid voice ({}). Paid voices are blocked in Settings.", cost.providers.join(", ")),
                },
                Some("settings"),
            ));
        } else {
            confirmations.push(item(
                "maySpend",
                format!(
                    "{} Check your provider's prices before you continue.",
                    cost.explanation
                ),
                None,
            ));
        }
    }
    // Keys (Phase F.2): a Studio run may use only a key Studio passes it, and only when Explainroo
    // is proven to ignore its .env files for that run. Never relaxes the cost gate above.
    if cost.may_spend {
        for p in &cost.providers {
            let name = provider_name(p);
            if crate::services::credentials::stage_keys::stage_env(p).is_none() {
                blockers.push(item(
                    "providerNotInStudio",
                    format!("Studio does not pass keys for {name} yet, and runs started in Studio never use Explainroo's own key files. Run this stage in a terminal for now."),
                    None,
                ));
            } else if i.keys.isolation != Some(true) {
                blockers.push(item(
                    "isolationUnsupported",
                    "The installed Explainroo cannot be told to ignore its .env key files (EXPLAINROO_ENV_FILES), so Studio will not run a paid voice with it: another key could enter the run. Update Explainroo, or run this stage in a terminal.",
                    Some("diagnostics"),
                ));
            } else if i.keys.no_retry != Some(true) {
                blockers.push(item(
                    "retriesUnsupported",
                    "The installed Explainroo cannot be told to send each ElevenLabs request only once (EXPLAINROO_ELEVENLABS_RETRIES), so Studio will not run a paid voice with it: a busy answer could be tried again. Update Explainroo, or run this stage in a terminal.",
                    Some("diagnostics"),
                ));
            } else if !i.keys.keys.iter().any(|k| k == p) {
                blockers.push(item(
                    "keyMissing",
                    match &i.keys.store_error {
                        Some(e) => format!("This project's voice is {name}, and Studio could not read the key store: {e}"),
                        None => format!("This project's voice is {name}. Add your {name} key in Settings › Provider keys. Runs started in Studio never use Explainroo's own key files."),
                    },
                    Some("providers"),
                ));
            }
        }
    }
    for o in i.options {
        if let Some(text) = s
            .options
            .iter()
            .find(|x| &x.id == o)
            .and_then(|x| x.confirm.clone())
        {
            confirmations.push(item("option", text, None));
        }
    }

    PreflightReport {
        stage: s.id.clone(),
        ready: blockers.is_empty(),
        blockers,
        warnings,
        confirmations,
        cost,
        command: i.command.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::environment::{ExplainrooInfo, ExplainrooStatus, ToolStatus};
    use crate::services::stages::stage;
    use serde_json::json;

    fn tool(id: &'static str, source: ToolSource) -> ToolStatus {
        ToolStatus {
            id,
            label: id,
            purpose: "",
            required: true,
            state: ToolState::Ready,
            source,
            path: Some(format!("/bin/{id}")),
            version: Some("1.0.0".into()),
            detail: String::new(),
            remedy: None,
            candidates: vec![],
        }
    }

    fn env(version: &str) -> EnvironmentReport {
        EnvironmentReport {
            explainroo: ExplainrooInfo {
                status: ExplainrooStatus {
                    path: Some("/e".into()),
                    state: ExplainrooState::Found,
                    version: Some(version.into()),
                    detail: None,
                    node_requirement: None,
                },
                tested_version: "0.5.0",
                version_matches: Some(version == "0.5.0"),
                suggestion: None,
                remedy: None,
            },
            tools: vec![
                tool("node", ToolSource::Configured),
                tool("ffmpeg", ToolSource::Detected),
                tool("ffprobe", ToolSource::Detected),
                tool("chrome", ToolSource::Detected),
            ],
            platform: "test".into(),
            duration_ms: 0,
            ready_to_run: true,
        }
    }

    struct Fx {
        dir: tempfile::TempDir,
        env: EnvironmentReport,
        settings: HashMap<String, String>,
        video: Value,
        scan: ScanResult,
        active: Option<i64>,
        check: Option<(i64, crate::services::runner::RunStatus, String)>,
        keys: crate::services::credentials::stage_keys::KeyPlan,
    }

    fn fx() -> Fx {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("script.md"),
            "# T\n## intro\nHello.\n## end\nBye.\n",
        )
        .unwrap();
        Fx {
            dir,
            env: env("0.5.0"),
            settings: HashMap::new(),
            video: json!({"voice": "af_heart"}),
            scan: ScanResult {
                supported: true,
                processes: vec![],
            },
            active: None,
            check: None,
            keys: crate::services::credentials::stage_keys::KeyPlan {
                isolation: Some(true),
                no_retry: Some(true),
                keys: vec!["elevenlabs".into()],
                store_error: None,
            },
        }
    }

    fn run(f: &Fx, stage_id: &str, options: &[String]) -> PreflightReport {
        evaluate(&Inputs {
            stage: stage(stage_id).unwrap(),
            options,
            project_dir: f.dir.path(),
            project_available: true,
            video: Some(&f.video),
            env: &f.env,
            settings: &f.settings,
            studio_active_run: f.active,
            external: &f.scan,
            command: vec!["node".into()],
            latest_check: f.check.clone(),
            keys: &f.keys,
        })
    }

    fn codes(items: &[Item]) -> Vec<&'static str> {
        items.iter().map(|i| i.code).collect()
    }

    #[test]
    fn a_healthy_free_project_is_ready() {
        let f = fx();
        let r = run(&f, "estimate", &[]);
        assert!(r.ready, "{:?}", r.blockers);
        assert!(r.confirmations.is_empty());
    }

    #[test]
    fn node_must_be_confirmed_and_tools_present() {
        let mut f = fx();
        f.env.tools[0].source = ToolSource::Detected;
        assert_eq!(
            codes(&run(&f, "estimate", &[]).blockers),
            ["nodeNotConfirmed"]
        );
        f.env.tools[0].source = ToolSource::Configured;
        f.env.tools[3].state = ToolState::Missing;
        assert!(
            run(&f, "estimate", &[]).ready,
            "estimate does not need Chrome"
        );
        assert_eq!(codes(&run(&f, "sheet", &[]).blockers), ["toolMissing"]);
    }

    #[test]
    fn an_untested_version_must_be_acknowledged_for_that_exact_version() {
        let mut f = fx();
        f.env = env("0.6.0");
        assert_eq!(
            codes(&run(&f, "estimate", &[]).blockers),
            ["versionNotAcknowledged"]
        );
        f.settings.insert(ACK_VERSION_KEY.into(), "0.5.9".into());
        assert_eq!(
            codes(&run(&f, "estimate", &[]).blockers),
            ["versionNotAcknowledged"]
        );
        f.settings.insert(ACK_VERSION_KEY.into(), "0.6.0".into());
        let r = run(&f, "estimate", &[]);
        assert!(r.ready);
        assert_eq!(codes(&r.warnings), ["untestedVersion"]);
    }

    #[test]
    fn paid_voices_are_blocked_by_default_and_need_confirmation_when_allowed() {
        let mut f = fx();
        f.video = json!({"voice": {"provider": "elevenlabs", "id": "v1"}});
        assert!(run(&f, "estimate", &[]).ready, "estimate never buys speech");
        let r = run(&f, "render", &[]);
        assert_eq!(codes(&r.blockers), ["paidVoiceBlocked"]);
        assert_eq!(r.blockers[0].action, Some("settings"));
        f.settings.insert(ALLOW_PAID_KEY.into(), "true".into());
        let r = run(&f, "render", &[]);
        assert!(r.ready);
        assert_eq!(codes(&r.confirmations), ["maySpend"]);
    }

    #[test]
    fn a_paid_voice_runs_in_studio_only_with_isolation_and_a_studio_key_and_never_skips_the_gate() {
        let mut f = fx();
        f.video = json!({"voice": {"provider": "elevenlabs", "id": "v1"}});
        f.settings.insert(ALLOW_PAID_KEY.into(), "true".into());
        // Everything in place: still the per-run confirmation.
        let r = run(&f, "voice", &[]);
        assert!(r.ready);
        assert_eq!(codes(&r.confirmations), ["maySpend"]);
        // A key alone never lifts the paid-voice block.
        f.settings.insert(ALLOW_PAID_KEY.into(), "false".into());
        assert_eq!(codes(&run(&f, "voice", &[]).blockers), ["paidVoiceBlocked"]);
        f.settings.insert(ALLOW_PAID_KEY.into(), "true".into());
        // No Studio key: Explainroo's own key files are never a fallback.
        f.keys.keys.clear();
        let r = run(&f, "voice", &[]);
        assert_eq!(codes(&r.blockers), ["keyMissing"]);
        assert_eq!(r.blockers[0].action, Some("providers"));
        // Isolation not supported, or unknown: blocked, whatever the key.
        f.keys.keys = vec!["elevenlabs".into()];
        for iso in [Some(false), None] {
            f.keys.isolation = iso;
            assert_eq!(
                codes(&run(&f, "voice", &[]).blockers),
                ["isolationUnsupported"],
                "{iso:?}"
            );
        }
        f.keys.isolation = Some(true);
        for retry in [Some(false), None] {
            f.keys.no_retry = retry;
            assert_eq!(
                codes(&run(&f, "voice", &[]).blockers),
                ["retriesUnsupported"],
                "{retry:?}"
            );
        }
        f.keys.no_retry = Some(true);
        // Cartesia (later step) and unknown providers: not from Studio.
        for provider in ["cartesia", "newvendor"] {
            f.video = json!({"voice": {"provider": provider, "id": "v1"}});
            assert_eq!(
                codes(&run(&f, "voice", &[]).blockers),
                ["providerNotInStudio"],
                "{provider}"
            );
        }
        // Stages that never buy speech need no key, and free voices need none either.
        f.keys.keys.clear();
        f.video = json!({"voice": {"provider": "elevenlabs", "id": "v1"}});
        assert!(run(&f, "estimate", &[]).ready);
        f.video = json!({"voice": "af_heart"});
        assert!(run(&f, "voice", &[]).ready);
    }

    #[test]
    fn force_needs_its_own_confirmation() {
        let f = fx();
        let r = run(&f, "voice", &["force".into()]);
        assert_eq!(codes(&r.confirmations), ["option"]);
        assert!(
            r.confirmations[0]
                .message
                .contains("buys every sentence again")
        );
    }

    #[test]
    fn concurrent_work_blocks() {
        let mut f = fx();
        f.active = Some(9);
        f.scan
            .processes
            .push(super::super::procscan::ExternalProcess {
                pid: 4242,
                command: "node explainroo.js render".into(),
            });
        assert_eq!(
            codes(&run(&f, "estimate", &[]).blockers),
            ["studioRunActive", "externalRun"]
        );
        f.active = None;
        f.scan = ScanResult {
            supported: false,
            processes: vec![],
        };
        let r = run(&f, "estimate", &[]);
        assert!(r.ready);
        assert_eq!(codes(&r.warnings), ["externalUnchecked"]);
    }

    #[test]
    fn stage_prerequisites_and_warnings() {
        let mut f = fx();
        assert_eq!(codes(&run(&f, "verify", &[]).blockers), ["noVideo"]);
        let r = run(&f, "render", &[]);
        assert_eq!(codes(&r.warnings), ["narrationMissing"]);
        assert!(r.warnings[0].message.starts_with("2 scene(s)"));
        std::fs::create_dir_all(f.dir.path().join("build/voice")).unwrap();
        for id in ["intro", "end"] {
            std::fs::write(f.dir.path().join(format!("build/voice/{id}.wav")), "x").unwrap();
        }
        assert!(run(&f, "render", &[]).warnings.is_empty());
        f.video = json!({"voice": "af_heart", "sizes": {"shorts": {}}});
        assert_eq!(codes(&run(&f, "render", &[]).warnings), ["variants"]);
    }

    #[test]
    fn unresolved_check_findings_need_an_explicit_decision_for_later_stages() {
        let mut f = fx();
        f.check = Some((
            12,
            crate::services::runner::RunStatus::Findings,
            "1 error(s) and 0 other finding(s) need your review.".into(),
        ));
        assert_eq!(
            codes(&run(&f, "sheet", &[]).confirmations),
            ["checkFindings"]
        );
        assert!(
            run(&f, "render", &[])
                .confirmations
                .iter()
                .any(|c| c.message.contains("run #12"))
        );
        assert!(
            run(&f, "check", &[]).confirmations.is_empty(),
            "running Check again needs no confirmation"
        );
        assert!(run(&f, "voice", &[]).confirmations.is_empty());
        f.check = Some((
            13,
            crate::services::runner::RunStatus::Succeeded,
            "No problems found.".into(),
        ));
        assert!(run(&f, "sheet", &[]).confirmations.is_empty());
    }

    #[test]
    fn a_missing_project_or_script_blocks() {
        let f = fx();
        std::fs::remove_file(f.dir.path().join("script.md")).unwrap();
        assert_eq!(codes(&run(&f, "estimate", &[]).blockers), ["scriptMissing"]);
    }
}

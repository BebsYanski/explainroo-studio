//! Production stages: definitions with each stage's latest run, preflight, acknowledging an
//! untested Explainroo version, starting a stage, spend from Explainroo's history, stage output
//! images and the rendered video. `launch` is shared by guided and automatic mode.

use crate::db::{AppError, Db};
use crate::services::batch::Batches;
use crate::services::credentials::stage_keys::{self, KeyPlan, StageKeys};
use crate::services::environment::{self, EnvironmentCache, EnvironmentReport, ExplainrooState};
use crate::services::projects::detail;
use crate::services::providers;
use crate::services::runner::{CommandSpec, RunExtras, RunRecord, Runner};
use crate::services::stages::history::{self as explainroo_history, Spend};
use crate::services::stages::preflight::{self, ACK_VERSION_KEY, PreflightReport};
use crate::services::stages::{self, Stage, procscan, verify};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;

/// Stages that may be started from Studio in this version.
pub const RUNNABLE_STAGES: &[&str] = &[
    "estimate", "voice", "check", "sheet", "still", "render", "verify",
];
pub const STAGE_PREFIX: &str = "stage:";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageRow {
    #[serde(flatten)]
    pub stage: Stage,
    pub runnable: bool,
    pub latest_run: Option<RunRecord>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StagesView {
    pub explainroo_version: String,
    pub stages: Vec<StageRow>,
}

pub(crate) async fn env_report(
    db: &Db,
    cache: &EnvironmentCache,
) -> Result<EnvironmentReport, AppError> {
    let settings = db.all_settings()?;
    let cache = cache.clone();
    tauri::async_runtime::spawn_blocking(move || cache.get_or_build(&settings, false))
        .await
        .map_err(|e| AppError::Invalid(format!("environment check failed: {e}")))?
}

#[tauri::command]
pub async fn list_stages(
    runner: State<'_, Arc<Runner>>,
    project_id: i64,
) -> Result<StagesView, AppError> {
    let defs = stages::definitions()?;
    let latest = runner.latest_by_stage(project_id)?;
    Ok(StagesView {
        explainroo_version: defs.explainroo_version.clone(),
        stages: defs
            .stages
            .iter()
            .map(|s| StageRow {
                stage: s.clone(),
                runnable: RUNNABLE_STAGES.contains(&s.id.as_str()),
                latest_run: latest
                    .iter()
                    .find(|r| r.stage == format!("{STAGE_PREFIX}{}", s.id))
                    .cloned(),
            })
            .collect(),
    })
}

pub(super) struct Prepared {
    pub(super) report: PreflightReport,
    stage: &'static Stage,
    project_dir: PathBuf,
    env: EnvironmentReport,
    args: Vec<String>,
    plan: KeyPlan,
}

pub(super) async fn prepare(
    db: &Db,
    cache: &EnvironmentCache,
    keys: &Arc<StageKeys>,
    runner: &Runner,
    project_id: i64,
    stage_id: &str,
    options: &[String],
) -> Result<Prepared, AppError> {
    let stage = stages::stage(stage_id)?;
    let project = db.get_project(project_id)?;
    let project_dir = PathBuf::from(&project.path);
    let env = env_report(db, cache).await?;
    let settings = db.all_settings()?;
    let available = detail::is_available(&project_dir);
    let video = std::fs::read_to_string(project_dir.join("video.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let args = stages::build_args(stage, &project_dir, options)?;
    let node = env
        .tools
        .iter()
        .find(|t| t.id == "node")
        .and_then(|t| t.path.clone())
        .unwrap_or_else(|| "node".into());
    let entry = env
        .explainroo
        .status
        .path
        .as_deref()
        .map(|p| Path::new(p).join("bin/explainroo.js").display().to_string())
        .unwrap_or_else(|| "explainroo.js".into());
    let mut command = vec![node, entry];
    command.extend(args.iter().cloned());
    let external = {
        let dir = project_dir.clone();
        let groups = runner.own_groups()?;
        tauri::async_runtime::spawn_blocking(move || procscan::scan(&dir, &groups))
            .await
            .map_err(|e| AppError::Invalid(format!("process scan failed: {e}")))?
    };
    let latest_check = runner
        .latest_by_stage(project_id)?
        .into_iter()
        .find(|r| r.stage == format!("{STAGE_PREFIX}check"))
        .map(|r| (r.id, r.status, r.summary.unwrap_or_default()));
    let plan = {
        let (keys, er) = (keys.clone(), providers::explainroo_from(&env));
        tauri::async_runtime::spawn_blocking(move || keys.plan(er.as_ref()))
            .await
            .map_err(|e| AppError::Invalid(format!("key check failed: {e}")))?
    };
    let report = preflight::evaluate(&preflight::Inputs {
        stage,
        options,
        project_dir: &project_dir,
        project_available: available,
        video: video.as_ref(),
        env: &env,
        settings: &settings,
        studio_active_run: runner.active_for(project_id)?.map(|r| r.id),
        external: &external,
        command,
        latest_check,
        keys: &plan,
    });
    Ok(Prepared {
        report,
        stage,
        project_dir,
        env,
        args,
        plan,
    })
}

#[tauri::command]
#[expect(clippy::too_many_arguments, reason = "five of them are Tauri state")]
pub async fn preflight_stage(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    keys: State<'_, Arc<StageKeys>>,
    runner: State<'_, Arc<Runner>>,
    batches: State<'_, Arc<Batches>>,
    project_id: i64,
    stage: String,
    options: Option<Vec<String>>,
) -> Result<PreflightReport, AppError> {
    let options = options.unwrap_or_default();
    let mut report = prepare(&db, &cache, &keys, &runner, project_id, &stage, &options)
        .await?
        .report;
    if batches.is_open(project_id) {
        report.ready = false;
        report.blockers.push(preflight::Item {
            code: "batchOpen",
            message: BATCH_OPEN.into(),
            action: None,
        });
    }
    Ok(report)
}

/// Records that the user accepts running the currently installed (untested) Explainroo version.
#[tauri::command]
pub async fn acknowledge_explainroo_version(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
) -> Result<String, AppError> {
    let env = env_report(&db, &cache).await?;
    let version = match (&env.explainroo.status.state, &env.explainroo.status.version) {
        (ExplainrooState::Found, Some(v)) => v.clone(),
        _ => return Err(AppError::Invalid("Explainroo has not been found.".into())),
    };
    db.put_setting(ACK_VERSION_KEY, &version)?;
    Ok(version)
}

/// Blocks guided runs while an automatic run is open for the project.
pub(super) fn refuse_if_batch_open(batches: &Batches, project_id: i64) -> Result<(), AppError> {
    if batches.is_open(project_id) {
        return Err(AppError::Busy(BATCH_OPEN.into()));
    }
    Ok(())
}

const BATCH_OPEN: &str = "An automatic run is open for this project. Finish or end it first.";

/// Starts one stage in guided mode.
#[tauri::command]
#[expect(clippy::too_many_arguments, reason = "four of them are Tauri state")]
pub async fn start_stage(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    keys: State<'_, Arc<StageKeys>>,
    runner: State<'_, Arc<Runner>>,
    batches: State<'_, Arc<Batches>>,
    project_id: i64,
    stage: String,
    options: Option<Vec<String>>,
    confirmed: Option<Vec<String>>,
) -> Result<RunRecord, AppError> {
    refuse_if_batch_open(&batches, project_id)?;
    let request = Launch {
        project_id,
        stage,
        options: options.unwrap_or_default(),
        confirmed: confirmed.unwrap_or_default(),
        batch_id: None,
    };
    launch(&db, &cache, &keys, &runner, request).await
}

/// Whether this launch will pass a stored key (a paid run with a provider Studio handles).
fn secret_env_planned(cost: &crate::services::stages::cost::CostAssessment) -> bool {
    cost.may_spend
        && cost
            .providers
            .iter()
            .any(|x| stage_keys::stage_env(x).is_some())
}

pub(super) struct Launch {
    pub project_id: i64,
    pub stage: String,
    pub options: Vec<String>,
    pub confirmed: Vec<String>,
    /// Set when an automatic run starts the stage.
    pub batch_id: Option<String>,
}

/// Starts a stage after a fresh preflight. Refuses when anything blocks, or when a confirmation
/// (paid voice, --force, Check findings) is not in `confirmed`.
pub(super) async fn launch(
    db: &Db,
    cache: &EnvironmentCache,
    keys: &Arc<StageKeys>,
    runner: &Arc<Runner>,
    request: Launch,
) -> Result<RunRecord, AppError> {
    let Launch {
        project_id,
        stage,
        options,
        confirmed,
        batch_id,
    } = request;
    if !RUNNABLE_STAGES.contains(&stage.as_str()) {
        return Err(AppError::Invalid(format!(
            "Running the {stage} stage from Studio is not available yet."
        )));
    }
    let p = prepare(db, cache, keys, runner, project_id, &stage, &options).await?;
    if !p.report.ready {
        let reasons: Vec<String> = p
            .report
            .blockers
            .iter()
            .map(|b| b.message.clone())
            .collect();
        return Err(AppError::Invalid(format!(
            "Not ready: {}",
            reasons.join(" ")
        )));
    }
    if let Some(c) = p
        .report
        .confirmations
        .iter()
        .find(|c| !confirmed.iter().any(|x| x == c.code))
    {
        return Err(AppError::Invalid(format!(
            "Needs your confirmation: {}",
            c.message
        )));
    }

    let node = p
        .env
        .tools
        .iter()
        .find(|t| t.id == "node")
        .and_then(|t| t.path.clone())
        .ok_or_else(|| AppError::Invalid("no Node.js".into()))?;
    let root = PathBuf::from(
        p.env
            .explainroo
            .status
            .path
            .clone()
            .ok_or_else(|| AppError::Invalid("no Explainroo".into()))?,
    );
    let mut args = vec![root.join("bin/explainroo.js").display().to_string()];
    args.extend(p.args);
    let mut env = vec![(
        "PATH".to_string(),
        environment::child_path(Path::new(&node))
            .to_string_lossy()
            .into_owned(),
    )];
    if let Some(chrome) = db.all_settings()?.get("chrome_path") {
        env.push(("EXPLAINROO_CHROME".into(), chrome.clone()));
    }
    // Isolation (PHASE_F_DESIGN 12.1, lever D): no .env file may supply a key to a Studio run.
    // Always sent (ignored by an Explainroo without them); a paid run also needs them proven.
    env.extend(providers::studio_switches());
    let mut key_notes = Vec::new();
    if p.plan.isolation == Some(true) {
        key_notes.push(
            "Isolated run: Explainroo reads no .env key files (EXPLAINROO_ENV_FILES=0)."
                .to_string(),
        );
    }
    if p.plan.no_retry == Some(true) && secret_env_planned(&p.report.cost) {
        key_notes.push(
            "ElevenLabs requests are sent once, never retried (EXPLAINROO_ELEVENLABS_RETRIES=0)."
                .to_string(),
        );
    }
    // A stored key goes only to a run that may buy from its provider; preflight has already
    // required isolation, the key and the cost confirmation.
    let mut secret_env = Vec::new();
    if p.report.cost.may_spend {
        for provider in &p.report.cost.providers {
            if let Some(var) = stage_keys::stage_env(provider) {
                let vault = keys.vault.clone();
                let secret = tauri::async_runtime::spawn_blocking(move || vault.load(var))
                    .await
                    .map_err(|e| AppError::Invalid(format!("key store read failed: {e}")))?
                    .map_err(AppError::Invalid)?
                    .ok_or_else(|| {
                        AppError::Invalid(format!(
                            "The {provider} key is no longer in the key store. Add it again in Settings › Provider keys."
                        ))
                    })?;
                key_notes.push(format!(
                    "Key passed to this run only: {var} (from your key store; never shown or logged)."
                ));
                secret_env.push((var.to_string(), secret));
            }
        }
    }
    let spec = CommandSpec {
        program: PathBuf::from(&node),
        args,
        cwd: p.project_dir.clone(),
        env,
        secret_env,
    };

    let scene_ids = std::fs::read_to_string(p.project_dir.join("script.md"))
        .map(|s| stages::scene_ids(&s))
        .unwrap_or_default();
    let ffprobe = p
        .env
        .tools
        .iter()
        .find(|t| t.id == "ffprobe")
        .and_then(|t| t.path.clone())
        .map(PathBuf::from);
    let rule = p.stage.verify.clone();
    let project_dir = p.project_dir.clone();
    let draft = options.iter().any(|o| o == "draft");
    // Render and Verify are judged against Explainroo's own history (read after the run).
    let needs_history = matches!(rule.as_str(), "render" | "verify");
    let (history_node, history_entry) = (PathBuf::from(&node), root.join("bin/explainroo.js"));
    let mut notes = Vec::new();
    if p.stage.json {
        notes.push(
            "This stage runs in JSON mode: Explainroo prints no progress until it has finished."
                .to_string(),
        );
    }
    if let Some(c) = p
        .report
        .confirmations
        .iter()
        .find(|c| c.code == "checkFindings")
    {
        notes.push(format!(
            "You chose to continue although {}",
            c.message.trim_start_matches("The latest ")
        ));
    }
    if p.report.confirmations.iter().any(|c| c.code == "maySpend") {
        notes.push("You confirmed that this run may buy speech.".to_string());
    }
    notes.extend(key_notes);
    let mode = if batch_id.is_some() {
        "automatic"
    } else {
        "guided"
    };
    let extras = RunExtras {
        notes,
        batch_id,
        capture_stdout: p.stage.json,
        explainroo_version: p.env.explainroo.status.version.clone(),
        verifier: Some(Box::new(move |info| {
            let history = needs_history
                .then(|| {
                    explainroo_history::run(
                        &history_node,
                        &history_entry,
                        &project_dir,
                        environment::child_path(&history_node),
                    )
                    .ok()
                })
                .flatten();
            verify::verify(
                &rule,
                &verify::Context {
                    project_dir: &project_dir,
                    started: info.started,
                    exit_code: info.exit_code,
                    stdout: info.stdout,
                    scene_ids: &scene_ids,
                    ffprobe: ffprobe.as_deref(),
                    history: history.as_ref(),
                    draft,
                },
            )
            .into()
        })),
    };
    runner.start_with(
        project_id,
        &format!("{STAGE_PREFIX}{stage}"),
        mode,
        spec,
        extras,
    )
}

/// Spend recorded in the project's Explainroo history (read-only `history --json`).
#[tauri::command]
pub async fn get_project_spend(
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    project_id: i64,
) -> Result<Spend, AppError> {
    let project = db.get_project(project_id)?;
    let env = env_report(&db, &cache).await?;
    let root = match (&env.explainroo.status.state, &env.explainroo.status.path) {
        (ExplainrooState::Found, Some(p)) => PathBuf::from(p),
        _ => {
            return Err(AppError::Invalid(
                "Set the Explainroo folder in Diagnostics first.".into(),
            ));
        }
    };
    let node = env
        .tools
        .iter()
        .find(|t| t.id == "node" && t.state == crate::services::environment::ToolState::Ready)
        .and_then(|t| t.path.clone())
        .ok_or_else(|| AppError::Invalid("No suitable Node.js was found.".into()))?;
    let dir = PathBuf::from(project.path);
    tauri::async_runtime::spawn_blocking(move || {
        let v = explainroo_history::run(
            Path::new(&node),
            &root.join("bin/explainroo.js"),
            &dir,
            environment::child_path(Path::new(&node)),
        )?;
        explainroo_history::parse_spend(&v)
    })
    .await
    .map_err(|e| AppError::Invalid(format!("history failed: {e}")))?
    .map_err(AppError::Invalid)
}

/// Images a stage produced (contact sheet, stills), with existence and size.
#[tauri::command]
pub async fn list_stage_images(
    db: State<'_, Db>,
    project_id: i64,
    stage: String,
) -> Result<Vec<crate::services::outputs::OutputImage>, AppError> {
    let project = db.get_project(project_id)?;
    let dir = PathBuf::from(&project.path);
    let ids = std::fs::read_to_string(dir.join("script.md"))
        .map(|s| stages::scene_ids(&s))
        .unwrap_or_default();
    Ok(crate::services::outputs::stage_images(&dir, &stage, &ids))
}

/// One output image as a data URL. Only PNG/JPEG files inside the project's out folder.
#[tauri::command]
pub async fn read_output_image(
    db: State<'_, Db>,
    project_id: i64,
    rel_path: String,
) -> Result<String, AppError> {
    let project = db.get_project(project_id)?;
    let path = crate::services::outputs::resolve_output(Path::new(&project.path), &rel_path)?;
    tauri::async_runtime::spawn_blocking(move || crate::services::outputs::data_url(&path))
        .await
        .map_err(|e| AppError::Invalid(format!("reading the image failed: {e}")))?
}

/// Opens one output image in the system's image viewer (same checks as previews).
#[tauri::command]
pub async fn open_output_image(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    project_id: i64,
    rel_path: String,
) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    let project = db.get_project(project_id)?;
    let path = crate::services::outputs::resolve_output(Path::new(&project.path), &rel_path)?;
    app.opener()
        .open_path(path.display().to_string(), None::<&str>)
        .map_err(|e| AppError::Invalid(format!("could not open the image: {e}")))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoPreview {
    /// Absolute path of the validated file (display only).
    pub path: String,
    /// Loopback URL of this file for the embedded player (see services/media_server.rs).
    pub url: String,
    pub rel_path: String,
    pub size_bytes: u64,
    pub media: Option<crate::services::media::MediaInfo>,
    pub media_error: Option<String>,
}

/// Prepares the rendered video (out/video.mp4, or out/draft.mp4) for the embedded player: validates
/// it and registers exactly this file with the loopback media server. `None` when there is no video.
#[tauri::command]
pub async fn video_preview(
    media: State<'_, crate::services::media_server::MediaServer>,
    db: State<'_, Db>,
    cache: State<'_, EnvironmentCache>,
    project_id: i64,
    draft: bool,
) -> Result<Option<VideoPreview>, AppError> {
    let project = db.get_project(project_id)?;
    let rel = if draft {
        "out/draft.mp4"
    } else {
        "out/video.mp4"
    };
    let dir = PathBuf::from(&project.path);
    if !dir.join(rel).exists() {
        return Ok(None);
    }
    let path = crate::services::outputs::resolve_video(&dir, rel)?;
    let size_bytes = std::fs::metadata(&path)?.len();
    let env = env_report(&db, &cache).await?;
    let ffprobe = env
        .tools
        .iter()
        .find(|t| t.id == "ffprobe")
        .and_then(|t| t.path.clone());
    let probe_path = path.clone();
    let probed = tauri::async_runtime::spawn_blocking(move || {
        ffprobe.map(|f| crate::services::media::ffprobe(Path::new(&f), &probe_path))
    })
    .await
    .map_err(|e| AppError::Invalid(format!("probe failed: {e}")))?;
    let url = media.url_for(&path).map_err(AppError::Invalid)?;
    let (info, media_error) = match probed {
        Some(Ok(m)) => (Some(m), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, Some("ffprobe is not available".into())),
    };
    Ok(Some(VideoPreview {
        path: path.display().to_string(),
        url,
        rel_path: rel.into(),
        size_bytes,
        media: info,
        media_error,
    }))
}

/// Opens the rendered video in the system's video player (same validation as the preview).
#[tauri::command]
pub async fn open_video(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    project_id: i64,
    draft: bool,
) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    let project = db.get_project(project_id)?;
    let rel = if draft {
        "out/draft.mp4"
    } else {
        "out/video.mp4"
    };
    let path = crate::services::outputs::resolve_video(Path::new(&project.path), rel)?;
    app.opener()
        .open_path(path.display().to_string(), None::<&str>)
        .map_err(|e| AppError::Invalid(format!("could not open the video: {e}")))
}

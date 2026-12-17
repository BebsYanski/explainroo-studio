//! Environment: where Explainroo, Node, ffmpeg, ffprobe, Chrome and VS Code are, which versions
//! they have, and what Explainroo's own `doctor` says. Everything is read-only: Studio proposes
//! paths and explains how to fix problems, but never installs or changes system configuration.

pub mod locate;
pub mod probe;

use crate::db::AppError;
use crate::services::runner::output::redact;
use locate::{Origin, Version};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The Explainroo version Studio's stage definitions are written and tested against.
pub const TESTED_EXPLAINROO_VERSION: &str = "0.5.0";
const MAX_PACKAGE_JSON_BYTES: u64 = 256 * 1024;
const DOCTOR_TIMEOUT: Duration = Duration::from_secs(120);

/// Settings keys holding user-chosen tool paths.
pub const TOOL_KEYS: &[(&str, &str)] = &[
    ("node", "node_path"),
    ("ffmpeg", "ffmpeg_path"),
    ("ffprobe", "ffprobe_path"),
    ("chrome", "chrome_path"),
];

#[derive(Serialize, Debug, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum ExplainrooState {
    NotConfigured,
    FolderMissing,
    NotExplainroo,
    Found,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExplainrooStatus {
    pub path: Option<String>,
    pub state: ExplainrooState,
    pub version: Option<String>,
    pub detail: Option<String>,
    /// The Node requirement from Explainroo's package.json `engines.node`.
    pub node_requirement: Option<String>,
}

/// Read-only check of a folder: `bin/explainroo.js` exists and `package.json` names `explainroo`.
pub fn explainroo_status(configured: Option<&str>) -> ExplainrooStatus {
    let Some(path) = configured.map(str::trim).filter(|p| !p.is_empty()) else {
        return ExplainrooStatus {
            path: None,
            state: ExplainrooState::NotConfigured,
            version: None,
            detail: None,
            node_requirement: None,
        };
    };
    let status = |state, version, detail: Option<&str>, node_requirement| ExplainrooStatus {
        path: Some(path.to_string()),
        state,
        version,
        detail: detail.map(str::to_string),
        node_requirement,
    };
    let dir = Path::new(path);
    if !std::fs::metadata(dir).map(|m| m.is_dir()).unwrap_or(false) {
        return status(
            ExplainrooState::FolderMissing,
            None,
            Some("folder not found"),
            None,
        );
    }
    if !std::fs::metadata(dir.join("bin/explainroo.js"))
        .map(|m| m.is_file())
        .unwrap_or(false)
    {
        return status(
            ExplainrooState::NotExplainroo,
            None,
            Some("bin/explainroo.js not found in this folder"),
            None,
        );
    }
    let pkg = dir.join("package.json");
    let parsed = std::fs::metadata(&pkg)
        .ok()
        .filter(|m| m.is_file() && m.len() <= MAX_PACKAGE_JSON_BYTES)
        .and_then(|_| std::fs::read_to_string(&pkg).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    match parsed {
        Some(v) if v.get("name").and_then(|n| n.as_str()) == Some("explainroo") => {
            let version = v
                .get("version")
                .and_then(|n| n.as_str())
                .map(str::to_string);
            let engines = v
                .pointer("/engines/node")
                .and_then(|n| n.as_str())
                .map(str::to_string);
            status(ExplainrooState::Found, version, None, engines)
        }
        Some(_) => status(
            ExplainrooState::NotExplainroo,
            None,
            Some("package.json does not belong to explainroo"),
            None,
        ),
        None => status(
            ExplainrooState::NotExplainroo,
            None,
            Some("package.json is missing or unreadable"),
            None,
        ),
    }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ToolState {
    Ready,
    Warning,
    Missing,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ToolSource {
    /// Chosen by the user in Studio (stored in settings).
    Configured,
    /// Found automatically and not yet confirmed.
    Detected,
    NotFound,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub path: String,
    pub version: Option<String>,
    pub label: String,
    pub meets_requirement: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub id: &'static str,
    pub label: &'static str,
    pub purpose: &'static str,
    pub required: bool,
    pub state: ToolState,
    pub source: ToolSource,
    pub path: Option<String>,
    pub version: Option<String>,
    pub detail: String,
    /// What to do about a problem, for this platform. Studio never runs it.
    pub remedy: Option<String>,
    /// Other copies found (Node only), so the user can pick one.
    pub candidates: Vec<Candidate>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExplainrooInfo {
    #[serde(flatten)]
    pub status: ExplainrooStatus,
    pub tested_version: &'static str,
    /// None when the version is unknown.
    pub version_matches: Option<bool>,
    pub suggestion: Option<String>,
    pub remedy: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentReport {
    pub explainroo: ExplainrooInfo,
    pub tools: Vec<ToolStatus>,
    pub platform: String,
    pub duration_ms: u64,
    pub ready_to_run: bool,
}

#[derive(Clone, Copy)]
enum Os {
    Linux,
    Mac,
    Windows,
}

fn os() -> Os {
    if cfg!(target_os = "macos") {
        Os::Mac
    } else if cfg!(windows) {
        Os::Windows
    } else {
        Os::Linux
    }
}

fn remedy(tool: &str) -> String {
    match (tool, os()) {
        ("node", Os::Linux | Os::Mac) => "Install Node.js 20.11 or newer, for example with nvm (https://github.com/nvm-sh/nvm): `nvm install 22`. Then choose it here or press Re-check.".into(),
        ("node", Os::Windows) => "Install Node.js 20.11 or newer from https://nodejs.org (LTS), then press Re-check.".into(),
        ("ffmpeg" | "ffprobe", Os::Linux) => "Install FFmpeg with your package manager, e.g. `sudo apt install ffmpeg` on Ubuntu (ffprobe is included).".into(),
        ("ffmpeg" | "ffprobe", Os::Mac) => "Install FFmpeg with Homebrew: `brew install ffmpeg` (ffprobe is included).".into(),
        ("ffmpeg" | "ffprobe", Os::Windows) => "Install FFmpeg, e.g. `winget install Gyan.FFmpeg`, then choose ffmpeg.exe here.".into(),
        ("chrome", _) => "Install Google Chrome or Chromium, or choose an existing browser executable here. Explainroo uses it to draw frames.".into(),
        ("vscode", _) => "Optional. Install Visual Studio Code to open projects from Studio.".into(),
        _ => String::new(),
    }
}

fn path_text(p: &Path) -> String {
    p.display().to_string()
}

fn origin_label(o: &Origin) -> String {
    match o {
        Origin::Configured => "chosen in Studio",
        Origin::NvmDefault => "nvm default",
        Origin::Nvm => "nvm",
        Origin::VersionManager => "version manager",
        Origin::Path => "on PATH",
        Origin::Common => "system",
    }
    .into()
}

fn node_status(configured: Option<&str>, min: Version, requirement: &str) -> ToolStatus {
    let candidates = locate::node_candidates(configured.map(Path::new));
    let chosen = locate::choose_node(&candidates, min);
    let list: Vec<Candidate> = candidates
        .iter()
        .map(|c| Candidate {
            path: path_text(&c.path),
            version: c.version.map(locate::version_text),
            label: origin_label(&c.origin),
            meets_requirement: c.version.is_some_and(|v| v >= min),
        })
        .collect();
    let base = |state,
                source,
                path: Option<String>,
                version: Option<String>,
                detail: String,
                remedy: Option<String>| ToolStatus {
        id: "node",
        label: "Node.js",
        purpose: "Runs Explainroo",
        required: true,
        state,
        source,
        path,
        version,
        detail,
        remedy,
        candidates: list.clone(),
    };
    match chosen {
        Some(i) => {
            let c = &candidates[i];
            let (source, detail) = if c.origin == Origin::Configured {
                (
                    ToolSource::Configured,
                    format!("Chosen in Studio. Meets Explainroo's requirement ({requirement})."),
                )
            } else {
                (
                    ToolSource::Detected,
                    format!(
                        "Detected ({}). Confirm it to use it for runs.",
                        origin_label(&c.origin)
                    ),
                )
            };
            base(
                ToolState::Ready,
                source,
                Some(path_text(&c.path)),
                c.version.map(locate::version_text),
                detail,
                None,
            )
        }
        None => match candidates.iter().find(|c| c.origin == Origin::Configured) {
            Some(c) => base(
                ToolState::Warning,
                ToolSource::Configured,
                Some(path_text(&c.path)),
                c.version.map(locate::version_text),
                match c.version {
                    None => "The Node chosen in Studio cannot be run (moved or removed?).".into(),
                    Some(v) => format!(
                        "The Node chosen in Studio is {}, but Explainroo needs {requirement}.",
                        locate::version_text(v)
                    ),
                },
                Some("Choose another Node below, or clear the choice to use detection.".into()),
            ),
            None if !candidates.is_empty() => base(
                ToolState::Warning,
                ToolSource::Detected,
                None,
                None,
                format!(
                    "Node was found, but no copy meets Explainroo's requirement ({requirement})."
                ),
                Some(remedy("node")),
            ),
            None => base(
                ToolState::Missing,
                ToolSource::NotFound,
                None,
                None,
                "Node.js was not found.".into(),
                Some(remedy("node")),
            ),
        },
    }
}

fn simple_tool(
    id: &'static str,
    label: &'static str,
    purpose: &'static str,
    configured: Option<&str>,
    detected: Option<(PathBuf, String)>,
    version_flag: &str,
) -> ToolStatus {
    let mk = |state, source, path: Option<String>, version, detail: String, remedy| ToolStatus {
        id,
        label,
        purpose,
        required: true,
        state,
        source,
        path,
        version,
        detail,
        remedy,
        candidates: vec![],
    };
    if let Some(c) = configured {
        let p = Path::new(c);
        if !probe::is_executable(p) {
            return mk(
                ToolState::Warning,
                ToolSource::Configured,
                Some(c.into()),
                None,
                format!("The {label} chosen in Studio is missing or not executable."),
                Some("Choose it again, or clear the choice to use detection.".into()),
            );
        }
        let v = locate::version_of(p, version_flag, Duration::from_secs(10))
            .map(|(v, _)| locate::version_text(v));
        return mk(
            ToolState::Ready,
            ToolSource::Configured,
            Some(c.into()),
            v,
            "Chosen in Studio.".into(),
            None,
        );
    }
    match detected {
        Some((p, how)) => {
            let v = locate::version_of(&p, version_flag, Duration::from_secs(10))
                .map(|(v, _)| locate::version_text(v));
            mk(
                ToolState::Ready,
                ToolSource::Detected,
                Some(path_text(&p)),
                v,
                format!("Detected ({how})."),
                None,
            )
        }
        None => mk(
            ToolState::Missing,
            ToolSource::NotFound,
            None,
            None,
            format!("{label} was not found."),
            Some(remedy(id)),
        ),
    }
}

/// Builds the full report from the stored settings. Takes about a second (version probes).
pub fn build_report(settings: &HashMap<String, String>) -> EnvironmentReport {
    let t0 = Instant::now();
    let get = |k: &str| {
        settings
            .get(k)
            .map(String::as_str)
            .filter(|v| !v.trim().is_empty())
    };
    let status = explainroo_status(get("explainroo_path"));
    let requirement = status
        .node_requirement
        .clone()
        .unwrap_or_else(|| ">=20.11".into());
    let min = locate::parse_min_requirement(&requirement).unwrap_or(locate::DEFAULT_NODE_MIN);

    let suggestion = (status.state != ExplainrooState::Found)
        .then(|| {
            locate::explainroo_suggestions()
                .into_iter()
                .map(|p| path_text(&p))
                .find(|p| {
                    explainroo_status(Some(p)).state == ExplainrooState::Found
                        && Some(p.as_str()) != status.path.as_deref()
                })
        })
        .flatten();
    let version_matches = status
        .version
        .as_deref()
        .map(|v| v == TESTED_EXPLAINROO_VERSION);
    let explainroo_remedy = match status.state {
        ExplainrooState::Found if version_matches == Some(false) => Some(format!(
            "Studio was tested with Explainroo {TESTED_EXPLAINROO_VERSION}. Other versions may change command output; Studio will ask you to confirm before running stages."
        )),
        ExplainrooState::Found => None,
        ExplainrooState::NotConfigured => Some("Choose the folder that contains Explainroo (it has bin/explainroo.js). Studio only reads it.".into()),
        _ => Some("Choose the Explainroo folder again (the one that contains bin/explainroo.js).".into()),
    };

    let node = node_status(get("node_path"), min, &requirement);
    let ffmpeg = simple_tool(
        "ffmpeg",
        "FFmpeg",
        "Encodes video and audio",
        get("ffmpeg_path"),
        locate::find_tool("ffmpeg").map(|p| (p, "on PATH or system".into())),
        "-version",
    );
    let ffprobe = simple_tool(
        "ffprobe",
        "ffprobe",
        "Reads video duration and resolution",
        get("ffprobe_path"),
        locate::find_tool("ffprobe").map(|p| (p, "on PATH or system".into())),
        "-version",
    );
    let chrome_found = locate::chrome_candidates()
        .into_iter()
        .find(|(p, _)| probe::is_executable(p))
        .map(|(p, how)| (p, how.to_string()));
    let chrome = simple_tool(
        "chrome",
        "Chrome / Chromium",
        "Draws frames for stills, sheets and renders",
        get("chrome_path"),
        chrome_found,
        "--version",
    );
    let vscode = match locate::vscode_candidates()
        .into_iter()
        .find(|p| probe::is_executable(p))
    {
        Some(p) => ToolStatus {
            id: "vscode",
            label: "Visual Studio Code",
            purpose: "Opens projects for editing (optional)",
            required: false,
            state: ToolState::Ready,
            source: ToolSource::Detected,
            path: Some(path_text(&p)),
            version: None,
            detail: "Detected.".into(),
            remedy: None,
            candidates: vec![],
        },
        None => ToolStatus {
            id: "vscode",
            label: "Visual Studio Code",
            purpose: "Opens projects for editing (optional)",
            required: false,
            state: ToolState::Missing,
            source: ToolSource::NotFound,
            path: None,
            version: None,
            detail: "Not found.".into(),
            remedy: Some(remedy("vscode")),
            candidates: vec![],
        },
    };
    let tools = vec![node, ffmpeg, ffprobe, chrome, vscode];
    let ready_to_run = status.state == ExplainrooState::Found
        && tools
            .iter()
            .filter(|t| t.required)
            .all(|t| t.state == ToolState::Ready);
    EnvironmentReport {
        explainroo: ExplainrooInfo {
            status,
            tested_version: TESTED_EXPLAINROO_VERSION,
            version_matches,
            suggestion,
            remedy: explainroo_remedy,
        },
        tools,
        platform: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        duration_ms: u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX),
        ready_to_run,
    }
}

/// Checks a path the user wants to use for a tool: absolute, an executable file, and for Node a
/// version that meets Explainroo's requirement.
pub fn validate_tool_path(tool: &str, path: &str, node_min: Version) -> Result<String, AppError> {
    if !TOOL_KEYS.iter().any(|(t, _)| *t == tool) {
        return Err(AppError::Invalid(format!("unknown tool: {tool}")));
    }
    let p = Path::new(path);
    if !p.is_absolute() {
        return Err(AppError::Invalid("the path must be absolute".into()));
    }
    let canon = dunce::canonicalize(p)
        .map_err(|e| AppError::Invalid(format!("cannot open {path}: {e}")))?;
    if !probe::is_executable(&canon) {
        return Err(AppError::Invalid(format!(
            "{path} is not an executable file"
        )));
    }
    if tool == "node" {
        match locate::version_of(&canon, "--version", Duration::from_secs(5)) {
            Some((v, _)) if v >= node_min => {}
            Some((v, _)) => {
                return Err(AppError::Invalid(format!(
                    "this Node is {}, but Explainroo needs {} or newer",
                    locate::version_text(v),
                    locate::version_text(node_min)
                )));
            }
            None => {
                return Err(AppError::Invalid(
                    "this file did not answer `--version` like Node does".into(),
                ));
            }
        }
    }
    // Keep the path the user picked (an nvm path stays readable), but it must resolve.
    Ok(path.to_string())
}

// ---------- doctor ----------

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DoctorCheck {
    pub name: String,
    #[serde(default)]
    pub state: Option<String>,
    pub ok: bool,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub info: bool,
}

#[derive(Deserialize)]
struct DoctorJson {
    ok: bool,
    #[serde(default)]
    checks: Vec<DoctorCheck>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReport {
    pub ok: bool,
    pub exit_code: Option<i32>,
    pub checks: Vec<DoctorCheck>,
    pub command: Vec<String>,
    pub duration_ms: u64,
    pub error: Option<String>,
}

/// Parses `doctor --json` stdout. Unrecognised output becomes an error, never a pass.
pub fn parse_doctor(stdout: &str) -> Result<(bool, Vec<DoctorCheck>), String> {
    // Some tools print notices before the JSON; parse from the first '{'.
    let start = stdout.find('{').ok_or("doctor printed no JSON")?;
    let parsed: DoctorJson = serde_json::from_str(stdout[start..].trim())
        .map_err(|e| format!("doctor output is not the expected JSON: {e}"))?;
    let checks = parsed
        .checks
        .into_iter()
        .map(|c| DoctorCheck {
            detail: c.detail.map(|d| redact(&d)),
            ..c
        })
        .collect();
    Ok((parsed.ok, checks))
}

/// The environment a process started by Studio gets: the chosen Node's folder first on PATH, then
/// standard system folders, then the inherited PATH (ARCHITECTURE 4.2). HOME is inherited.
pub fn child_path(node: &Path) -> OsString {
    let mut dirs: Vec<PathBuf> = node.parent().map(Path::to_path_buf).into_iter().collect();
    if !cfg!(windows) {
        dirs.extend(
            ["/usr/local/bin", "/usr/bin", "/bin"]
                .iter()
                .map(PathBuf::from),
        );
    }
    if let Some(p) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&p));
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// Runs `node <explainroo>/bin/explainroo.js doctor --json`. Read-only: `--fetch` (which downloads)
/// is never passed.
pub fn run_doctor(
    report: &EnvironmentReport,
    chrome_override: Option<&str>,
) -> Result<DoctorReport, AppError> {
    let root = match (
        &report.explainroo.status.state,
        &report.explainroo.status.path,
    ) {
        (ExplainrooState::Found, Some(p)) => PathBuf::from(p),
        _ => return Err(AppError::Invalid("Set the Explainroo folder first.".into())),
    };
    let node = report
        .tools
        .iter()
        .find(|t| t.id == "node" && t.state == ToolState::Ready)
        .and_then(|t| t.path.clone())
        .ok_or_else(|| AppError::Invalid("No suitable Node.js was found.".into()))?;
    let entry = root.join("bin/explainroo.js");
    let entry_text = path_text(&entry);
    let args = [entry_text.as_str(), "doctor", "--json"];
    let mut extra_env = crate::services::providers::studio_switches();
    if let Some(c) = chrome_override {
        extra_env.push(("EXPLAINROO_CHROME".to_string(), c.to_string()));
    }
    let t0 = Instant::now();
    let out = probe::run(&probe::Probe {
        program: Path::new(&node),
        args: &args,
        cwd: Some(&root),
        path_env: Some(child_path(Path::new(&node))),
        extra_env,
        timeout: DOCTOR_TIMEOUT,
    })
    .map_err(|e| AppError::Invalid(format!("could not start Node: {e}")))?;
    let mut command = vec![node.clone()];
    command.extend(args.iter().map(|s| s.to_string()));
    let duration_ms = u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX);
    if out.timed_out {
        return Ok(DoctorReport {
            ok: false,
            exit_code: None,
            checks: vec![],
            command,
            duration_ms,
            error: Some(format!(
                "doctor did not finish within {} s and was stopped",
                DOCTOR_TIMEOUT.as_secs()
            )),
        });
    }
    Ok(match parse_doctor(&out.stdout) {
        Ok((ok, checks)) => DoctorReport {
            ok,
            exit_code: out.code,
            checks,
            command,
            duration_ms,
            error: None,
        },
        Err(e) => {
            let tail: String = out
                .stderr
                .lines()
                .rev()
                .take(8)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n");
            DoctorReport {
                ok: false,
                exit_code: out.code,
                checks: vec![],
                command,
                duration_ms,
                error: Some(redact(&format!(
                    "{e}{}",
                    if tail.is_empty() {
                        String::new()
                    } else {
                        format!("\n{tail}")
                    }
                ))),
            }
        }
    })
}

/// Last report, so the dashboard does not re-probe on every visit. Re-check refreshes it.
/// Cloning shares the same cache.
#[derive(Default, Clone)]
pub struct EnvironmentCache {
    report: Arc<Mutex<Option<EnvironmentReport>>>,
}

impl EnvironmentCache {
    pub fn get_or_build(
        &self,
        settings: &HashMap<String, String>,
        refresh: bool,
    ) -> Result<EnvironmentReport, AppError> {
        if !refresh && let Some(r) = self.report.lock().map_err(|_| AppError::Lock)?.clone() {
            return Ok(r);
        }
        let report = build_report(settings);
        *self.report.lock().map_err(|_| AppError::Lock)? = Some(report.clone());
        Ok(report)
    }

    pub fn invalidate(&self) {
        if let Ok(mut r) = self.report.lock() {
            *r = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explainroo_detection_is_read_only_and_specific() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        assert_eq!(
            explainroo_status(Some("  ")).state,
            ExplainrooState::NotConfigured
        );
        assert_eq!(
            explainroo_status(Some(&root.join("nope").display().to_string())).state,
            ExplainrooState::FolderMissing
        );
        let p = root.display().to_string();
        assert_eq!(
            explainroo_status(Some(&p)).state,
            ExplainrooState::NotExplainroo
        );
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/explainroo.js"), "").unwrap();
        std::fs::write(root.join("package.json"), r#"{"name":"other"}"#).unwrap();
        assert_eq!(
            explainroo_status(Some(&p)).state,
            ExplainrooState::NotExplainroo
        );
        std::fs::write(
            root.join("package.json"),
            r#"{"name":"explainroo","version":"0.5.0","engines":{"node":">=20.11"}}"#,
        )
        .unwrap();
        let s = explainroo_status(Some(&p));
        assert_eq!(s.state, ExplainrooState::Found);
        assert_eq!(s.version.as_deref(), Some("0.5.0"));
        assert_eq!(s.node_requirement.as_deref(), Some(">=20.11"));
    }

    #[test]
    fn parses_real_doctor_output_and_rejects_garbage() {
        // Shape captured from `explainroo doctor --json` (0.5.0) on 2026-12-03.
        let real = r#"{"ok":true,"project":null,"languages":null,"setup":[{"language":"en","voice":"kokoro"}],"checks":[
            {"name":"node","state":"ready","ok":true,"detail":"v22.23.3"},
            {"name":"espeak-ng","state":"not needed","ok":true,"detail":"only needed for Kokoro voices in Spanish"},
            {"name":"keys file","ok":true,"info":true,"detail":"/home/u/.config/explainroo/.env; only needed for services"}]}"#;
        let (ok, checks) = parse_doctor(&format!("notice: something\n{real}")).unwrap();
        assert!(ok);
        assert_eq!(checks.len(), 3);
        assert_eq!(checks[1].state.as_deref(), Some("not needed"));
        assert!(checks[2].info && checks[2].state.is_none());
        assert!(parse_doctor("Error: boom").is_err());
        assert!(parse_doctor("{\"unexpected\": 1}").is_err());
    }

    #[test]
    fn doctor_details_are_redacted() {
        let (_, checks) = parse_doctor(r#"{"ok":false,"checks":[{"name":"keys","ok":false,"detail":"OPENROUTER_API_KEY=abcdef123456 found"}]}"#).unwrap();
        assert!(
            !checks[0]
                .detail
                .as_deref()
                .unwrap()
                .contains("abcdef123456")
        );
    }

    #[cfg(unix)]
    #[test]
    fn tool_paths_are_validated_before_they_are_stored() {
        assert!(validate_tool_path("ffmpeg", "relative/ffmpeg", locate::DEFAULT_NODE_MIN).is_err());
        assert!(validate_tool_path("ffmpeg", "/etc/hostname", locate::DEFAULT_NODE_MIN).is_err());
        assert!(validate_tool_path("ffmpeg", "/does/not/exist", locate::DEFAULT_NODE_MIN).is_err());
        assert!(validate_tool_path("rm", "/bin/sh", locate::DEFAULT_NODE_MIN).is_err());
        assert!(validate_tool_path("ffmpeg", "/bin/sh", locate::DEFAULT_NODE_MIN).is_ok());
        // /bin/sh does not answer --version like Node.
        assert!(validate_tool_path("node", "/bin/sh", locate::DEFAULT_NODE_MIN).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn child_path_puts_the_chosen_node_first() {
        let p = child_path(Path::new("/opt/node/bin/node"));
        let first = std::env::split_paths(&p).next().unwrap();
        assert_eq!(first, PathBuf::from("/opt/node/bin"));
    }

    #[test]
    fn report_on_this_machine_is_well_formed() {
        let r = build_report(&HashMap::new());
        assert_eq!(
            r.tools.iter().map(|t| t.id).collect::<Vec<_>>(),
            ["node", "ffmpeg", "ffprobe", "chrome", "vscode"]
        );
        assert_eq!(r.explainroo.status.state, ExplainrooState::NotConfigured);
        assert!(!r.ready_to_run, "not ready without an Explainroo folder");
        for t in r.tools.iter().filter(|t| t.state == ToolState::Missing) {
            assert!(t.remedy.is_some(), "{} needs a remedy", t.id);
        }
    }
}

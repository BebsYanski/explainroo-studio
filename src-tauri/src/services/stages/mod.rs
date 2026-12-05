//! Production stages as data (`resources/stages.json`), pinned to a tested Explainroo version.
//! Studio builds every Explainroo command from these templates; there is no other way to name
//! a command, and the only placeholder is `{project}`.

pub mod cost;
pub mod history;
pub mod preflight;
pub mod procscan;
pub mod verify;

use crate::db::AppError;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::LazyLock;

const DEFINITIONS: &str = include_str!("../../../resources/stages.json");
pub const PROJECT_PLACEHOLDER: &str = "{project}";
/// Tools a stage may require (ids from the environment report).
pub const KNOWN_TOOLS: &[&str] = &["node", "ffmpeg", "ffprobe", "chrome"];
/// Explainroo commands Studio may run. Anything else in the definitions is refused at startup,
/// so a paid or publishing command (image, clip, share, publish, connect) can never slip in.
pub const ALLOWED_COMMANDS: &[&str] = &["voice", "check", "sheet", "still", "render", "verify"];

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StageOption {
    pub id: String,
    pub flag: String,
    pub label: String,
    /// When set, choosing this option needs an explicit confirmation with this text.
    pub confirm: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Stage {
    pub id: String,
    pub label: String,
    pub description: String,
    pub args: Vec<String>,
    /// Output is read as JSON (no live progress: Explainroo silences its log under --json).
    pub json: bool,
    pub order: u32,
    pub in_batches: bool,
    /// The stage can synthesise missing narration (ARCHITECTURE F7), so with a paid voice it can spend money.
    pub may_buy_speech: bool,
    pub needs: Vec<String>,
    pub outputs: Vec<String>,
    pub verify: String,
    pub options: Vec<StageOption>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Definitions {
    pub explainroo_version: String,
    pub stages: Vec<Stage>,
}

const VERIFY_RULES: &[&str] = &[
    "estimate", "voice", "check", "sheet", "stills", "render", "verify",
];

fn validate(defs: &Definitions) -> Result<(), String> {
    let mut ids = std::collections::HashSet::new();
    for s in &defs.stages {
        if !ids.insert(&s.id) {
            return Err(format!("duplicate stage id {}", s.id));
        }
        let cmd = s.args.first().ok_or(format!("{}: no command", s.id))?;
        if !ALLOWED_COMMANDS.contains(&cmd.as_str()) {
            return Err(format!("{}: command {cmd} is not allowed", s.id));
        }
        if s.args
            .iter()
            .filter(|a| a.as_str() == PROJECT_PLACEHOLDER)
            .count()
            != 1
        {
            return Err(format!("{}: needs exactly one {PROJECT_PLACEHOLDER}", s.id));
        }
        for a in &s.args {
            if a.contains('{') && a != PROJECT_PLACEHOLDER {
                return Err(format!("{}: unknown placeholder in {a}", s.id));
            }
            if a.contains("--fetch") || a == "--yes" {
                return Err(format!("{}: {a} is never allowed", s.id));
            }
        }
        for n in &s.needs {
            if !KNOWN_TOOLS.contains(&n.as_str()) {
                return Err(format!("{}: unknown tool {n}", s.id));
            }
        }
        if !VERIFY_RULES.contains(&s.verify.as_str()) {
            return Err(format!("{}: unknown verification rule {}", s.id, s.verify));
        }
        for o in &s.options {
            if !o.flag.starts_with("--") || o.flag.contains(char::is_whitespace) {
                return Err(format!(
                    "{}: option flag {} must be one --token",
                    s.id, o.flag
                ));
            }
        }
    }
    Ok(())
}

static DEFS: LazyLock<Result<Definitions, String>> = LazyLock::new(|| {
    let defs: Definitions =
        serde_json::from_str(DEFINITIONS).map_err(|e| format!("stages.json: {e}"))?;
    validate(&defs)?;
    Ok(defs)
});

pub fn definitions() -> Result<&'static Definitions, AppError> {
    DEFS.as_ref()
        .map_err(|e| AppError::Invalid(format!("stage definitions are invalid: {e}")))
}

pub fn stage(id: &str) -> Result<&'static Stage, AppError> {
    definitions()?
        .stages
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| AppError::Invalid(format!("unknown stage: {id}")))
}

/// Explainroo arguments (after the entry script) for a stage, project folder and chosen options.
/// Unknown options are refused.
pub fn build_args(
    stage: &Stage,
    project_dir: &Path,
    options: &[String],
) -> Result<Vec<String>, AppError> {
    let dir = project_dir
        .to_str()
        .ok_or_else(|| AppError::Invalid("project path is not valid UTF-8".into()))?;
    let mut args: Vec<String> = stage
        .args
        .iter()
        .map(|a| {
            if a == PROJECT_PLACEHOLDER {
                dir.to_string()
            } else {
                a.clone()
            }
        })
        .collect();
    for o in options {
        let opt = stage
            .options
            .iter()
            .find(|x| &x.id == o)
            .ok_or_else(|| AppError::Invalid(format!("{} has no option {o}", stage.id)))?;
        args.push(opt.flag.clone());
    }
    Ok(args)
}

/// Scene ids from script.md: `## id` headings (same pattern as Explainroo's script.js), outside
/// fenced code blocks.
pub fn scene_ids(script: &str) -> Vec<String> {
    static H2: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^##\s+([^\s{]+)\s*(?:\{([^}]*)\})?\s*$").unwrap());
    let mut fenced = false;
    let mut ids = Vec::new();
    for line in script.lines() {
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if !fenced && let Some(c) = H2.captures(t) {
            ids.push(c[1].to_string());
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_definitions_are_valid_and_ordered() {
        let d = definitions().unwrap();
        assert_eq!(
            d.explainroo_version,
            crate::services::environment::TESTED_EXPLAINROO_VERSION
        );
        let ids: Vec<&str> = d.stages.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "estimate", "voice", "check", "sheet", "still", "render", "verify"
            ]
        );
        let mut orders: Vec<u32> = d.stages.iter().map(|s| s.order).collect();
        orders.dedup();
        assert_eq!(orders.len(), 7);
        assert!(!stage("estimate").unwrap().may_buy_speech);
        assert!(
            stage("render").unwrap().may_buy_speech,
            "render synthesises missing narration (F7)"
        );
    }

    #[test]
    fn validation_refuses_unsafe_definitions() {
        let base = definitions().unwrap().clone();
        let mut bad = base.clone();
        bad.stages[1].args = vec!["publish".into(), "{project}".into()];
        assert!(validate(&bad).unwrap_err().contains("not allowed"));
        let mut bad = base.clone();
        bad.stages[1].args.push("{home}".into());
        assert!(validate(&bad).is_err());
        let mut bad = base.clone();
        bad.stages[1].args.push("--fetch".into());
        assert!(validate(&bad).is_err());
        let mut bad = base.clone();
        bad.stages[1].args.retain(|a| a != "{project}");
        assert!(validate(&bad).is_err());
        let mut bad = base;
        bad.stages[5].options[0].flag = "--draft --force".into();
        assert!(validate(&bad).is_err());
    }

    #[test]
    fn builds_argv_with_the_project_and_known_options_only() {
        let render = stage("render").unwrap();
        let args = build_args(render, Path::new("/v/my project"), &["draft".into()]).unwrap();
        assert_eq!(args, ["render", "/v/my project", "--draft"]);
        assert!(build_args(render, Path::new("/v/p"), &["force".into()]).is_err());
        let est = build_args(stage("estimate").unwrap(), Path::new("/v/p"), &[]).unwrap();
        assert_eq!(est, ["voice", "/v/p", "--estimate", "--json"]);
    }

    #[test]
    fn reads_scene_ids_like_explainroo() {
        let script = "# Title\n\n## intro\ntext\n## variables {hold=1}\n```md\n## not-a-scene\n```\n##  shadowing  \n### sub\n## two words\n";
        assert_eq!(scene_ids(script), ["intro", "variables", "shadowing"]);
    }
}

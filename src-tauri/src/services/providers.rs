//! Explainroo's provider catalogue and the free key checks (Phase F.1, PHASE_F_DESIGN 12).
//!
//! - The catalogue comes from `explainroo services --json`, run offline (`EXPLAINROO_OFFLINE=1`,
//!   so the public clip price list is not fetched) from an empty Studio-owned folder with
//!   inherited credentials scrubbed. Its `connected` flags then say whether Explainroo has a key of
//!   its own (its settings file or source checkout); Studio never reads those files.
//! - A key check runs one allow-listed free command with exactly one key, an empty
//!   `EXPLAINROO_CONFIG` and an empty working folder (levers A, B and C): no `.env` file is
//!   consulted for the key, and nothing it prints keeps the key.
//! - Parsing is tolerant: unknown fields are ignored, entries without an id or step are skipped
//!   and counted, and a missing or failing command is reported, never guessed around.

use crate::services::credentials::Secret;
use crate::services::environment::probe::{self, Probe};
use crate::services::runner::output;
use serde::Serialize;
use serde_json::Value;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Services whose keys Studio may check and keep in F.1, each with a command verified free in
/// Explainroo 0.5.0's connector code: both only list voices (`GET /v2/voices` for ElevenLabs,
/// `GET /voices` for Cartesia), which costs nothing and buys nothing.
pub const FREE_CHECKS: &[FreeCheck] = &[
    FreeCheck {
        provider: "elevenlabs",
        env: "ELEVENLABS_API_KEY",
        args: &["voices", "--provider", "elevenlabs", "--json"],
    },
    FreeCheck {
        provider: "cartesia",
        env: "CARTESIA_API_KEY",
        args: &["voices", "--provider", "cartesia", "--json"],
    },
];

#[derive(Debug)]
pub struct FreeCheck {
    pub provider: &'static str,
    pub env: &'static str,
    pub args: &'static [&'static str],
}

pub fn free_check(provider: &str) -> Option<&'static FreeCheck> {
    FREE_CHECKS.iter().find(|c| c.provider == provider)
}

/// How to start Explainroo.
#[derive(Clone, Debug)]
pub struct Explainroo {
    pub node: PathBuf,
    pub entry: PathBuf,
    pub path_env: OsString,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StepInfo {
    pub id: String,
    pub name: String,
    pub what: String,
}

/// One service under one step (OpenRouter appears under images and clips with its own words).
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServiceUse {
    pub step: String,
    pub cost: Option<String>,
    pub data_leaves: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    pub id: String,
    pub name: String,
    pub about: Option<String>,
    pub free: bool,
    /// `available`, `coming`, or whatever a newer Explainroo says.
    pub status: String,
    pub uses: Vec<ServiceUse>,
    /// Variables the service needs (empty for free services).
    pub env: Vec<String>,
    /// `oauth` for services that sign in through the browser.
    pub login: Option<String>,
    pub url: Option<String>,
    /// Whether Explainroo finds a key of its own (settings file or source checkout). `None` when
    /// the service needs no key or the field is missing.
    pub explainroo_has_key: Option<bool>,
    /// Studio can check and keep this key in F.1 (a verified free check exists and Explainroo
    /// names the same single variable).
    pub storable: bool,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Catalogue {
    pub steps: Vec<StepInfo>,
    pub services: Vec<Service>,
    /// Entries that could not be read (no id or step).
    pub skipped: usize,
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

/// Parses `services --json`. Errors only when the document as a whole is unusable.
pub fn parse_catalogue(stdout: &str) -> Result<Catalogue, String> {
    let start = stdout
        .find('{')
        .ok_or("Explainroo printed no service list.")?;
    let v: Value = serde_json::from_str(stdout[start..].trim())
        .map_err(|_| "Explainroo's service list could not be read.".to_string())?;
    let entries = v
        .get("services")
        .and_then(Value::as_array)
        .ok_or("Explainroo's service list has no services.")?;
    let steps = v
        .get("steps")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    Some(StepInfo {
                        id: text(s, "id")?,
                        name: text(s, "name").unwrap_or_else(|| text(s, "id").unwrap_or_default()),
                        what: text(s, "what").unwrap_or_default(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut out = Catalogue {
        steps,
        ..Default::default()
    };
    for e in entries {
        let Some(id) = text(e, "id") else {
            out.skipped += 1;
            continue;
        };
        let step_list: Vec<String> = match e.get("step") {
            Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect(),
            _ => vec![],
        };
        if step_list.is_empty() {
            out.skipped += 1;
            continue;
        }
        let setup = e.get("setup");
        let env: Vec<String> = setup
            .and_then(|s| s.get("env"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .filter(|n| crate::services::credentials::valid_env_name(n))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let login = setup.and_then(|s| text(s, "login"));
        let uses: Vec<ServiceUse> = step_list
            .iter()
            .map(|step| {
                let per = e.get("per_step").and_then(|p| p.get(step));
                ServiceUse {
                    step: step.clone(),
                    cost: per
                        .and_then(|p| text(p, "cost"))
                        .or_else(|| text(e, "cost")),
                    data_leaves: per
                        .and_then(|p| text(p, "data_leaves"))
                        .or_else(|| text(e, "data_leaves")),
                }
            })
            .collect();
        let has_key = e.get("connected").and_then(Value::as_bool);

        // `services` lists a multi-step service once per step: merge by id.
        if let Some(existing) = out.services.iter_mut().find(|s| s.id == id) {
            for u in uses {
                if !existing.uses.iter().any(|x| x.step == u.step) {
                    existing.uses.push(u);
                }
            }
            existing.explainroo_has_key = existing.explainroo_has_key.or(has_key);
            continue;
        }
        let storable =
            login.is_none() && free_check(&id).is_some_and(|c| env.len() == 1 && env[0] == c.env);
        out.services.push(Service {
            name: text(e, "name").unwrap_or_else(|| id.clone()),
            about: text(e, "about"),
            free: e.get("free").and_then(Value::as_bool).unwrap_or(false),
            status: text(e, "status").unwrap_or_else(|| "available".into()),
            uses,
            env,
            login,
            url: setup.and_then(|s| text(s, "url")),
            explainroo_has_key: has_key,
            storable,
            id,
        });
    }
    Ok(out)
}

/// Studio-owned empty folders for one isolated run, removed afterwards.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(base: &Path) -> Result<Self, String> {
        let token = crate::services::media_server::token()?;
        let root = base.join(format!("run-{token}"));
        for d in ["config", "work"] {
            std::fs::create_dir_all(root.join(d))
                .map_err(|e| format!("could not prepare an isolated folder: {e}"))?;
        }
        Ok(Scratch { root })
    }
    fn config(&self) -> PathBuf {
        self.root.join("config")
    }
    fn work(&self) -> PathBuf {
        self.root.join("work")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Why the catalogue could not be loaded.
pub fn load_catalogue(er: &Explainroo, isolation: &Path) -> Result<Catalogue, String> {
    let scratch = Scratch::new(isolation)?;
    let entry = er.entry.to_str().ok_or("bad Explainroo path")?;
    let out = probe::run(&Probe {
        program: &er.node,
        args: &[entry, "services", "--json"],
        cwd: Some(&scratch.work()),
        path_env: Some(er.path_env.clone()),
        extra_env: vec![("EXPLAINROO_OFFLINE".into(), "1".into())],
        timeout: Duration::from_secs(30),
    })
    .map_err(|e| format!("Explainroo could not be started ({e}). Check Settings › Diagnostics."))?;
    if out.timed_out {
        return Err("Explainroo did not list its services within 30 seconds.".into());
    }
    if out.code != Some(0) {
        let why = error_text(&out.stdout, &out.stderr);
        return Err(format!(
            "This Explainroo version did not list its services{}. Studio needs Explainroo 0.5 or later for provider keys.",
            if why.is_empty() {
                String::new()
            } else {
                format!(" ({why})")
            }
        ));
    }
    parse_catalogue(&out.stdout)
}

/// The result of a free key check.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "outcome", rename_all = "camelCase")]
pub enum CheckOutcome {
    /// The provider accepted the key (the voice list came back).
    Accepted { voices: usize },
    /// The provider said no: the key is wrong or lacks permission. Nothing to retry.
    Refused { message: String },
    /// No answer (offline, DNS, timeout): the key could not be judged.
    Unreachable { message: String },
    /// Anything else (an Explainroo error, unreadable output).
    Failed { message: String },
}

/// The error text Explainroo printed (JSON `error`, else the last stderr line), redacted and
/// shortened. The key was already removed exactly by the probe.
fn error_text(stdout: &str, stderr: &str) -> String {
    let from_json = stdout
        .find('{')
        .and_then(|i| serde_json::from_str::<Value>(stdout[i..].trim()).ok())
        .and_then(|v| text(&v, "error"));
    let raw = from_json.unwrap_or_else(|| {
        stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .to_string()
    });
    let clean = output::redact(raw.trim());
    if clean.chars().count() > 300 {
        clean.chars().take(300).collect::<String>() + "…"
    } else {
        clean
    }
}

/// Classifies a finished check from what Explainroo printed.
pub fn classify(code: Option<i32>, timed_out: bool, stdout: &str, stderr: &str) -> CheckOutcome {
    if timed_out {
        return CheckOutcome::Unreachable {
            message: "The provider did not answer within the time limit.".into(),
        };
    }
    if code == Some(0)
        && let Some(i) = stdout.find('{')
        && let Ok(v) = serde_json::from_str::<Value>(stdout[i..].trim())
        && let Some(list) = v.get("voices").and_then(Value::as_array)
    {
        return CheckOutcome::Accepted { voices: list.len() };
    }
    let message = error_text(stdout, stderr);
    let lower = message.to_ascii_lowercase();
    if lower.contains("rejected") || lower.contains("unauthorized") || lower.contains("http 401") {
        CheckOutcome::Refused { message }
    } else if lower.contains("did not answer") || lower.contains("connection") {
        CheckOutcome::Unreachable { message }
    } else {
        CheckOutcome::Failed {
            message: if message.is_empty() {
                "Explainroo ended without a voice list or an explanation.".into()
            } else {
                message
            },
        }
    }
}

/// Runs the allow-listed free check for `provider` with exactly this key, isolated from every
/// `.env` file (empty settings folder, empty working folder, inherited credentials scrubbed).
pub fn check_key(
    er: &Explainroo,
    isolation: &Path,
    provider: &str,
    key: &Secret,
) -> Result<CheckOutcome, String> {
    let check = free_check(provider).ok_or("Studio has no free check for this service.")?;
    let scratch = Scratch::new(isolation)?;
    let entry = er.entry.to_str().ok_or("bad Explainroo path")?.to_string();
    let mut args: Vec<&str> = vec![&entry];
    args.extend_from_slice(check.args);
    let config = scratch.config().display().to_string();
    let out = probe::run_with_secrets(
        &Probe {
            program: &er.node,
            args: &args,
            cwd: Some(&scratch.work()),
            path_env: Some(er.path_env.clone()),
            extra_env: vec![("EXPLAINROO_CONFIG".into(), config)],
            timeout: Duration::from_secs(60),
        },
        &[(check.env, key)],
    )
    .map_err(|e| format!("Explainroo could not be started ({e}). Check Settings › Diagnostics."))?;
    Ok(classify(out.code, out.timed_out, &out.stdout, &out.stderr))
}

#[cfg(test)]
mod tests;

//! `explainroo history <project> --json`: read-only (verified in history.js and cli.js: the report
//! path calls no writer and no prepare()). Used for spend now and for render verification later.

use crate::services::environment::probe::{self, Probe};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Spend {
    /// Money Explainroo recorded as spent, in USD.
    pub usd: f64,
    pub attempts: u64,
    /// Paid attempts whose price Explainroo does not know.
    pub unknown_price: u64,
    /// Unfinished attempts that may have cost money.
    pub may_have_cost_usd: f64,
    /// Paid jobs that are still open (could be continued or bought again).
    pub open_jobs: u64,
    /// Renders recorded in history.
    pub versions: u64,
    /// Characters bought per provider (per-character voices such as ElevenLabs), sorted by name.
    pub characters: Vec<(String, u64)>,
}

/// Parses `history --json`. Missing numbers are an error, never a zero.
pub fn parse_spend(v: &Value) -> Result<Spend, String> {
    let s = v.get("spend").ok_or("history has no spend block")?;
    let num = |k: &str| {
        s.get(k)
            .and_then(|x| x.as_f64())
            .ok_or(format!("history spend has no {k}"))
    };
    let int = |k: &str| {
        s.get(k)
            .and_then(|x| x.as_u64())
            .ok_or(format!("history spend has no {k}"))
    };
    Ok(Spend {
        usd: num("usd")?,
        attempts: int("attempts")?,
        unknown_price: int("unknown_price")?,
        may_have_cost_usd: num("may_have_cost_usd")?,
        open_jobs: v
            .get("open")
            .and_then(|o| o.as_array())
            .map(|a| a.len() as u64)
            .unwrap_or(0),
        characters: {
            let mut c: Vec<(String, u64)> = s
                .get("characters")
                .and_then(|c| c.as_object())
                .map(|o| {
                    o.iter()
                        .filter_map(|(k, n)| Some((k.clone(), n.as_u64()?)))
                        .collect()
                })
                .unwrap_or_default();
            c.sort();
            c
        },
        versions: v
            .get("versions")
            .and_then(|o| o.as_array())
            .map(|a| a.len() as u64)
            .unwrap_or(0),
    })
}

pub fn run(
    node: &Path,
    entry: &Path,
    project: &Path,
    path_env: std::ffi::OsString,
) -> Result<Value, String> {
    let (entry_s, project_s) = (
        entry.to_str().ok_or("bad path")?,
        project.to_str().ok_or("bad path")?,
    );
    let out = probe::run(&Probe {
        program: node,
        args: &[entry_s, "history", project_s, "--json"],
        cwd: Some(project),
        path_env: Some(path_env),
        extra_env: crate::services::providers::studio_switches(),
        timeout: Duration::from_secs(60),
    })
    .map_err(|e| format!("could not run explainroo history: {e}"))?;
    if out.timed_out {
        return Err("explainroo history did not finish".into());
    }
    let start = out
        .stdout
        .find('{')
        .ok_or("explainroo history printed no JSON")?;
    let v: Value = serde_json::from_str(out.stdout[start..].trim())
        .map_err(|e| format!("history output is not JSON: {e}"))?;
    if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
        return Err(crate::services::runner::output::redact(e));
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_spend_and_refuses_incomplete_output() {
        let v = json!({"open": [{"id": "a"}], "spend": {"usd": 1.25, "attempts": 3, "unknown_price": 1, "may_have_cost_usd": 0.1, "characters": {"elevenlabs": 42, "cartesia": 7}}, "versions": [{}, {}], "jobs": []});
        let s = parse_spend(&v).unwrap();
        assert_eq!(
            (s.usd, s.attempts, s.unknown_price, s.open_jobs, s.versions),
            (1.25, 3, 1, 1, 2)
        );
        assert_eq!(
            s.characters,
            [("cartesia".to_string(), 7), ("elevenlabs".to_string(), 42)]
        );
        assert!(parse_spend(&json!({"spend": {"usd": 0}})).is_err());
        assert!(parse_spend(&json!({})).is_err());
    }
}

//! Keys for stage runs (Phase F.2, PHASE_F_DESIGN 12.1 and 12.4).
//!
//! - Every stage run gets `EXPLAINROO_ENV_FILES=0` when the installed Explainroo supports it, so no
//!   project, source-checkout or settings `.env` can supply a credential to a Studio run.
//! - A stored key is passed only to a run whose cost assessment names its provider, and only when
//!   that isolation is proven; otherwise preflight blocks the run and says why. The existing cost
//!   gate and per-run confirmation still apply on top.
//! - F.2 passes ElevenLabs only. Other paid providers are blocked in Studio (terminal still works).

use super::vault::Vault;
use crate::services::providers::{self, Explainroo};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// Providers whose stored key Studio passes to stage runs, with their variable.
pub const STAGE_PROVIDERS: &[(&str, &str)] = &[("elevenlabs", "ELEVENLABS_API_KEY")];

pub fn stage_env(provider: &str) -> Option<&'static str> {
    STAGE_PROVIDERS
        .iter()
        .find(|(p, _)| *p == provider)
        .map(|(_, e)| *e)
}

/// What preflight needs to know (no secret).
#[derive(Serialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct KeyPlan {
    /// `Some(true)` when Explainroo honours EXPLAINROO_ENV_FILES=0; `None` when it could not be
    /// determined (Explainroo missing or the check failed), which counts as unsupported.
    pub isolation: Option<bool>,
    /// `Some(true)` when Explainroo sends each ElevenLabs request once
    /// (EXPLAINROO_ELEVENLABS_RETRIES=0); `None` when unknown, which counts as unsupported.
    pub no_retry: Option<bool>,
    /// Providers (of STAGE_PROVIDERS) with a key in the key store.
    pub keys: Vec<String>,
    /// Why the key store could not be read, if it could not.
    pub store_error: Option<String>,
}

type SupportKey = (PathBuf, Option<SystemTime>);

pub struct StageKeys {
    pub vault: Arc<Vault>,
    pub isolation_dir: PathBuf,
    support: Mutex<Option<(SupportKey, (bool, bool))>>,
}

impl StageKeys {
    pub fn new(vault: Arc<Vault>, isolation_dir: PathBuf) -> Self {
        StageKeys {
            vault,
            isolation_dir,
            support: Mutex::new(None),
        }
    }

    /// (isolation, no-retry) support, proven by behaviour. Cached per Explainroo entry and the
    /// modification times of `src/env.js` and `src/connectors/elevenlabs.js`, so an update of
    /// Explainroo is checked again. A failed check is not cached and counts as unsupported.
    pub fn support(&self, er: &Explainroo) -> (Option<bool>, Option<bool>) {
        let root = er.entry.parent().and_then(|b| b.parent());
        let mtime = |rel: &str| {
            root.map(|r| r.join(rel))
                .and_then(|p| std::fs::metadata(p).ok())
                .and_then(|m| m.modified().ok())
        };
        let newest = mtime("src/env.js").max(mtime("src/connectors/elevenlabs.js"));
        let key = (er.entry.clone(), newest);
        if let Ok(guard) = self.support.lock()
            && let Some((k, (iso, retry))) = guard.as_ref()
            && *k == key
        {
            return (Some(*iso), Some(*retry));
        }
        let iso = providers::probe_isolation(er, &self.isolation_dir).ok();
        let retry = providers::probe_no_retry(er, &self.isolation_dir).ok();
        if let (Some(i), Some(r)) = (iso, retry)
            && let Ok(mut guard) = self.support.lock()
        {
            *guard = Some((key, (i, r)));
        }
        (iso, retry)
    }

    pub fn plan(&self, er: Option<&Explainroo>) -> KeyPlan {
        let (isolation, no_retry) = er.map(|er| self.support(er)).unwrap_or((None, None));
        let mut keys = Vec::new();
        let mut store_error = None;
        for (provider, env) in STAGE_PROVIDERS {
            match self.vault.exists(env) {
                Ok(true) => keys.push(provider.to_string()),
                Ok(false) => {}
                Err(e) => store_error = Some(e),
            }
        }
        KeyPlan {
            isolation,
            no_retry,
            keys,
            store_error,
        }
    }
}

//! Cost gate (ARCHITECTURE 4.6, owner decision Q4): paid voices are blocked unless the owner opts
//! in, and with the opt-in every stage that can buy speech needs an explicit confirmation.

use crate::services::projects::detail::PAID_PROVIDERS;
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum VoiceCost {
    Free,
    Paid,
    /// Settings Studio does not recognise: treated like paid, to be safe.
    Unknown,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CostAssessment {
    pub voice: VoiceCost,
    /// Providers found in video.json (default voice and per-language voices).
    pub providers: Vec<String>,
    /// This stage could spend money on this project.
    pub may_spend: bool,
    pub explanation: String,
}

fn classify(v: &Value, providers: &mut Vec<String>) -> VoiceCost {
    match v {
        Value::String(_) => VoiceCost::Free,
        Value::Object(o) => match o
            .get("provider")
            .and_then(|p| p.as_str())
            .map(str::to_ascii_lowercase)
        {
            Some(p) if PAID_PROVIDERS.contains(&p.as_str()) => {
                if !providers.contains(&p) {
                    providers.push(p);
                }
                VoiceCost::Paid
            }
            Some(p) if p == "recording" || p == "kokoro" => VoiceCost::Free,
            Some(p) => {
                if !providers.contains(&p) {
                    providers.push(p);
                }
                VoiceCost::Unknown
            }
            None => VoiceCost::Unknown,
        },
        _ => VoiceCost::Unknown,
    }
}

/// Assesses video.json for a stage. A missing or unreadable video.json is `Unknown`.
pub fn assess(video: Option<&Value>, stage_may_buy_speech: bool) -> CostAssessment {
    let mut providers = Vec::new();
    let voice = match video {
        None => VoiceCost::Unknown,
        Some(root) => {
            let mut voices: Vec<&Value> = root.get("voice").into_iter().collect();
            if let Some(langs) = root.get("languages").and_then(|l| l.as_object()) {
                voices.extend(langs.values().filter_map(|l| l.get("voice")));
            }
            let mut result = VoiceCost::Free;
            for v in voices {
                match classify(v, &mut providers) {
                    VoiceCost::Paid => result = VoiceCost::Paid,
                    VoiceCost::Unknown if result == VoiceCost::Free => result = VoiceCost::Unknown,
                    _ => {}
                }
            }
            result
        }
    };
    let may_spend = stage_may_buy_speech && voice != VoiceCost::Free;
    let explanation = match (&voice, stage_may_buy_speech) {
        (VoiceCost::Free, _) => {
            "The voice is free (Kokoro or a recording). Nothing in this stage costs money.".into()
        }
        (_, false) => "This stage never synthesises speech, so it costs nothing.".into(),
        (VoiceCost::Paid, true) => format!(
            "This project uses a paid voice ({}). This stage makes any missing narration first, which can buy speech.",
            providers.join(", ")
        ),
        (VoiceCost::Unknown, true) => {
            "Studio cannot tell whether this project's voice is free, so it treats it as paid."
                .into()
        }
    };
    CostAssessment {
        voice,
        providers,
        may_spend,
        explanation,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn free_voices_never_spend() {
        let a = assess(Some(&json!({"voice": "af_heart"})), true);
        assert_eq!((a.voice, a.may_spend), (VoiceCost::Free, false));
        assert!(!assess(Some(&json!({"voice": {"provider": "recording"}})), true).may_spend);
        assert!(
            !assess(Some(&json!({})), true).may_spend,
            "default voice is Kokoro (free)"
        );
    }

    #[test]
    fn paid_voices_spend_only_in_stages_that_synthesise() {
        let v = json!({"voice": "af_heart", "languages": {"de": {"voice": {"provider": "ElevenLabs", "id": "x"}}}});
        let a = assess(Some(&v), true);
        assert_eq!((a.voice, a.may_spend), (VoiceCost::Paid, true));
        assert_eq!(a.providers, ["elevenlabs"]);
        assert!(!assess(Some(&v), false).may_spend);
    }

    #[test]
    fn unknown_or_unreadable_settings_count_as_possibly_paid() {
        assert_eq!(
            assess(Some(&json!({"voice": {"provider": "newvendor"}})), true).voice,
            VoiceCost::Unknown
        );
        assert!(assess(Some(&json!({"voice": 3})), true).may_spend);
        assert!(assess(None, true).may_spend);
    }
}

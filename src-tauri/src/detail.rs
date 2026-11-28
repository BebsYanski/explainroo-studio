//! Read-only inspection of a registered project folder. Never writes anything.
//! Only existence checks plus a size-capped read of video.json; no other file is opened.

use serde::Serialize;
use serde_json::Value;
use std::{fs, path::Path};

const MAX_VIDEO_JSON_BYTES: u64 = 1024 * 1024;
const PAID_PROVIDERS: &[&str] = &["elevenlabs", "cartesia"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileCheck {
    pub name: String,
    pub expected: String,
    pub present: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PaidVoice {
    No,
    Yes,
    Unknown,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoSummary {
    pub title: Option<String>,
    pub size: Option<String>,
    pub language: Option<String>,
    pub voice: Option<String>,
    pub theme: Option<String>,
    pub paid_voice: PaidVoice,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub available: bool,
    pub files: Vec<FileCheck>,
    pub video: Option<VideoSummary>,
    pub video_error: Option<String>,
}

/// A project is available if its folder exists (not through a symlink) and holds a regular video.json.
pub fn is_available(path: &Path) -> bool {
    let dir_ok = fs::symlink_metadata(path).map(|m| m.is_dir()).unwrap_or(false);
    dir_ok
        && fs::symlink_metadata(path.join("video.json"))
            .map(|m| m.is_file())
            .unwrap_or(false)
}

fn check(path: &Path, name: &str, expect_dir: bool) -> FileCheck {
    let present = fs::symlink_metadata(path.join(name))
        .map(|m| if expect_dir { m.is_dir() } else { m.is_file() })
        .unwrap_or(false);
    FileCheck {
        name: name.to_string(),
        expected: (if expect_dir { "folder" } else { "file" }).to_string(),
        present,
    }
}

pub fn read_detail(path: &Path) -> Detail {
    let available = is_available(path);
    let files = [
        ("video.json", false),
        ("script.md", false),
        ("scenes.js", false),
        ("post.json", false),
        ("assets", true),
        ("build", true),
        ("out", true),
        ("history", true),
    ]
    .into_iter()
    .map(|(name, is_dir)| check(path, name, is_dir))
    .collect();
    let (video, video_error) = if available {
        read_video(&path.join("video.json"))
    } else {
        (None, None)
    };
    Detail {
        available,
        files,
        video,
        video_error,
    }
}

fn read_video(video_json: &Path) -> (Option<VideoSummary>, Option<String>) {
    let len = match fs::symlink_metadata(video_json) {
        Ok(m) => m.len(),
        Err(e) => return (None, Some(format!("cannot read video.json: {e}"))),
    };
    if len > MAX_VIDEO_JSON_BYTES {
        return (None, Some("video.json is larger than 1 MiB".to_string()));
    }
    let text = match fs::read_to_string(video_json) {
        Ok(t) => t,
        Err(e) => return (None, Some(format!("cannot read video.json: {e}"))),
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(v) => (Some(summarize(&v)), None),
        Err(e) => (None, Some(format!("video.json is not valid JSON: {e}"))),
    }
}

fn text_of(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn voice_label(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Object(o) => match o.get("provider").and_then(|p| p.as_str()) {
            Some(p) => Some(format!("{p} (provider)")),
            None => Some("custom voice settings".to_string()),
        },
        _ => None,
    }
}

fn voice_class(v: &Value) -> PaidVoice {
    match v {
        Value::String(_) => PaidVoice::No,
        Value::Object(o) => match o.get("provider").and_then(|p| p.as_str()) {
            Some(p) => {
                let lower = p.to_ascii_lowercase();
                if PAID_PROVIDERS.contains(&lower.as_str()) {
                    PaidVoice::Yes
                } else if lower == "recording" {
                    PaidVoice::No
                } else {
                    PaidVoice::Unknown
                }
            }
            None => PaidVoice::Unknown,
        },
        _ => PaidVoice::Unknown,
    }
}

/// Best-effort reading of the voice settings, including per-language overrides.
/// It is a hint only; the real cost check is `voice --estimate` before any run.
fn paid_voice(root: &Value) -> PaidVoice {
    let mut voices: Vec<&Value> = Vec::new();
    if let Some(v) = root.get("voice") {
        voices.push(v);
    }
    if let Some(langs) = root.get("languages").and_then(|l| l.as_object()) {
        for lang in langs.values() {
            if let Some(v) = lang.get("voice") {
                voices.push(v);
            }
        }
    }
    let mut result = PaidVoice::No;
    for v in voices {
        match voice_class(v) {
            PaidVoice::Yes => return PaidVoice::Yes,
            PaidVoice::Unknown => result = PaidVoice::Unknown,
            PaidVoice::No => {}
        }
    }
    result
}

fn summarize(root: &Value) -> VideoSummary {
    VideoSummary {
        title: text_of(root.get("title")),
        size: text_of(root.get("size")),
        language: text_of(root.get("language")),
        voice: root.get("voice").and_then(voice_label),
        theme: text_of(root.get("theme")),
        paid_voice: paid_voice(root),
    }
}

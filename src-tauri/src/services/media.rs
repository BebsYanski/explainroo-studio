//! Media facts for verification: SHA-256 of a file and ffprobe metadata. Read-only.

use crate::services::environment::probe::{self, Probe};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use std::time::Duration;

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub duration_seconds: f64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
}

/// Parses `ffprobe -print_format json -show_format -show_streams` output.
pub fn parse_ffprobe(json: &str) -> Option<MediaInfo> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let duration_seconds = v
        .pointer("/format/duration")?
        .as_str()?
        .parse::<f64>()
        .ok()?;
    let streams = v.get("streams")?.as_array()?;
    let video = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(|t| t.as_str()) == Some("video"));
    let audio = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(|t| t.as_str()) == Some("audio"));
    let num = |s: Option<&serde_json::Value>, k: &str| {
        s.and_then(|s| s.get(k))
            .and_then(|x| x.as_u64())
            .and_then(|x| u32::try_from(x).ok())
    };
    let name = |s: Option<&serde_json::Value>| {
        s.and_then(|s| s.get("codec_name"))
            .and_then(|x| x.as_str())
            .map(str::to_string)
    };
    Some(MediaInfo {
        duration_seconds,
        width: num(video, "width"),
        height: num(video, "height"),
        video_codec: name(video),
        audio_codec: name(audio),
    })
}

pub fn ffprobe(ffprobe: &Path, file: &Path) -> Result<MediaInfo, String> {
    let out = ffprobe_json(ffprobe, file)?;
    parse_ffprobe(&out.stdout).ok_or_else(|| unreadable(&out.stderr))
}

/// Facts for any audio or video file (the asset browser). Duration may be unknown (still images
/// in a container, some streams); `format` is ffprobe's long format name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnyMediaInfo {
    pub duration_seconds: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
}

pub fn parse_ffprobe_any(json: &str) -> Option<(AnyMediaInfo, Option<String>)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let streams = v.get("streams")?.as_array()?;
    if streams.is_empty() {
        return None;
    }
    // Cover art in audio files is a "video" stream with attached_pic; it is not a video.
    let video = streams.iter().find(|s| {
        s.get("codec_type").and_then(|t| t.as_str()) == Some("video")
            && s.pointer("/disposition/attached_pic")
                .and_then(|x| x.as_u64())
                != Some(1)
    });
    let audio = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(|t| t.as_str()) == Some("audio"));
    let num = |s: Option<&serde_json::Value>, k: &str| {
        s.and_then(|s| s.get(k))
            .and_then(|x| x.as_u64())
            .and_then(|x| u32::try_from(x).ok())
    };
    let name = |s: Option<&serde_json::Value>| {
        s.and_then(|s| s.get("codec_name"))
            .and_then(|x| x.as_str())
            .map(str::to_string)
    };
    let info = AnyMediaInfo {
        duration_seconds: v
            .pointer("/format/duration")
            .and_then(|d| d.as_str())
            .and_then(|d| d.parse::<f64>().ok())
            .filter(|d| d.is_finite() && *d >= 0.0),
        width: num(video, "width"),
        height: num(video, "height"),
        video_codec: name(video),
        audio_codec: name(audio),
    };
    let format = v
        .pointer("/format/format_long_name")
        .and_then(|f| f.as_str())
        .map(str::to_string);
    Some((info, format))
}

pub fn ffprobe_any(ffprobe: &Path, file: &Path) -> Result<(AnyMediaInfo, Option<String>), String> {
    let out = ffprobe_json(ffprobe, file)?;
    parse_ffprobe_any(&out.stdout).ok_or_else(|| unreadable(&out.stderr))
}

fn unreadable(stderr: &str) -> String {
    format!(
        "ffprobe could not read the file{}",
        if stderr.trim().is_empty() {
            String::new()
        } else {
            format!(": {}", stderr.trim())
        }
    )
}

fn ffprobe_json(ffprobe: &Path, file: &Path) -> Result<probe::ProbeOutput, String> {
    let file_text = file.to_str().ok_or("path is not valid UTF-8")?;
    let out = probe::run(&Probe {
        program: ffprobe,
        args: &[
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            file_text,
        ],
        cwd: None,
        path_env: None,
        extra_env: vec![],
        timeout: Duration::from_secs(30),
    })
    .map_err(|e| format!("could not run ffprobe: {e}"))?;
    if out.timed_out {
        return Err("ffprobe did not finish".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_files() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("a");
        std::fs::write(&p, "abc").unwrap();
        assert_eq!(
            sha256_file(&p).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn parses_ffprobe_json() {
        let j = r#"{"streams":[{"codec_type":"video","codec_name":"h264","width":1920,"height":1080},{"codec_type":"audio","codec_name":"aac"}],"format":{"duration":"232.370000"}}"#;
        let m = parse_ffprobe(j).unwrap();
        assert_eq!(
            (
                m.width,
                m.height,
                m.video_codec.as_deref(),
                m.audio_codec.as_deref()
            ),
            (Some(1920), Some(1080), Some("h264"), Some("aac"))
        );
        assert!((m.duration_seconds - 232.37).abs() < 1e-9);
        assert!(parse_ffprobe("{}").is_none());
        assert!(parse_ffprobe("garbage").is_none());
    }

    /// Uses the real ffmpeg/ffprobe when installed (skipped otherwise, e.g. on CI).
    #[test]
    fn probes_a_generated_video_when_ffmpeg_is_available() {
        let (Some(ffmpeg), Some(ffprobe_bin)) = (
            crate::services::environment::locate::find_tool("ffmpeg"),
            crate::services::environment::locate::find_tool("ffprobe"),
        ) else {
            eprintln!("ffmpeg/ffprobe not installed: skipped");
            return;
        };
        let t = tempfile::tempdir().unwrap();
        let out = t.path().join("t.mp4");
        let status = std::process::Command::new(ffmpeg)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=64x48:d=1",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&out)
            .status()
            .unwrap();
        assert!(status.success());
        let m = ffprobe(&ffprobe_bin, &out).unwrap();
        assert_eq!((m.width, m.height), (Some(64), Some(48)));
        assert!((m.duration_seconds - 1.0).abs() < 0.2);
        let bad = t.path().join("bad.mp4");
        std::fs::write(&bad, "not a video").unwrap();
        assert!(ffprobe(&ffprobe_bin, &bad).is_err());
    }
}

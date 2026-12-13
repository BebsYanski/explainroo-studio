//! Asset browser (Phase D.2). **Strictly read-only towards projects:** this module never creates,
//! changes, renames, moves or deletes anything inside a project folder. The only files it writes
//! are thumbnails in Studio's own cache folder (`thumbs.rs`).
//!
//! - Listing walks `assets/` with the walker shared with the file workspace (`files::walk_tree`):
//!   hidden entries skipped, links reported but never followed.
//! - Paths from the UI go through `files::safe_path` and must stay inside `assets/`.
//! - References come from `refs.rs`; states are only claimed where the sources establish them.

pub mod refs;
pub mod thumbs;

use crate::db::AppError;
use crate::services::files::{self, Found, WalkOpts};
use refs::{Analysis, DynamicRef, RefSite, Usage};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const ASSETS_DIR: &str = "assets";
const MAX_ASSETS: usize = 5000;
const MAX_DEPTH: usize = 8;
/// Sources larger than this are not read for references (a generated bundle, not a scene file).
const MAX_SOURCE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Image,
    Audio,
    Video,
    Font,
    Other,
}

pub fn kind_of(rel: &str) -> Kind {
    let ext = Path::new(rel)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "avif" | "bmp" | "ico" => Kind::Image,
        "wav" | "mp3" | "m4a" | "aac" | "flac" | "ogg" | "opus" => Kind::Audio,
        "mp4" | "mov" | "webm" | "m4v" | "mkv" => Kind::Video,
        "woff2" | "woff" | "ttf" | "otf" => Kind::Font,
        _ => Kind::Other,
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AssetEntry {
    pub rel_path: String,
    pub kind: Kind,
    /// Lower-case extension, "" when none.
    pub ext: String,
    pub size: u64,
    pub modified_ms: u64,
    /// A symbolic link: listed, never followed, previewed or opened.
    pub link: bool,
    pub usage: Usage,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MissingAsset {
    pub rel_path: String,
    pub kind: Kind,
    pub sites: Vec<RefSite>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AssetListing {
    /// False when the project has no `assets/` folder (Studio does not create one).
    pub has_assets_dir: bool,
    pub entries: Vec<AssetEntry>,
    pub missing: Vec<MissingAsset>,
    /// Files whose string literals were read for references.
    pub sources: Vec<String>,
    /// Paths built at run time (they make some states unknown).
    pub dynamic: Vec<DynamicRef>,
    /// More than the listing limit; the rest are not shown.
    pub truncated: bool,
    /// Changes whenever an asset or a reference source changes (see [`signature`]).
    pub signature: String,
}

fn assets_files(project: &Path) -> (Vec<(String, u64, u64, bool)>, bool) {
    let mut out = Vec::new();
    let opts = WalkOpts {
        max_depth: MAX_DEPTH,
        max_entries: MAX_ASSETS,
        skip_top: &[],
    };
    let truncated = files::walk_tree(project, Path::new(ASSETS_DIR), &opts, &mut |found| {
        match found {
            Found::File {
                rel,
                size,
                modified_ms,
            } => out.push((files::rel_string(rel), size, modified_ms, false)),
            Found::Link { rel } => {
                let modified = std::fs::symlink_metadata(project.join(rel))
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .map(files::millis)
                    .unwrap_or(0);
                out.push((files::rel_string(rel), 0, modified, true))
            }
        }
        true
    });
    (out, truncated)
}

/// The project's JavaScript and JSON files (from the file workspace's listing).
fn reference_sources(project: &Path) -> Vec<files::FileEntry> {
    files::list(project)
        .into_iter()
        .filter(|f| matches!(f.language, "javascript" | "json") && f.size <= MAX_SOURCE_BYTES)
        .collect()
}

fn signature_of(assets: &[(String, u64, u64, bool)], sources: &[(String, u64, u64)]) -> String {
    let mut h = Sha256::new();
    for (p, s, m, l) in assets {
        h.update(format!("a|{p}|{s}|{m}|{l}\n"));
    }
    for (p, s, m) in sources {
        h.update(format!("s|{p}|{s}|{m}\n"));
    }
    h.finalize()[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn source_stamps(project: &Path, sources: &[files::FileEntry]) -> Vec<(String, u64, u64)> {
    sources
        .iter()
        .map(|f| {
            let m = std::fs::metadata(project.join(&f.rel_path))
                .ok()
                .and_then(|m| m.modified().ok())
                .map(files::millis)
                .unwrap_or(0);
            (f.rel_path.clone(), f.size, m)
        })
        .collect()
}

/// A cheap fingerprint for change polling: names, sizes and times only, no reading.
pub fn signature(project: &Path) -> String {
    let (assets, _) = assets_files(project);
    let sources = reference_sources(project);
    signature_of(&assets, &source_stamps(project, &sources))
}

pub fn list(project: &Path) -> AssetListing {
    let has_assets_dir =
        std::fs::symlink_metadata(project.join(ASSETS_DIR)).is_ok_and(|m| m.is_dir());
    let (assets, truncated) = if has_assets_dir {
        assets_files(project)
    } else {
        (Vec::new(), false)
    };
    let sources = reference_sources(project);
    let stamps = source_stamps(project, &sources);
    // "Exists" includes links (a link is there even if Studio does not follow it).
    let exists = |p: &str| std::fs::symlink_metadata(project.join(p)).is_ok();
    let is_dir = |p: &str| std::fs::symlink_metadata(project.join(p)).is_ok_and(|m| m.is_dir());
    let mut analysis = Analysis::default();
    for s in &sources {
        if let Ok(text) = std::fs::read_to_string(project.join(&s.rel_path)) {
            analysis.add_source(&s.rel_path, &text, &exists, &is_dir);
        }
    }
    let missing = analysis
        .exact
        .iter()
        .filter(|(p, (explicit, _))| *explicit && !exists(p))
        .map(|(p, (_, sites))| MissingAsset {
            rel_path: p.clone(),
            kind: kind_of(p),
            sites: sites.clone(),
        })
        .collect();
    let signature = signature_of(&assets, &stamps);
    let entries = assets
        .into_iter()
        .map(|(rel_path, size, modified_ms, link)| AssetEntry {
            kind: kind_of(&rel_path),
            ext: Path::new(&rel_path)
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default(),
            usage: analysis.usage(&rel_path),
            rel_path,
            size,
            modified_ms,
            link,
        })
        .collect();
    AssetListing {
        has_assets_dir,
        entries,
        missing,
        sources: sources.into_iter().map(|s| s.rel_path).collect(),
        dynamic: analysis.dynamic,
        truncated,
        signature,
    }
}

/// Resolves a UI path to an existing regular file inside the project's `assets/` folder.
pub fn resolve(project: &Path, rel: &str) -> Result<PathBuf, AppError> {
    let bad = |m: &str| AppError::Invalid(format!("{rel}: {m}"));
    if !rel.starts_with("assets/") {
        return Err(bad("not inside the assets folder"));
    }
    let path = files::safe_path(project, rel)?;
    let assets = dunce::canonicalize(project.join(ASSETS_DIR))?;
    if !path.starts_with(&assets) {
        return Err(bad("not inside the assets folder"));
    }
    if !std::fs::metadata(&path)?.is_file() {
        return Err(bad("not a file"));
    }
    Ok(path)
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssetDetails {
    pub rel_path: String,
    pub size: u64,
    pub modified_ms: u64,
    /// Container or image format as read from the file (not only the extension), when known.
    pub format: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_seconds: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    /// Why some facts are missing (unreadable file, ffprobe not available).
    pub note: Option<String>,
}

/// Facts about one asset. Images are read from their header; audio and video through ffprobe.
pub fn details(path: &Path, rel: &str, ffprobe: Option<&Path>) -> AssetDetails {
    let meta = std::fs::metadata(path).ok();
    let mut d = AssetDetails {
        rel_path: rel.to_string(),
        size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
        modified_ms: meta
            .and_then(|m| m.modified().ok())
            .map(files::millis)
            .unwrap_or(0),
        ..Default::default()
    };
    match kind_of(rel) {
        Kind::Image if rel.to_ascii_lowercase().ends_with(".svg") => {
            d.format = Some("SVG".into());
            if let Some((w, h)) = svg_size(path) {
                d.width = Some(w);
                d.height = Some(h);
            }
        }
        Kind::Image => match image::ImageReader::open(path).and_then(|r| r.with_guessed_format()) {
            Ok(r) => {
                d.format = r.format().map(|f| format!("{f:?}").to_uppercase());
                match r.into_dimensions() {
                    Ok((w, h)) => {
                        d.width = Some(w);
                        d.height = Some(h);
                    }
                    Err(_) => d.note = Some("Studio could not read this image's size.".into()),
                }
            }
            Err(e) => d.note = Some(format!("Could not read the image: {e}")),
        },
        Kind::Audio | Kind::Video => match ffprobe {
            None => d.note = Some("Install FFmpeg (ffprobe) to see duration and codecs.".into()),
            Some(fp) => match crate::services::media::ffprobe_any(fp, path) {
                Ok((info, format)) => {
                    d.format = format;
                    d.duration_seconds = info.duration_seconds;
                    d.width = info.width;
                    d.height = info.height;
                    d.video_codec = info.video_codec;
                    d.audio_codec = info.audio_codec;
                }
                Err(e) => d.note = Some(e),
            },
        },
        Kind::Font | Kind::Other => {}
    }
    d
}

/// Width and height of an SVG from its root element (`width`/`height` in px, else the viewBox).
pub fn svg_size(path: &Path) -> Option<(u32, u32)> {
    use std::io::Read;
    let mut head = vec![0u8; 8192];
    let n = std::fs::File::open(path).ok()?.read(&mut head).ok()?;
    let text = String::from_utf8_lossy(&head[..n]);
    let tag_start = text.find("<svg")?;
    let tag = &text[tag_start..tag_start + text[tag_start..].find('>')?];
    let attr = |name: &str| {
        let re = regex::Regex::new(&format!(r#"\s{name}\s*=\s*["']([^"']*)["']"#)).ok()?;
        re.captures(tag).map(|c| c[1].trim().to_string())
    };
    let px = |v: String| {
        let v = v.strip_suffix("px").unwrap_or(&v).to_string();
        v.parse::<f64>()
            .ok()
            .filter(|x| *x > 0.0)
            .map(|x| x.round() as u32)
    };
    if let (Some(w), Some(h)) = (attr("width").and_then(px), attr("height").and_then(px)) {
        return Some((w, h));
    }
    let vb: Vec<f64> = attr("viewBox")?
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();
    (vb.len() == 4 && vb[2] > 0.0 && vb[3] > 0.0)
        .then(|| (vb[2].round() as u32, vb[3].round() as u32))
}

/// Details already read in this session, keyed by path, size and modification time, so polling
/// and scrolling back do not run ffprobe again.
#[derive(Default)]
pub struct DetailsCache(Mutex<HashMap<(PathBuf, u64, u64), AssetDetails>>);

impl DetailsCache {
    pub fn get_or(&self, path: &Path, compute: impl FnOnce() -> AssetDetails) -> AssetDetails {
        let key = std::fs::metadata(path).ok().map(|m| {
            (
                path.to_path_buf(),
                m.len(),
                m.modified().ok().map(files::millis).unwrap_or(0),
            )
        });
        if let Some(k) = &key
            && let Some(d) = self.0.lock().ok().and_then(|c| c.get(k).cloned())
        {
            return d;
        }
        let d = compute();
        if let (Some(k), Ok(mut c)) = (key, self.0.lock()) {
            if c.len() > 20_000 {
                c.clear();
            }
            c.insert(k, d.clone());
        }
        d
    }
}

#[cfg(test)]
mod tests;

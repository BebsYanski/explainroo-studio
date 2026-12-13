//! Thumbnails for the asset browser, cached in **Studio's own cache folder** (never the project).
//!
//! - The cache key is a hash of the file's canonical path, size and modification time, so a
//!   changed file gets a new thumbnail and the old one ages out.
//! - Small PNG/JPEG/WebP/GIF files and SVGs are shown as they are (no copy is written).
//! - Larger images are decoded with size limits (no decompression bombs) and scaled to 320 px.
//! - Videos: one frame through ffmpeg. Audio and fonts get no thumbnail.
//! - Writes go to a temporary name in the cache folder and are renamed; at most a few run at once.
//! - The cache is pruned (oldest first) above 200 MB; only files named like thumbnails are removed.

use super::Kind;
use crate::services::environment::probe::{self, Probe};
use base64::Engine;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

const SIZE: u32 = 320;
/// Shown directly below this size.
const INLINE_MAX: u64 = 160 * 1024;
const SVG_MAX: u64 = 1024 * 1024;
/// Larger images are not decoded for a thumbnail.
const DECODE_MAX_BYTES: u64 = 64 * 1024 * 1024;
const DECODE_MAX_SIDE: u32 = 16_384;
const CACHE_MAX: u64 = 200 * 1024 * 1024;
const CACHE_TARGET: u64 = 150 * 1024 * 1024;
const PARALLEL: usize = 3;

pub struct Thumbs {
    pub dir: PathBuf,
    busy: Mutex<usize>,
    freed: Condvar,
}

fn mime_of(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}

fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

fn is_thumb_name(name: &str) -> bool {
    name.len() == 36
        && (name.ends_with(".jpg") || name.ends_with(".png"))
        && name[..32].bytes().all(|b| b.is_ascii_hexdigit())
}

impl Thumbs {
    pub fn new(dir: PathBuf) -> Self {
        Thumbs {
            dir,
            busy: Mutex::new(0),
            freed: Condvar::new(),
        }
    }

    fn key(path: &Path, size: u64, modified_ms: u64) -> String {
        let h = Sha256::digest(format!("v1|{}|{size}|{modified_ms}", path.display()));
        h[..16].iter().map(|b| format!("{b:02x}")).collect()
    }

    /// A data URL for the thumbnail of `path` (already validated by `assets::resolve`), or `None`
    /// when this kind of file has none.
    pub fn get(&self, path: &Path, ffmpeg: Option<&Path>) -> Result<Option<String>, String> {
        let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
        let size = meta.len();
        let modified = meta
            .modified()
            .ok()
            .map(crate::services::files::millis)
            .unwrap_or(0);
        let rel = path.to_string_lossy().to_string();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let kind = super::kind_of(&rel);
        if kind == Kind::Image && ext == "svg" {
            return if size <= SVG_MAX {
                let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
                Ok(Some(data_url("image/svg+xml", &bytes)))
            } else {
                Ok(None)
            };
        }
        if kind == Kind::Image
            && size <= INLINE_MAX
            && let Some(mime) = mime_of(&ext)
        {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            return Ok(Some(data_url(mime, &bytes)));
        }
        if !matches!(kind, Kind::Image | Kind::Video) {
            return Ok(None);
        }
        let key = Self::key(path, size, modified);
        for (ext, mime) in [("jpg", "image/jpeg"), ("png", "image/png")] {
            let cached = self.dir.join(format!("{key}.{ext}"));
            if let Ok(bytes) = std::fs::read(&cached) {
                // Mark as recently used for pruning.
                if let Ok(f) = std::fs::File::options().append(true).open(&cached) {
                    let _ = f.set_modified(std::time::SystemTime::now());
                }
                return Ok(Some(data_url(mime, &bytes)));
            }
        }
        let _slot = self.slot();
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let made = match kind {
            Kind::Image => self.image_thumb(path, size, &key)?,
            Kind::Video => match ffmpeg {
                Some(f) => self.video_thumb(f, path, &key)?,
                None => None,
            },
            _ => None,
        };
        self.prune();
        Ok(made.map(|(bytes, mime)| data_url(mime, &bytes)))
    }

    fn slot(&self) -> SlotGuard<'_> {
        let mut busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        while *busy >= PARALLEL {
            busy = self.freed.wait(busy).unwrap_or_else(|e| e.into_inner());
        }
        *busy += 1;
        SlotGuard(self)
    }

    fn store(&self, key: &str, ext: &str, bytes: &[u8]) -> Result<(), String> {
        let tmp = self.dir.join(format!(
            ".{key}.{}.tmp",
            crate::services::media_server::token()?
        ));
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, self.dir.join(format!("{key}.{ext}"))).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        })
    }

    fn image_thumb(
        &self,
        path: &Path,
        size: u64,
        key: &str,
    ) -> Result<Option<(Vec<u8>, &'static str)>, String> {
        if size > DECODE_MAX_BYTES {
            return Ok(None);
        }
        let mut reader = image::ImageReader::open(path)
            .and_then(|r| r.with_guessed_format())
            .map_err(|e| e.to_string())?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(DECODE_MAX_SIDE);
        limits.max_image_height = Some(DECODE_MAX_SIDE);
        limits.max_alloc = Some(512 * 1024 * 1024);
        reader.limits(limits);
        let img = match reader.decode() {
            Ok(i) => i,
            Err(_) => return Ok(None), // unreadable or too large: the UI shows an icon
        };
        let small = img.thumbnail(SIZE, SIZE);
        let mut out = std::io::Cursor::new(Vec::new());
        let (ext, mime) = if small.color().has_alpha() {
            small
                .write_to(&mut out, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
            ("png", "image/png")
        } else {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82)
                .encode_image(&small.to_rgb8())
                .map_err(|e| e.to_string())?;
            ("jpg", "image/jpeg")
        };
        let bytes = out.into_inner();
        self.store(key, ext, &bytes)?;
        Ok(Some((bytes, mime)))
    }

    fn video_thumb(
        &self,
        ffmpeg: &Path,
        path: &Path,
        key: &str,
    ) -> Result<Option<(Vec<u8>, &'static str)>, String> {
        let input = path.to_str().ok_or("path is not valid UTF-8")?;
        let tmp = self.dir.join(format!(
            ".{key}.{}.tmp.jpg",
            crate::services::media_server::token()?
        ));
        let tmp_text = tmp.to_str().ok_or("cache path is not valid UTF-8")?;
        let scale = format!("scale={SIZE}:{SIZE}:force_original_aspect_ratio=decrease");
        // A frame a little in (many clips open on black), then the first frame for short clips.
        for at in ["1", "0"] {
            let out = probe::run(&Probe {
                program: ffmpeg,
                args: &[
                    "-v",
                    "error",
                    "-nostdin",
                    "-ss",
                    at,
                    "-i",
                    input,
                    "-frames:v",
                    "1",
                    "-vf",
                    &scale,
                    "-f",
                    "image2",
                    "-c:v",
                    "mjpeg",
                    "-y",
                    tmp_text,
                ],
                cwd: None,
                path_env: None,
                extra_env: vec![],
                timeout: Duration::from_secs(30),
            })
            .map_err(|e| format!("could not run ffmpeg: {e}"))?;
            if let Ok(bytes) = std::fs::read(&tmp)
                && !bytes.is_empty()
                && out.code == Some(0)
            {
                std::fs::rename(&tmp, self.dir.join(format!("{key}.jpg")))
                    .map_err(|e| e.to_string())?;
                return Ok(Some((bytes, "image/jpeg")));
            }
        }
        let _ = std::fs::remove_file(&tmp);
        Ok(None)
    }

    /// Removes the oldest thumbnails once the cache is above its limit. Touches nothing else.
    pub fn prune(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
            .flatten()
            .filter(|e| is_thumb_name(&e.file_name().to_string_lossy()))
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                let modified = m.modified().ok()?;
                m.is_file().then(|| (modified, m.len(), e.path()))
            })
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        if total <= CACHE_MAX {
            return;
        }
        files.sort_by_key(|f| f.0);
        for (_, len, p) in files {
            if total <= CACHE_TARGET {
                break;
            }
            if std::fs::remove_file(&p).is_ok() {
                total -= len;
            }
        }
    }
}

struct SlotGuard<'a>(&'a Thumbs);

impl Drop for SlotGuard<'_> {
    fn drop(&mut self) {
        let mut busy = self.0.busy.lock().unwrap_or_else(|e| e.into_inner());
        *busy -= 1;
        self.0.freed.notify_one();
    }
}

#[cfg(test)]
pub(super) fn is_thumb_name_for_tests(name: &str) -> bool {
    is_thumb_name(name)
}

//! Stage output images (contact sheet, stills) for previews. Reads only regular image files that
//! resolve inside the project's own `out/` folder; nothing outside it can be named or read.

use crate::db::AppError;
use base64::Engine;
use serde::Serialize;
use std::path::{Path, PathBuf};

const MAX_IMAGE_BYTES: u64 = 25 * 1024 * 1024;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OutputImage {
    /// Path relative to the project, with `/` separators (e.g. "out/stills/intro@end.png").
    pub rel_path: String,
    pub label: String,
    pub exists: bool,
    pub size_bytes: Option<u64>,
    /// Seconds since the Unix epoch.
    pub modified: Option<u64>,
}

/// Explainroo's still file name for a scene: `<id>@end`, characters outside [A-Za-z0-9_@.-]
/// replaced by `_` (qa.js `stills`).
pub fn still_name(scene_id: &str) -> String {
    let label: String = format!("{scene_id}@end")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "_@.-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{label}.png")
}

fn describe(project: &Path, rel: &str, label: String) -> OutputImage {
    let meta = std::fs::symlink_metadata(project.join(rel))
        .ok()
        .filter(|m| m.is_file());
    OutputImage {
        rel_path: rel.to_string(),
        label,
        exists: meta.is_some(),
        size_bytes: meta.as_ref().map(|m| m.len()),
        modified: meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs()),
    }
}

/// The images a stage produces, in scene order for stills.
pub fn stage_images(project: &Path, stage: &str, scene_ids: &[String]) -> Vec<OutputImage> {
    match stage {
        "sheet" => vec![describe(project, "out/sheet.jpg", "Contact sheet".into())],
        "still" => scene_ids
            .iter()
            .map(|id| {
                describe(
                    project,
                    &format!("out/stills/{}", still_name(id)),
                    id.clone(),
                )
            })
            .collect(),
        _ => vec![],
    }
}

/// Resolves `rel` to a regular PNG/JPEG image inside the project's `out/` folder, at most 25 MB.
pub fn resolve_output(project: &Path, rel: &str) -> Result<PathBuf, AppError> {
    let ext = Path::new(rel)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(ext.as_deref(), Some("png" | "jpg" | "jpeg")) {
        return Err(AppError::Invalid(format!(
            "{rel}: only PNG and JPEG images can be previewed"
        )));
    }
    let path = resolve_in_out(project, rel)?;
    if std::fs::metadata(&path)?.len() > MAX_IMAGE_BYTES {
        return Err(AppError::Invalid(format!("{rel}: larger than 25 MB")));
    }
    Ok(path)
}

/// Resolves the rendered video (`out/video.mp4` or `out/draft.mp4` only) with the same folder
/// rules as images; no size limit.
pub fn resolve_video(project: &Path, rel: &str) -> Result<PathBuf, AppError> {
    if rel != "out/video.mp4" && rel != "out/draft.mp4" {
        return Err(AppError::Invalid(format!(
            "{rel}: only out/video.mp4 or out/draft.mp4 can be played"
        )));
    }
    resolve_in_out(project, rel)
}

/// A regular file inside the project's real `out/` folder: no absolute paths, no `..`, no
/// symlinked file, and `out/` itself must not be a link.
fn resolve_in_out(project: &Path, rel: &str) -> Result<PathBuf, AppError> {
    let bad = |m: &str| AppError::Invalid(format!("{rel}: {m}"));
    let rel_path = Path::new(rel);
    if rel_path.is_absolute()
        || rel_path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(bad("not a path inside the project"));
    }
    match std::fs::symlink_metadata(project.join("out")) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => {
            return Err(bad(
                "the project's out folder is a link; previews are refused",
            ));
        }
        Err(_) => return Err(bad("the project has no out folder")),
    }
    let out = dunce::canonicalize(project.join("out"))
        .map_err(|_| bad("the project has no out folder"))?;
    let full = project.join(rel_path);
    let meta = std::fs::symlink_metadata(&full).map_err(|_| bad("file not found"))?;
    if !meta.is_file() {
        return Err(bad("not a regular file"));
    }
    let canon = dunce::canonicalize(&full).map_err(|_| bad("file not found"))?;
    if !canon.starts_with(&out) {
        return Err(bad("outside the project's out folder"));
    }
    Ok(canon)
}

/// The image as a data URL for an `<img>` (no file access for the webview).
pub fn data_url(path: &Path) -> Result<String, AppError> {
    let bytes = std::fs::read(path)?;
    let mime = match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        _ => "image/jpeg",
    };
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_the_rendered_video_can_be_played() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("proj");
        fs::create_dir_all(p.join("out")).unwrap();
        fs::write(p.join("out/video.mp4"), "mp4").unwrap();
        fs::write(p.join("out/other.mp4"), "mp4").unwrap();
        assert!(resolve_video(&p, "out/video.mp4").is_ok());
        assert!(resolve_video(&p, "out/draft.mp4").is_err(), "missing");
        assert!(resolve_video(&p, "out/other.mp4").is_err());
        assert!(resolve_video(&p, "../proj/out/video.mp4").is_err());
        assert!(
            resolve_output(&p, "out/video.mp4").is_err(),
            "videos are not images"
        );
    }

    #[test]
    fn still_names_match_explainroo() {
        assert_eq!(still_name("intro"), "intro@end.png");
        assert_eq!(still_name("data-types"), "data-types@end.png");
        assert_eq!(still_name("été 1"), "_t__1@end.png");
    }

    #[test]
    fn lists_stage_images_in_scene_order() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("out/stills")).unwrap();
        fs::write(t.path().join("out/stills/b@end.png"), "png").unwrap();
        let ids = vec!["a".to_string(), "b".to_string()];
        let list = stage_images(t.path(), "still", &ids);
        assert_eq!(
            list.iter()
                .map(|i| (i.label.as_str(), i.exists))
                .collect::<Vec<_>>(),
            [("a", false), ("b", true)]
        );
        assert_eq!(list[1].size_bytes, Some(3));
        assert_eq!(
            stage_images(t.path(), "sheet", &ids)[0].rel_path,
            "out/sheet.jpg"
        );
        assert!(stage_images(t.path(), "render", &ids).is_empty());
    }

    #[test]
    fn only_images_inside_out_can_be_read() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("proj");
        fs::create_dir_all(p.join("out/stills")).unwrap();
        fs::write(p.join("out/sheet.jpg"), "jpg").unwrap();
        fs::write(p.join("out/notes.txt"), "x").unwrap();
        fs::write(p.join("cover.png"), "x").unwrap();
        fs::write(t.path().join("secret.png"), "x").unwrap();
        assert!(resolve_output(&p, "out/sheet.jpg").is_ok());
        let url = data_url(&resolve_output(&p, "out/sheet.jpg").unwrap()).unwrap();
        assert!(url.starts_with("data:image/jpeg;base64,"));
        for bad in [
            "out/notes.txt",
            "cover.png",
            "../secret.png",
            "out/../../secret.png",
            "/etc/passwd.png",
            "out/missing.png",
            "out/stills",
        ] {
            assert!(resolve_output(&p, bad).is_err(), "{bad}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_out_of_the_folder_are_refused() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("proj");
        fs::create_dir_all(p.join("out")).unwrap();
        fs::write(t.path().join("secret.png"), "x").unwrap();
        std::os::unix::fs::symlink(t.path().join("secret.png"), p.join("out/link.png")).unwrap();
        assert!(resolve_output(&p, "out/link.png").is_err());
        // An out folder that is itself a link elsewhere is refused entirely.
        let q = t.path().join("proj2");
        fs::create_dir_all(&q).unwrap();
        std::os::unix::fs::symlink(t.path(), q.join("out")).unwrap();
        assert!(resolve_output(&q, "out/secret.png").is_err());
    }
}

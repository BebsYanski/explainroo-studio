//! Read-only project scanner. It never writes, never follows symlinks, and has no database access.
//!
//! Depth: the scan root directory is depth 0; each path component below it adds 1.
//! A directory at depth MAX_DEPTH is inspected for video.json but its children are not entered.

use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const MAX_DEPTH: usize = 8;
const MAX_DIRS: usize = 100_000;
const MAX_CANDIDATES: usize = 5_000;
const MAX_VIDEO_JSON_BYTES: u64 = 1024 * 1024;
const SKIP_DIRS: &[&str] = &["node_modules", ".git", "build", "out", "history"];

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub path: String,
    pub root_path: String,
    pub relative_path: String,
    pub depth: usize,
    pub folder_name: String,
    pub title: Option<String>,
    pub is_template: bool,
    pub error: Option<String>,
    pub registered: bool,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SkippedItem {
    pub path: String,
    pub reason: String,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub roots_scanned: usize,
    pub dirs_visited: usize,
    pub symlinks_skipped: usize,
    pub depth_limited: usize,
    pub unreadable: Vec<SkippedItem>,
    pub truncated: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub candidates: Vec<Candidate>,
    pub summary: ScanSummary,
}

/// Result of inspecting one folder that the user wants to register.
pub struct Inspected {
    pub canonical_path: String,
    pub folder_name: String,
    pub title: Option<String>,
    pub is_template: bool,
}

fn skipped(path: &Path, reason: String) -> SkippedItem {
    SkippedItem {
        path: path.display().to_string(),
        reason,
    }
}

/// A folder is a template if any folder in its canonical path is named exactly "_template".
fn is_template_path(dir: &Path) -> bool {
    dir.components().any(|c| c.as_os_str() == "_template")
}

/// Returns (title, error). Never panics; problems become an error message.
fn read_title(video_json: &Path, len: u64) -> (Option<String>, Option<String>) {
    if len > MAX_VIDEO_JSON_BYTES {
        return (None, Some("video.json is larger than 1 MiB".to_string()));
    }
    let text = match fs::read_to_string(video_json) {
        Ok(t) => t,
        Err(e) => return (None, Some(format!("cannot read video.json: {e}"))),
    };
    match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(v) => {
            let title = v
                .get("title")
                .and_then(|t| t.as_str())
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty());
            (title, None)
        }
        Err(e) => (None, Some(format!("video.json is not valid JSON: {e}"))),
    }
}

pub fn scan_roots(roots: &[String]) -> ScanResult {
    let mut summary = ScanSummary::default();
    let mut candidates: Vec<Candidate> = Vec::new();

    for root in roots {
        let root_path = Path::new(root);
        let canon = match dunce::canonicalize(root_path) {
            Ok(p) => p,
            Err(e) => {
                summary
                    .unreadable
                    .push(skipped(root_path, format!("cannot open scan folder: {e}")));
                continue;
            }
        };
        match fs::symlink_metadata(&canon) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => {
                summary.unreadable.push(skipped(
                    &canon,
                    "scan folder is not a directory".to_string(),
                ));
                continue;
            }
            Err(e) => {
                summary
                    .unreadable
                    .push(skipped(&canon, format!("cannot read scan folder: {e}")));
                continue;
            }
        }
        summary.roots_scanned += 1;
        walk(&canon, &canon, 0, &mut summary, &mut candidates);
        if summary.truncated.is_some() {
            break;
        }
    }

    // Overlapping roots can find the same project twice: keep one record per path.
    candidates.sort_by(|a, b| a.path.cmp(&b.path));
    candidates.dedup_by(|a, b| a.path == b.path);
    candidates.sort_by(|a, b| {
        a.relative_path
            .cmp(&b.relative_path)
            .then(a.path.cmp(&b.path))
    });

    ScanResult {
        candidates,
        summary,
    }
}

fn walk(root: &Path, dir: &Path, depth: usize, s: &mut ScanSummary, out: &mut Vec<Candidate>) {
    if s.truncated.is_some() {
        return;
    }
    s.dirs_visited += 1;
    if s.dirs_visited > MAX_DIRS {
        s.truncated = Some(format!(
            "stopped after {MAX_DIRS} directories; choose a smaller scan folder"
        ));
        return;
    }

    let video_json = dir.join("video.json");
    match fs::symlink_metadata(&video_json) {
        Ok(m) if m.is_file() => {
            if out.len() >= MAX_CANDIDATES {
                s.truncated = Some(format!(
                    "stopped after {MAX_CANDIDATES} projects; choose a smaller scan folder"
                ));
                return;
            }
            out.push(make_candidate(root, dir, depth, &video_json, m.len()));
            return; // never look for projects nested inside a project
        }
        Ok(m) if m.file_type().is_symlink() => {
            s.symlinks_skipped += 1;
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => s.unreadable.push(skipped(
            &video_json,
            format!("cannot check video.json: {e}"),
        )),
    }

    let entries = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(e) => {
            s.unreadable.push(skipped(dir, e.to_string()));
            return;
        }
    };
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                s.unreadable
                    .push(skipped(dir, format!("cannot read an entry: {e}")));
                continue;
            }
        };
        let file_type = match entry.file_type() {
            Ok(t) => t,
            Err(e) => {
                s.unreadable.push(skipped(&entry.path(), e.to_string()));
                continue;
            }
        };
        if file_type.is_symlink() {
            // A symlinked video.json was already counted by the check above.
            if entry.file_name() != "video.json" {
                s.symlinks_skipped += 1;
            }
            continue;
        }
        if !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || SKIP_DIRS.contains(&name.as_ref()) {
            continue;
        }
        subdirs.push(entry.path());
    }
    subdirs.sort();

    if depth >= MAX_DEPTH {
        s.depth_limited += subdirs.len();
        return;
    }
    for sub in subdirs {
        walk(root, &sub, depth + 1, s, out);
    }
}

fn make_candidate(root: &Path, dir: &Path, depth: usize, video_json: &Path, len: u64) -> Candidate {
    let (title, error) = read_title(video_json, len);
    let relative_path = dir
        .strip_prefix(root)
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    Candidate {
        path: dir.display().to_string(),
        root_path: root.display().to_string(),
        relative_path,
        depth,
        folder_name: dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        title,
        is_template: is_template_path(dir),
        error,
        registered: false,
    }
}

/// Re-validates a folder in Rust before it is registered. The UI is not trusted.
pub fn inspect_project_dir(input: &str) -> Result<Inspected, String> {
    let given = Path::new(input);
    if !given.is_absolute() {
        return Err("path must be absolute".to_string());
    }
    let canon = dunce::canonicalize(given).map_err(|e| format!("cannot open folder: {e}"))?;
    let meta = fs::symlink_metadata(&canon).map_err(|e| format!("cannot read folder: {e}"))?;
    if !meta.is_dir() {
        return Err("not a folder".to_string());
    }
    let video_json = canon.join("video.json");
    let vmeta = fs::symlink_metadata(&video_json).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "no video.json in this folder".to_string()
        } else {
            format!("cannot check video.json: {e}")
        }
    })?;
    if !vmeta.is_file() {
        return Err("video.json is not a regular file".to_string());
    }
    let (title, _error) = read_title(&video_json, vmeta.len());
    let canonical_path = canon
        .to_str()
        .ok_or_else(|| "folder path is not valid UTF-8".to_string())?
        .to_string();
    Ok(Inspected {
        folder_name: canon
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| canonical_path.clone()),
        is_template: is_template_path(&canon),
        title,
        canonical_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn project(dir: &Path, title: Option<&str>) {
        fs::create_dir_all(dir).unwrap();
        let body = match title {
            Some(t) => format!("{{\"title\": \"{t}\"}}"),
            None => "{}".to_string(),
        };
        fs::write(dir.join("video.json"), body).unwrap();
    }

    fn scan(root: &Path) -> ScanResult {
        scan_roots(&[root.display().to_string()])
    }

    fn names(r: &ScanResult) -> Vec<String> {
        // Normalise separators so expectations read the same on Windows.
        r.candidates
            .iter()
            .map(|c| c.relative_path.replace('\\', "/"))
            .collect()
    }

    #[test]
    fn finds_projects_and_reads_titles() {
        let t = tempfile::tempdir().unwrap();
        project(&t.path().join("a"), Some("  Alpha  "));
        project(&t.path().join("group/b"), None);
        let r = scan(t.path());
        assert_eq!(names(&r), vec!["a", "group/b"]);
        assert_eq!(r.candidates[0].title.as_deref(), Some("Alpha"));
        assert_eq!(r.candidates[1].title, None);
        assert_eq!(r.candidates[1].depth, 2);
        assert_eq!(r.summary.roots_scanned, 1);
    }

    #[test]
    fn skips_generated_hidden_and_dependency_folders() {
        let t = tempfile::tempdir().unwrap();
        for skip in [
            "node_modules/x",
            ".git/x",
            "build/x",
            "out/x",
            "history/x",
            ".hidden/x",
        ] {
            project(&t.path().join(skip), None);
        }
        assert!(scan(t.path()).candidates.is_empty());
    }

    #[test]
    fn does_not_descend_into_a_project() {
        let t = tempfile::tempdir().unwrap();
        project(&t.path().join("outer"), None);
        project(&t.path().join("outer/inner"), None);
        assert_eq!(names(&scan(t.path())), vec!["outer"]);
    }

    #[test]
    fn respects_the_depth_limit() {
        let t = tempfile::tempdir().unwrap();
        let mut at_limit = t.path().to_path_buf();
        for i in 0..MAX_DEPTH {
            at_limit.push(format!("d{i}"));
        }
        project(&at_limit, None); // depth == MAX_DEPTH: inspected
        project(&at_limit.join("too-deep"), None); // depth MAX_DEPTH+1: not entered
        fs::create_dir_all(at_limit.with_file_name("sibling/too-deep")).unwrap();
        let r = scan(t.path());
        assert_eq!(r.candidates.len(), 1);
        assert_eq!(r.candidates[0].depth, MAX_DEPTH);
        assert_eq!(r.summary.depth_limited, 1);
    }

    #[test]
    fn reports_malformed_and_oversized_video_json_without_failing() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("bad")).unwrap();
        fs::write(t.path().join("bad/video.json"), "{ not json").unwrap();
        fs::create_dir_all(t.path().join("huge")).unwrap();
        fs::write(
            t.path().join("huge/video.json"),
            vec![b' '; (MAX_VIDEO_JSON_BYTES + 1) as usize],
        )
        .unwrap();
        let r = scan(t.path());
        assert_eq!(r.candidates.len(), 2);
        assert!(r.candidates.iter().all(|c| c.error.is_some()));
    }

    #[test]
    fn marks_templates_by_folder_name() {
        let t = tempfile::tempdir().unwrap();
        project(&t.path().join("brand/_template"), None);
        project(&t.path().join("_templates"), None);
        let r = scan(t.path());
        let tpl: Vec<bool> = r.candidates.iter().map(|c| c.is_template).collect();
        assert_eq!(names(&r), vec!["_templates", "brand/_template"]);
        assert_eq!(tpl, vec![false, true]);
    }

    #[test]
    fn overlapping_roots_report_each_project_once() {
        let t = tempfile::tempdir().unwrap();
        project(&t.path().join("a/b"), None);
        let r = scan_roots(&[
            t.path().display().to_string(),
            t.path().join("a").display().to_string(),
        ]);
        assert_eq!(r.candidates.len(), 1);
        assert_eq!(r.summary.roots_scanned, 2);
    }

    #[test]
    fn unreadable_root_is_reported_not_fatal() {
        let t = tempfile::tempdir().unwrap();
        let r = scan_roots(&[t.path().join("does-not-exist").display().to_string()]);
        assert_eq!(r.summary.roots_scanned, 0);
        assert_eq!(r.summary.unreadable.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn never_follows_symlinks() {
        let t = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        project(&outside.path().join("p"), None);
        std::os::unix::fs::symlink(outside.path(), t.path().join("link")).unwrap();
        // A symlinked video.json inside a real folder is not a project either.
        fs::create_dir_all(t.path().join("real")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("p/video.json"),
            t.path().join("real/video.json"),
        )
        .unwrap();
        let r = scan(t.path());
        assert!(r.candidates.is_empty());
        assert_eq!(r.summary.symlinks_skipped, 2);
    }

    #[test]
    fn inspect_rejects_relative_missing_and_non_project_paths() {
        let t = tempfile::tempdir().unwrap();
        assert!(inspect_project_dir("relative/path").is_err());
        assert!(inspect_project_dir(&t.path().join("nope").display().to_string()).is_err());
        let err = inspect_project_dir(&t.path().display().to_string())
            .err()
            .unwrap();
        assert!(err.contains("no video.json"));
        fs::create_dir_all(t.path().join("dirjson/video.json")).unwrap();
        assert!(inspect_project_dir(&t.path().join("dirjson").display().to_string()).is_err());
    }

    #[test]
    fn inspect_canonicalizes_dot_dot_segments() {
        let t = tempfile::tempdir().unwrap();
        project(&t.path().join("p"), Some("P"));
        let messy = t.path().join("p/../p/.").display().to_string();
        let info = inspect_project_dir(&messy).unwrap();
        assert_eq!(
            info.canonical_path,
            dunce::canonicalize(t.path().join("p"))
                .unwrap()
                .display()
                .to_string()
        );
        assert_eq!(info.folder_name, "p");
        assert_eq!(info.title.as_deref(), Some("P"));
    }
}

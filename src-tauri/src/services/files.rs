//! Project file workspace (ARCHITECTURE section 10): list, read and save the project's text files.
//!
//! - Only existing regular files inside the project, reached without symlinks or `..`, with an
//!   editable extension, at most 2 MB, valid UTF-8. Generated folders are left out.
//! - Saving never overwrites a file that changed since it was read: the caller passes the stamp it
//!   read, and a different file on disk is reported as a conflict, not written.
//! - Before every write the current file is copied to Studio's backup folder (outside the project);
//!   the write goes to a temporary file in the same folder and is renamed over the original.
//! - JSON is validated before saving; a file that used CRLF line endings keeps them.

use crate::db::{AppError, Db};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_FILES: usize = 500;
const MAX_DEPTH: usize = 4;
const EDITABLE: &[&str] = &[
    "md", "js", "mjs", "cjs", "json", "txt", "yml", "yaml", "css",
];
const SKIP_DIRS: &[&str] = &["build", "out", "history", "assets", "node_modules"];
/// Shown first, in this order.
const MAIN_FILES: &[&str] = &["script.md", "scenes.js", "video.json", "post.json"];

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    pub sha256: String,
    pub size: u64,
    /// Milliseconds since the Unix epoch.
    pub modified_ms: u64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub rel_path: String,
    pub size: u64,
    pub language: &'static str,
    pub main: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub rel_path: String,
    pub text: String,
    pub stamp: Stamp,
    pub language: &'static str,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum SaveOutcome {
    Saved {
        stamp: Stamp,
        backup_id: Option<i64>,
    },
    /// The file changed on disk since it was read; nothing was written.
    Conflict { current: Stamp },
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub id: i64,
    pub rel_path: String,
    pub reason: String,
    pub created_at: String,
    pub size: Option<u64>,
}

fn language(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("md") => "markdown",
        Some("js" | "mjs" | "cjs") => "javascript",
        Some("json") => "json",
        Some("css") => "css",
        Some("yml" | "yaml") => "yaml",
        _ => "text",
    }
}

fn editable(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EDITABLE.contains(&e.to_ascii_lowercase().as_str()))
}

pub(crate) fn rel_string(rel: &Path) -> String {
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

/// The editable text files of a project, main files first.
pub fn list(project: &Path) -> Vec<FileEntry> {
    let mut out = Vec::new();
    let opts = WalkOpts {
        max_depth: MAX_DEPTH,
        max_entries: MAX_FILES,
        skip_top: SKIP_DIRS,
    };
    walk_tree(project, Path::new(""), &opts, &mut |found| {
        if let Found::File { rel, size, .. } = found
            && editable(rel)
            && size <= MAX_FILE_BYTES
        {
            let rel_path = rel_string(rel);
            out.push(FileEntry {
                main: MAIN_FILES.contains(&rel_path.as_str()),
                language: language(rel),
                rel_path,
                size,
            });
            return true;
        }
        false
    });
    out.sort_by_key(|f| {
        (
            MAIN_FILES
                .iter()
                .position(|m| *m == f.rel_path)
                .unwrap_or(MAIN_FILES.len()),
            f.rel_path.to_lowercase(),
        )
    });
    out
}

/// Limits for [`walk_tree`].
pub(crate) struct WalkOpts<'a> {
    pub max_depth: usize,
    /// Stop after this many accepted entries.
    pub max_entries: usize,
    /// Folder names skipped directly under the start folder.
    pub skip_top: &'a [&'a str],
}

/// What [`walk_tree`] reports. Symbolic links are reported, never followed.
pub(crate) enum Found<'a> {
    File {
        rel: &'a Path,
        size: u64,
        modified_ms: u64,
    },
    Link {
        rel: &'a Path,
    },
}

/// Read-only walk shared by the file workspace and the asset browser: sorted, hidden entries and
/// `node_modules` skipped, links reported but not followed. `visit` returns true when it kept the
/// entry (counted against `max_entries`). Returns true when the limit cut the walk short.
pub(crate) fn walk_tree(
    root: &Path,
    start: &Path,
    opts: &WalkOpts,
    visit: &mut dyn FnMut(Found) -> bool,
) -> bool {
    let mut kept = 0;
    walk_inner(root, start, 0, opts, visit, &mut kept)
}

fn walk_inner(
    root: &Path,
    rel: &Path,
    depth: usize,
    opts: &WalkOpts,
    visit: &mut dyn FnMut(Found) -> bool,
    kept: &mut usize,
) -> bool {
    let Ok(entries) = std::fs::read_dir(root.join(rel)) else {
        return false;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        if *kept >= opts.max_entries {
            return true;
        }
        let name = e.file_name().to_string_lossy().to_string();
        let Ok(ft) = e.file_type() else { continue };
        if name.starts_with('.') {
            continue;
        }
        let child = rel.join(&name);
        if ft.is_symlink() {
            if visit(Found::Link { rel: &child }) {
                *kept += 1;
            }
        } else if ft.is_dir() {
            if depth < opts.max_depth
                && !(depth == 0 && opts.skip_top.contains(&name.as_str()))
                && name != "node_modules"
                && walk_inner(root, &child, depth + 1, opts, visit, kept)
            {
                return true;
            }
        } else if ft.is_file() {
            let meta = e.metadata().ok();
            let found = Found::File {
                rel: &child,
                size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                modified_ms: meta
                    .and_then(|m| m.modified().ok())
                    .map(millis)
                    .unwrap_or(0),
            };
            if visit(found) {
                *kept += 1;
            }
        }
    }
    false
}

pub(crate) fn millis(t: std::time::SystemTime) -> u64 {
    t.duration_since(std::time::UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// The canonical path of `rel` inside `project`, checked the same way for every feature: only
/// normal components, nothing hidden, no symbolic link at any step, and inside the project. The
/// path must exist. Callers add their own rules (file type, size, folder).
pub(crate) fn safe_path(project: &Path, rel: &str) -> Result<PathBuf, AppError> {
    let bad = |m: &str| AppError::Invalid(format!("{rel}: {m}"));
    let rel_path = Path::new(rel);
    if rel.is_empty()
        || !rel_path
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(bad("not a path inside the project"));
    }
    if rel_path
        .components()
        .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
    {
        return Err(bad("hidden files are not opened here"));
    }
    let root = dunce::canonicalize(project).map_err(|_| bad("the project folder is missing"))?;
    let mut walked = root.clone();
    for c in rel_path.components() {
        walked.push(c);
        let meta = std::fs::symlink_metadata(&walked).map_err(|_| bad("file not found"))?;
        if meta.file_type().is_symlink() {
            return Err(bad("links are not followed"));
        }
    }
    let canon = dunce::canonicalize(&walked)?;
    if !canon.starts_with(&root) {
        return Err(bad("outside the project"));
    }
    Ok(canon)
}

/// Resolves a path the UI names to an existing editable file inside the project.
pub fn resolve(project: &Path, rel: &str) -> Result<PathBuf, AppError> {
    let bad = |m: &str| AppError::Invalid(format!("{rel}: {m}"));
    if !editable(Path::new(rel)) {
        return Err(bad("this kind of file is not edited here"));
    }
    let path = safe_path(project, rel)?;
    let meta = std::fs::metadata(&path)?;
    if !meta.is_file() {
        return Err(bad("not a file"));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(bad("larger than 2 MB"));
    }
    Ok(path)
}

pub fn stamp_of(bytes: &[u8], path: &Path) -> Result<Stamp, AppError> {
    use sha2::{Digest, Sha256};
    let modified_ms = std::fs::metadata(path)?
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    Ok(Stamp {
        sha256: Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        size: bytes.len() as u64,
        modified_ms,
    })
}

pub fn read(project: &Path, rel: &str) -> Result<FileContent, AppError> {
    let path = resolve(project, rel)?;
    let bytes = std::fs::read(&path)?;
    let stamp = stamp_of(&bytes, &path)?;
    let text = String::from_utf8(bytes)
        .map_err(|_| AppError::Invalid(format!("{rel} is not UTF-8 text")))?;
    Ok(FileContent {
        rel_path: rel.to_string(),
        language: language(&path),
        text,
        stamp,
    })
}

/// Current stamp, for noticing changes made outside Studio.
pub fn stamp(project: &Path, rel: &str) -> Result<Stamp, AppError> {
    let path = resolve(project, rel)?;
    stamp_of(&std::fs::read(&path)?, &path)
}

/// Text to write: CRLF kept for files that used it; JSON must parse.
pub fn prepare_text(rel: &str, original: &[u8], text: &str) -> Result<String, AppError> {
    if rel.to_ascii_lowercase().ends_with(".json")
        && let Err(e) = serde_json::from_str::<serde_json::Value>(text)
    {
        return Err(AppError::Invalid(format!(
            "{rel} is not valid JSON (line {}, column {}): nothing was saved",
            e.line(),
            e.column()
        )));
    }
    let crlf = original.windows(2).any(|w| w == b"\r\n");
    Ok(if crlf && !text.contains("\r\n") {
        text.replace('\n', "\r\n")
    } else {
        text.to_string()
    })
}

/// Writes atomically: a temporary file in the same folder, flushed, then renamed over the target.
fn write_atomic(path: &Path, text: &str) -> Result<(), AppError> {
    let dir = path
        .parent()
        .ok_or_else(|| AppError::Invalid("no folder".into()))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let tmp = dir.join(format!(
        ".{name}.studio-{}.tmp",
        crate::services::media_server::token().map_err(AppError::Invalid)?
    ));
    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        if let Ok(meta) = std::fs::metadata(path) {
            std::fs::set_permissions(&tmp, meta.permissions())?;
        }
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp); // only our own temporary file
    }
    Ok(result?)
}

/// The project a save or restore works on.
pub struct Target<'a> {
    pub db: &'a Db,
    pub project_id: i64,
    pub dir: &'a Path,
}

/// The backup store: `<root>/<project id>/<time>/<rel path>`, recorded in `file_backups`.
pub struct Backups {
    pub root: PathBuf,
}

impl Backups {
    fn copy(
        &self,
        db: &Db,
        project_id: i64,
        rel: &str,
        bytes: &[u8],
        reason: &str,
    ) -> Result<i64, AppError> {
        let stamp = db.time_stamp()?;
        let target = self
            .root
            .join(project_id.to_string())
            .join(&stamp)
            .join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if target.exists() {
            return Err(AppError::Invalid(
                "a backup with the same time already exists; try again".into(),
            ));
        }
        std::fs::write(&target, bytes)?;
        db.insert_backup(project_id, rel, &target, reason)
    }

    /// Saves `text` if the file still matches `expected`; backs up the current file first.
    pub fn save(
        &self,
        t: &Target<'_>,
        rel: &str,
        text: &str,
        expected: &str,
        reason: &str,
    ) -> Result<SaveOutcome, AppError> {
        let path = resolve(t.dir, rel)?;
        let original = std::fs::read(&path)?;
        let current = stamp_of(&original, &path)?;
        if current.sha256 != expected {
            return Ok(SaveOutcome::Conflict { current });
        }
        let text = prepare_text(rel, &original, text)?;
        if text.as_bytes() == original.as_slice() {
            return Ok(SaveOutcome::Saved {
                stamp: current,
                backup_id: None,
            });
        }
        let backup_id = self.copy(t.db, t.project_id, rel, &original, reason)?;
        write_atomic(&path, &text)?;
        let written = std::fs::read(&path)?;
        Ok(SaveOutcome::Saved {
            stamp: stamp_of(&written, &path)?,
            backup_id: Some(backup_id),
        })
    }

    /// Restores a backup over the file (the current file is backed up first).
    pub fn restore(
        &self,
        t: &Target<'_>,
        backup_id: i64,
        expected: &str,
    ) -> Result<SaveOutcome, AppError> {
        let (rel, stored) = t.db.get_backup(t.project_id, backup_id)?;
        let stored = PathBuf::from(stored);
        let root = dunce::canonicalize(&self.root)?;
        if !dunce::canonicalize(&stored).is_ok_and(|p| p.starts_with(&root)) {
            return Err(AppError::Invalid("the backup file is missing".into()));
        }
        let text = String::from_utf8(std::fs::read(&stored)?)
            .map_err(|_| AppError::Invalid("the backup is not UTF-8 text".into()))?;
        self.save(t, &rel, &text, expected, "restore")
    }
}

impl Db {
    fn time_stamp(&self) -> Result<String, AppError> {
        let conn = self.lock()?;
        Ok(conn.query_row(
            "SELECT strftime('%Y%m%d-%H%M%S', 'now') || '-' || substr(strftime('%f', 'now'), 4)",
            [],
            |r| r.get(0),
        )?)
    }

    fn insert_backup(
        &self,
        project_id: i64,
        rel: &str,
        path: &Path,
        reason: &str,
    ) -> Result<i64, AppError> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO file_backups (project_id, rel_path, backup_path, reason, created_at)
             VALUES (?1, ?2, ?3, ?4, strftime('%Y-%m-%d %H:%M:%f', 'now'))",
            params![project_id, rel, path.display().to_string(), reason],
        )?;
        Ok(conn.last_insert_rowid())
    }

    fn get_backup(&self, project_id: i64, id: i64) -> Result<(String, String), AppError> {
        self.lock()?
            .query_row(
                "SELECT rel_path, backup_path FROM file_backups WHERE id = ?1 AND project_id = ?2",
                params![id, project_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::Invalid("backup not found".into()))
    }

    pub fn list_backups(&self, project_id: i64, rel: &str) -> Result<Vec<BackupEntry>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, rel_path, reason, created_at, backup_path FROM file_backups
             WHERE project_id = ?1 AND rel_path = ?2 ORDER BY id DESC LIMIT 100",
        )?;
        let rows = stmt.query_map(params![project_id, rel], |r| {
            let path: String = r.get(4)?;
            Ok(BackupEntry {
                id: r.get(0)?,
                rel_path: r.get(1)?,
                reason: r.get(2)?,
                created_at: r.get(3)?,
                size: std::fs::metadata(path).ok().map(|m| m.len()),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}

#[cfg(test)]
mod tests;

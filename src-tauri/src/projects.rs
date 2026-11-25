use crate::db::{AppError, Db};
use crate::scan;
use rusqlite::params;
use serde::Serialize;
use std::{collections::HashSet, path::Path};

const MAX_IMPORT_BATCH: usize = 5_000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanRoot {
    pub id: i64,
    pub path: String,
    pub added_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: i64,
    pub path: String,
    pub display_name: String,
    pub video_title: Option<String>,
    pub description: Option<String>,
    pub archived: bool,
    pub missing: bool,
    pub is_template: bool,
    pub added_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportStatus {
    Imported,
    AlreadyRegistered,
    Rejected,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutcome {
    pub path: String,
    pub status: ImportStatus,
    pub message: Option<String>,
}

impl Db {
    pub fn list_scan_roots(&self) -> Result<Vec<ScanRoot>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT id, path, added_at FROM scan_roots ORDER BY path")?;
        let rows = stmt.query_map([], |r| {
            Ok(ScanRoot {
                id: r.get(0)?,
                path: r.get(1)?,
                added_at: r.get(2)?,
            })
        })?;
        let mut roots = Vec::new();
        for row in rows {
            roots.push(row?);
        }
        Ok(roots)
    }

    pub fn add_scan_root(&self, path: &Path) -> Result<ScanRoot, AppError> {
        let canon = std::fs::canonicalize(path)
            .map_err(|e| AppError::Invalid(format!("cannot open folder: {e}")))?;
        if !std::fs::symlink_metadata(&canon)?.is_dir() {
            return Err(AppError::Invalid("not a folder".to_string()));
        }
        if canon.parent().is_none() {
            return Err(AppError::Invalid("the filesystem root cannot be a scan folder".to_string()));
        }
        let p = canon
            .to_str()
            .ok_or_else(|| AppError::Invalid("folder path is not valid UTF-8".to_string()))?;
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO scan_roots (path) VALUES (?1) ON CONFLICT(path) DO NOTHING",
            params![p],
        )?;
        let root = conn.query_row(
            "SELECT id, path, added_at FROM scan_roots WHERE path = ?1",
            params![p],
            |r| {
                Ok(ScanRoot {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    added_at: r.get(2)?,
                })
            },
        )?;
        Ok(root)
    }

    /// Removes only the scan folder record. Registered projects are never touched.
    pub fn remove_scan_root(&self, id: i64) -> Result<bool, AppError> {
        let conn = self.lock()?;
        let changed = conn.execute("DELETE FROM scan_roots WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    pub fn scan_root_paths(&self) -> Result<Vec<String>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT path FROM scan_roots ORDER BY path")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut paths = Vec::new();
        for row in rows {
            paths.push(row?);
        }
        Ok(paths)
    }

    pub fn registered_paths(&self) -> Result<HashSet<String>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT path FROM projects")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut set = HashSet::new();
        for row in rows {
            set.insert(row?);
        }
        Ok(set)
    }

    /// Registers projects by canonical path. Nothing in the project folders is touched.
    /// Every path is re-validated here; duplicates are reported, never inserted twice.
    pub fn import_paths(&self, paths: &[String]) -> Result<Vec<ImportOutcome>, AppError> {
        if paths.len() > MAX_IMPORT_BATCH {
            return Err(AppError::Invalid(format!("too many projects in one import (max {MAX_IMPORT_BATCH})")));
        }
        let inspected: Vec<(String, Result<scan::Inspected, String>)> = paths
            .iter()
            .map(|p| (p.clone(), scan::inspect_project_dir(p)))
            .collect();

        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut outcomes = Vec::new();
        for (input, result) in inspected {
            match result {
                Err(message) => outcomes.push(ImportOutcome {
                    path: input,
                    status: ImportStatus::Rejected,
                    message: Some(message),
                }),
                Ok(info) => {
                    let changed = tx.execute(
                        "INSERT INTO projects (path, display_name, video_title, is_template)
                         VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT(path) DO NOTHING",
                        params![info.canonical_path, info.folder_name, info.title, info.is_template as i64],
                    )?;
                    outcomes.push(ImportOutcome {
                        path: input,
                        status: if changed == 1 {
                            ImportStatus::Imported
                        } else {
                            ImportStatus::AlreadyRegistered
                        },
                        message: None,
                    });
                }
            }
        }
        tx.commit()?;
        Ok(outcomes)
    }

    pub fn list_projects(&self) -> Result<Vec<Project>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, path, display_name, video_title, description, archived, missing, is_template, added_at
             FROM projects ORDER BY lower(display_name), path",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Project {
                id: r.get(0)?,
                path: r.get(1)?,
                display_name: r.get(2)?,
                video_title: r.get(3)?,
                description: r.get(4)?,
                archived: r.get::<_, i64>(5)? != 0,
                missing: r.get::<_, i64>(6)? != 0,
                is_template: r.get::<_, i64>(7)? != 0,
                added_at: r.get(8)?,
            })
        })?;
        let mut projects = Vec::new();
        for row in rows {
            projects.push(row?);
        }
        Ok(projects)
    }
}

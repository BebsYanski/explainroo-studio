use crate::db::{AppError, Db};
pub mod detail;
pub mod scan;
use rusqlite::params;
use serde::Serialize;
use std::{collections::HashSet, path::Path};

const MAX_IMPORT_BATCH: usize = 5_000;
const MAX_NAME_CHARS: usize = 200;
const MAX_DESCRIPTION_CHARS: usize = 2_000;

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
    pub last_opened_at: Option<String>,
    /// Derived, never stored (ARCHITECTURE section 5).
    pub production: ProductionStatus,
}

/// Production status, kept separate from the lifecycle (active/archived), derived from Studio's
/// stage runs (ARCHITECTURE 5). `Completed`: the latest run succeeded and a successful Verify came
/// after the latest successful final (non-draft) render.
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum ProductionStatus {
    NotStarted,
    InProgress,
    Running,
    Completed,
    Failed,
    Cancelled,
    ReviewRequired,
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

pub(crate) const PROJECT_COLUMNS: &str = "id, path, display_name, video_title, description, archived, missing, is_template, added_at, last_opened_at";

fn map_project(r: &rusqlite::Row<'_>) -> rusqlite::Result<Project> {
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
        last_opened_at: r.get(9)?,
        production: ProductionStatus::NotStarted,
    })
}

/// Production status from the latest production stage run (Estimate and diagnostics excluded).
pub fn production_from_run(status: Option<&str>) -> ProductionStatus {
    match status {
        None => ProductionStatus::NotStarted,
        Some("running") => ProductionStatus::Running,
        Some("findings") => ProductionStatus::ReviewRequired,
        Some("failed" | "unverified") => ProductionStatus::Failed,
        Some("cancelled" | "interrupted") => ProductionStatus::Cancelled,
        Some(_) => ProductionStatus::InProgress,
    }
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
        let canon = dunce::canonicalize(path)
            .map_err(|e| AppError::Invalid(format!("cannot open folder: {e}")))?;
        if !std::fs::symlink_metadata(&canon)?.is_dir() {
            return Err(AppError::Invalid("not a folder".to_string()));
        }
        if canon.parent().is_none() {
            return Err(AppError::Invalid(
                "the filesystem root cannot be a scan folder".to_string(),
            ));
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
            return Err(AppError::Invalid(format!(
                "too many projects in one import (max {MAX_IMPORT_BATCH})"
            )));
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
                        params![
                            info.canonical_path,
                            info.folder_name,
                            info.title,
                            info.is_template as i64
                        ],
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

    /// Lists all projects (archived included; the UI filters). Also refreshes the `missing` flag
    /// from a read-only check of the file system.
    pub fn list_projects(&self) -> Result<Vec<Project>, AppError> {
        self.query_projects(&format!(
            "SELECT {PROJECT_COLUMNS} FROM projects ORDER BY lower(display_name), path"
        ))
    }

    /// Runs a project query and refreshes `missing` for every returned row.
    /// File-system checks run before the database lock is taken, so a slow drive never blocks
    /// other database users.
    pub(crate) fn query_projects(&self, sql: &str) -> Result<Vec<Project>, AppError> {
        self.query_projects_with(sql, &[])
    }

    pub(crate) fn query_projects_with(
        &self,
        sql: &str,
        args: &[&dyn rusqlite::ToSql],
    ) -> Result<Vec<Project>, AppError> {
        let (mut projects, latest) = {
            let conn = self.lock()?;
            let mut stmt = conn.prepare(sql)?;
            let projects = stmt
                .query_map(args, map_project)?
                .collect::<Result<Vec<_>, _>>()?;
            // Latest production stage run per project.
            let mut runs = conn.prepare(
                "SELECT project_id, status FROM runs r
                 WHERE stage LIKE 'stage:%' AND stage <> 'stage:estimate' AND id = (
                     SELECT id FROM runs WHERE project_id = r.project_id
                       AND stage LIKE 'stage:%' AND stage <> 'stage:estimate'
                     ORDER BY started_at DESC, id DESC LIMIT 1)",
            )?;
            let latest: std::collections::HashMap<i64, String> = runs
                .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
                .collect::<Result<_, _>>()?;
            // Projects whose newest successful Verify is newer than their newest successful final render.
            let mut done = conn.prepare(
                "SELECT r.project_id FROM runs r
                 WHERE r.stage = 'stage:render' AND r.status = 'succeeded' AND r.argv_json NOT LIKE '%\"--draft\"%'
                   AND r.started_at = (SELECT max(started_at) FROM runs x WHERE x.project_id = r.project_id
                       AND x.stage = 'stage:render' AND x.status = 'succeeded' AND x.argv_json NOT LIKE '%\"--draft\"%')
                   AND EXISTS (SELECT 1 FROM runs v WHERE v.project_id = r.project_id AND v.stage = 'stage:verify'
                       AND v.status = 'succeeded' AND v.started_at > r.started_at)",
            )?;
            let verified: std::collections::HashSet<i64> = done
                .query_map([], |r| r.get::<_, i64>(0))?
                .collect::<Result<_, _>>()?;
            (projects, (latest, verified))
        };
        let (latest, verified) = latest;
        for p in &mut projects {
            let status = latest.get(&p.id).map(String::as_str);
            p.production = if status == Some("succeeded") && verified.contains(&p.id) {
                ProductionStatus::Completed
            } else {
                production_from_run(status)
            };
        }
        let changed: Vec<(i64, bool)> = projects
            .iter_mut()
            .filter_map(|p| {
                let missing = !detail::is_available(Path::new(&p.path));
                (missing != p.missing).then(|| {
                    p.missing = missing;
                    (p.id, missing)
                })
            })
            .collect();
        if !changed.is_empty() {
            let conn = self.lock()?;
            for (id, missing) in changed {
                conn.execute(
                    "UPDATE projects SET missing = ?1 WHERE id = ?2",
                    params![missing as i64, id],
                )?;
            }
        }
        Ok(projects)
    }

    /// Records that the user opened the project in Studio (used for "recent projects").
    pub fn mark_opened(&self, id: i64) -> Result<(), AppError> {
        let conn = self.lock()?;
        let changed = conn.execute(
            "UPDATE projects SET last_opened_at = strftime('%Y-%m-%d %H:%M:%f', 'now') WHERE id = ?1",
            params![id],
        )?;
        if changed == 0 {
            return Err(AppError::Invalid("project not found".to_string()));
        }
        Ok(())
    }

    pub fn get_project(&self, id: i64) -> Result<Project, AppError> {
        self.query_projects_with(
            &format!("SELECT {PROJECT_COLUMNS} FROM projects WHERE id = ?1"),
            &[&id],
        )?
        .pop()
        .ok_or_else(|| AppError::Invalid("project not found".to_string()))
    }

    /// Display name only. The folder on disk is never renamed.
    pub fn rename_project(&self, id: i64, name: &str) -> Result<Project, AppError> {
        let name = name.trim();
        let chars = name.chars().count();
        if chars == 0 || chars > MAX_NAME_CHARS {
            return Err(AppError::Invalid(format!(
                "name must be 1 to {MAX_NAME_CHARS} characters"
            )));
        }
        if name.chars().any(|c| c.is_control()) {
            return Err(AppError::Invalid(
                "name cannot contain control characters".to_string(),
            ));
        }
        {
            let conn = self.lock()?;
            let changed = conn.execute(
                "UPDATE projects SET display_name = ?1 WHERE id = ?2",
                params![name, id],
            )?;
            if changed == 0 {
                return Err(AppError::Invalid("project not found".to_string()));
            }
        }
        self.get_project(id)
    }

    /// Archive is a flag only. Nothing is deleted.
    pub fn set_archived(&self, id: i64, archived: bool) -> Result<Project, AppError> {
        {
            let conn = self.lock()?;
            let changed = conn.execute(
                "UPDATE projects SET archived = ?1 WHERE id = ?2",
                params![archived as i64, id],
            )?;
            if changed == 0 {
                return Err(AppError::Invalid("project not found".to_string()));
            }
        }
        self.get_project(id)
    }

    pub fn set_description(&self, id: i64, text: &str) -> Result<Project, AppError> {
        let text = text.trim();
        if text.chars().count() > MAX_DESCRIPTION_CHARS {
            return Err(AppError::Invalid(format!(
                "note must be at most {MAX_DESCRIPTION_CHARS} characters"
            )));
        }
        let value: Option<&str> = if text.is_empty() { None } else { Some(text) };
        {
            let conn = self.lock()?;
            let changed = conn.execute(
                "UPDATE projects SET description = ?1 WHERE id = ?2",
                params![value, id],
            )?;
            if changed == 0 {
                return Err(AppError::Invalid("project not found".to_string()));
            }
        }
        self.get_project(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn setup() -> (tempfile::TempDir, Db) {
        let t = tempfile::tempdir().unwrap();
        let db = crate::db::open(&t.path().join("data/studio.db")).unwrap();
        fs::create_dir_all(t.path().join("videos")).unwrap();
        (t, db)
    }

    fn project(dir: &Path) -> String {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("video.json"), r#"{"title":"Demo"}"#).unwrap();
        dir.display().to_string()
    }

    fn status(o: &ImportOutcome) -> &'static str {
        match o.status {
            ImportStatus::Imported => "imported",
            ImportStatus::AlreadyRegistered => "already",
            ImportStatus::Rejected => "rejected",
        }
    }

    #[test]
    fn import_registers_canonical_path_and_prevents_duplicates() {
        let (t, db) = setup();
        let p = project(&t.path().join("videos/demo"));
        let messy = t.path().join("videos/demo/../demo").display().to_string();
        let out = db.import_paths(&[p.clone(), messy]).unwrap();
        assert_eq!(
            out.iter().map(status).collect::<Vec<_>>(),
            vec!["imported", "already"]
        );
        let list = db.list_projects().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].display_name, "demo");
        assert_eq!(list[0].video_title.as_deref(), Some("Demo"));
        assert_eq!(
            list[0].path,
            dunce::canonicalize(&p).unwrap().display().to_string()
        );
    }

    #[cfg(unix)]
    #[test]
    fn import_through_a_symlink_resolves_to_the_same_project() {
        let (t, db) = setup();
        let p = project(&t.path().join("videos/demo"));
        let link = t.path().join("alias");
        std::os::unix::fs::symlink(t.path().join("videos"), &link).unwrap();
        db.import_paths(&[p]).unwrap();
        let out = db
            .import_paths(&[link.join("demo").display().to_string()])
            .unwrap();
        assert_eq!(status(&out[0]), "already");
    }

    #[test]
    fn import_rejects_invalid_folders_without_aborting_the_batch() {
        let (t, db) = setup();
        let good = project(&t.path().join("videos/ok"));
        fs::create_dir_all(t.path().join("videos/empty")).unwrap();
        let out = db
            .import_paths(&[
                "relative".into(),
                t.path().join("videos/empty").display().to_string(),
                good,
            ])
            .unwrap();
        assert_eq!(
            out.iter().map(status).collect::<Vec<_>>(),
            vec!["rejected", "rejected", "imported"]
        );
        assert!(out[1].message.as_deref().unwrap().contains("video.json"));
    }

    #[test]
    fn import_never_modifies_the_project_folder() {
        let (t, db) = setup();
        let dir = t.path().join("videos/demo");
        project(&dir);
        let before: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        let mtime = fs::metadata(dir.join("video.json"))
            .unwrap()
            .modified()
            .unwrap();
        db.import_paths(&[dir.display().to_string()]).unwrap();
        let p = db.list_projects().unwrap().remove(0);
        db.rename_project(p.id, "New name").unwrap();
        db.set_archived(p.id, true).unwrap();
        db.set_description(p.id, "note").unwrap();
        let after: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(before, after);
        assert_eq!(
            fs::metadata(dir.join("video.json"))
                .unwrap()
                .modified()
                .unwrap(),
            mtime
        );
    }

    #[test]
    fn rename_archive_and_note_validate_input() {
        let (t, db) = setup();
        db.import_paths(&[project(&t.path().join("videos/demo"))])
            .unwrap();
        let id = db.list_projects().unwrap()[0].id;

        assert!(db.rename_project(id, "   ").is_err());
        assert!(db.rename_project(id, "a\u{7}b").is_err());
        assert!(
            db.rename_project(id, &"x".repeat(MAX_NAME_CHARS + 1))
                .is_err()
        );
        assert_eq!(
            db.rename_project(id, "  Pretty  ").unwrap().display_name,
            "Pretty"
        );
        assert!(db.rename_project(9999, "x").is_err());

        assert!(db.set_archived(id, true).unwrap().archived);
        assert!(!db.set_archived(id, false).unwrap().archived);

        assert_eq!(
            db.set_description(id, " hi ")
                .unwrap()
                .description
                .as_deref(),
            Some("hi")
        );
        assert_eq!(db.set_description(id, "  ").unwrap().description, None);
        assert!(
            db.set_description(id, &"x".repeat(MAX_DESCRIPTION_CHARS + 1))
                .is_err()
        );
        assert!(db.get_project(9999).is_err());
    }

    #[test]
    fn missing_flag_follows_the_file_system() {
        let (t, db) = setup();
        let dir = t.path().join("videos/demo");
        db.import_paths(&[project(&dir)]).unwrap();
        assert!(!db.list_projects().unwrap()[0].missing);
        fs::rename(&dir, t.path().join("videos/moved")).unwrap();
        assert!(db.list_projects().unwrap()[0].missing);
        fs::rename(t.path().join("videos/moved"), &dir).unwrap();
        assert!(!db.list_projects().unwrap()[0].missing);
    }

    #[test]
    fn scan_roots_are_canonical_unique_and_independent_of_projects() {
        let (t, db) = setup();
        let videos = t.path().join("videos");
        let a = db.add_scan_root(&videos).unwrap();
        let b = db.add_scan_root(&videos.join("../videos")).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(db.list_scan_roots().unwrap().len(), 1);
        assert!(db.add_scan_root(Path::new("/")).is_err());
        assert!(db.add_scan_root(&t.path().join("missing")).is_err());

        db.import_paths(&[project(&videos.join("demo"))]).unwrap();
        assert!(db.remove_scan_root(a.id).unwrap());
        assert!(!db.remove_scan_root(a.id).unwrap());
        assert_eq!(db.list_projects().unwrap().len(), 1);
    }

    #[test]
    fn template_flag_is_stored_on_import() {
        let (t, db) = setup();
        db.import_paths(&[project(&t.path().join("videos/_template"))])
            .unwrap();
        assert!(db.list_projects().unwrap()[0].is_template);
    }

    #[test]
    fn production_status_follows_the_latest_production_run() {
        let (t, db) = setup();
        db.import_paths(&[project(&t.path().join("videos/demo"))])
            .unwrap();
        let id = db.list_projects().unwrap()[0].id;
        let add = |stage: &str, status: &str| {
            db.lock()
                .unwrap()
                .execute(
                    "INSERT INTO runs (project_id, mode, stage, argv_json, status, started_at)
                     VALUES (?1, 'guided', ?2, '[]', ?3, strftime('%Y-%m-%d %H:%M:%f', 'now'))",
                    params![id, stage, status],
                )
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(
            db.get_project(id).unwrap().production,
            ProductionStatus::NotStarted
        );
        add("stage:estimate", "succeeded");
        add("diagnostic:output", "failed");
        assert_eq!(
            db.get_project(id).unwrap().production,
            ProductionStatus::NotStarted,
            "estimate and diagnostics do not count"
        );
        add("stage:voice", "succeeded");
        assert_eq!(
            db.get_project(id).unwrap().production,
            ProductionStatus::InProgress
        );
        add("stage:check", "findings");
        assert_eq!(
            db.list_projects().unwrap()[0].production,
            ProductionStatus::ReviewRequired
        );
        add("stage:voice", "cancelled");
        assert_eq!(
            db.get_project(id).unwrap().production,
            ProductionStatus::Cancelled
        );
        add("stage:voice", "running");
        assert_eq!(
            db.get_project(id).unwrap().production,
            ProductionStatus::Running
        );
        db.lock()
            .unwrap()
            .execute(
                "UPDATE runs SET status = 'succeeded' WHERE status = 'running'",
                [],
            )
            .unwrap();
        add("stage:render", "succeeded");
        assert_eq!(
            db.get_project(id).unwrap().production,
            ProductionStatus::InProgress,
            "rendered, not verified"
        );
        add("stage:verify", "succeeded");
        assert_eq!(
            db.get_project(id).unwrap().production,
            ProductionStatus::Completed
        );
        // A newer final render needs a new Verify.
        add("stage:render", "succeeded");
        assert_eq!(
            db.get_project(id).unwrap().production,
            ProductionStatus::InProgress,
            "re-rendered after verify"
        );
        add("stage:verify", "succeeded");
        assert_eq!(
            db.get_project(id).unwrap().production,
            ProductionStatus::Completed
        );
        db.lock()
            .unwrap()
            .execute(
                "INSERT INTO runs (project_id, mode, stage, argv_json, status, started_at)
                 VALUES (?1, 'guided', 'stage:render', '[\"node\",\"render\",\"--draft\"]', 'succeeded', strftime('%Y-%m-%d %H:%M:%f', 'now'))",
                params![id],
            )
            .unwrap();
        assert_eq!(
            db.get_project(id).unwrap().production,
            ProductionStatus::Completed,
            "a draft does not replace the verified final"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
        add("stage:verify", "failed");
        assert_eq!(
            db.get_project(id).unwrap().production,
            ProductionStatus::Failed
        );
        assert_eq!(
            production_from_run(Some("unverified")),
            ProductionStatus::Failed
        );
    }

    #[test]
    fn oversized_import_batches_are_refused() {
        let (_t, db) = setup();
        let paths = vec!["/x".to_string(); MAX_IMPORT_BATCH + 1];
        assert!(db.import_paths(&paths).is_err());
    }
}

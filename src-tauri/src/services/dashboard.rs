//! Dashboard data. Every number comes from Studio's database or a read-only file-system check.
//! Nothing is estimated or invented: values Studio cannot know yet are reported as untracked.

use crate::db::{AppError, Db};
use crate::services::projects::{PROJECT_COLUMNS, Project};
use serde::Serialize;
use std::{fs, path::Path};

const RECENT_LIMIT: usize = 6;
const MAX_PACKAGE_JSON_BYTES: u64 = 256 * 1024;

#[derive(Serialize, Default, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCounts {
    pub total: usize,
    pub active: usize,
    pub archived: usize,
    pub missing: usize,
    pub templates: usize,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ExplainrooState {
    NotConfigured,
    FolderMissing,
    NotExplainroo,
    Found,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainrooStatus {
    pub path: Option<String>,
    pub state: ExplainrooState,
    pub version: Option<String>,
    pub detail: Option<String>,
}

/// Production history needs the runner (M4/M5). Until then nothing is counted.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductionSummary {
    pub tracked: bool,
    pub runs_recorded: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dashboard {
    pub counts: ProjectCounts,
    pub recently_opened: Vec<Project>,
    pub recently_added: Vec<Project>,
    pub scan_root_count: usize,
    pub explainroo: ExplainrooStatus,
    pub production: ProductionSummary,
}

pub fn counts(projects: &[Project]) -> ProjectCounts {
    ProjectCounts {
        total: projects.len(),
        active: projects.iter().filter(|p| !p.archived).count(),
        archived: projects.iter().filter(|p| p.archived).count(),
        missing: projects.iter().filter(|p| p.missing).count(),
        templates: projects.iter().filter(|p| p.is_template).count(),
    }
}

/// Read-only check of the configured Explainroo folder: `bin/explainroo.js` must exist and
/// `package.json` must name the package `explainroo`. Nothing is executed.
pub fn explainroo_status(configured: Option<&str>) -> ExplainrooStatus {
    let Some(path) = configured.map(str::trim).filter(|p| !p.is_empty()) else {
        return ExplainrooStatus {
            path: None,
            state: ExplainrooState::NotConfigured,
            version: None,
            detail: None,
        };
    };
    let status = |state, version, detail: Option<&str>| ExplainrooStatus {
        path: Some(path.to_string()),
        state,
        version,
        detail: detail.map(str::to_string),
    };
    let dir = Path::new(path);
    if !fs::metadata(dir).map(|m| m.is_dir()).unwrap_or(false) {
        return status(
            ExplainrooState::FolderMissing,
            None,
            Some("folder not found"),
        );
    }
    if !fs::metadata(dir.join("bin/explainroo.js"))
        .map(|m| m.is_file())
        .unwrap_or(false)
    {
        return status(
            ExplainrooState::NotExplainroo,
            None,
            Some("bin/explainroo.js not found in this folder"),
        );
    }
    let pkg = dir.join("package.json");
    let parsed = fs::metadata(&pkg)
        .ok()
        .filter(|m| m.is_file() && m.len() <= MAX_PACKAGE_JSON_BYTES)
        .and_then(|_| fs::read_to_string(&pkg).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    match parsed {
        Some(v) if v.get("name").and_then(|n| n.as_str()) == Some("explainroo") => {
            let version = v
                .get("version")
                .and_then(|n| n.as_str())
                .map(str::to_string);
            status(ExplainrooState::Found, version, None)
        }
        Some(_) => status(
            ExplainrooState::NotExplainroo,
            None,
            Some("package.json does not belong to explainroo"),
        ),
        None => status(
            ExplainrooState::NotExplainroo,
            None,
            Some("package.json is missing or unreadable"),
        ),
    }
}

impl Db {
    pub fn dashboard(&self) -> Result<Dashboard, AppError> {
        let all = self.list_projects()?;
        let recently_opened = self.query_projects(&format!(
            "SELECT {PROJECT_COLUMNS} FROM projects
             WHERE last_opened_at IS NOT NULL AND archived = 0
             ORDER BY last_opened_at DESC LIMIT {RECENT_LIMIT}"
        ))?;
        let recently_added = self.query_projects(&format!(
            "SELECT {PROJECT_COLUMNS} FROM projects WHERE archived = 0
             ORDER BY added_at DESC, id DESC LIMIT {RECENT_LIMIT}"
        ))?;
        let settings = self.all_settings()?;
        Ok(Dashboard {
            counts: counts(&all),
            recently_opened,
            recently_added,
            scan_root_count: self.scan_root_paths()?.len(),
            explainroo: explainroo_status(settings.get("explainroo_path").map(String::as_str)),
            production: ProductionSummary {
                tracked: false,
                runs_recorded: 0,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(dir: &Path) -> String {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("video.json"), "{}").unwrap();
        dir.display().to_string()
    }

    #[test]
    fn empty_database_reports_zeroes_and_no_production_data() {
        let t = tempfile::tempdir().unwrap();
        let db = crate::db::open(&t.path().join("s.db")).unwrap();
        let d = db.dashboard().unwrap();
        assert_eq!(d.counts, ProjectCounts::default());
        assert!(d.recently_opened.is_empty() && d.recently_added.is_empty());
        assert!(!d.production.tracked);
        assert_eq!(d.explainroo.state, ExplainrooState::NotConfigured);
    }

    #[test]
    fn counts_and_recent_lists_reflect_the_database() {
        let t = tempfile::tempdir().unwrap();
        let db = crate::db::open(&t.path().join("s.db")).unwrap();
        let v = t.path().join("videos");
        db.import_paths(&[
            project(&v.join("a")),
            project(&v.join("b")),
            project(&v.join("_template")),
            project(&v.join("gone")),
        ])
        .unwrap();
        let ids: Vec<i64> = db.list_projects().unwrap().iter().map(|p| p.id).collect();
        let by_name = |n: &str| {
            db.list_projects()
                .unwrap()
                .into_iter()
                .find(|p| p.display_name == n)
                .unwrap()
                .id
        };
        db.set_archived(by_name("b"), true).unwrap();
        fs::remove_dir_all(v.join("gone")).unwrap();
        db.mark_opened(by_name("gone")).unwrap();
        db.mark_opened(by_name("a")).unwrap();
        db.mark_opened(by_name("b")).unwrap(); // archived: excluded from recent

        let d = db.dashboard().unwrap();
        assert_eq!(
            d.counts,
            ProjectCounts {
                total: 4,
                active: 3,
                archived: 1,
                missing: 1,
                templates: 1
            }
        );
        let opened: Vec<&str> = d
            .recently_opened
            .iter()
            .map(|p| p.display_name.as_str())
            .collect();
        assert_eq!(opened, vec!["a", "gone"]);
        assert_eq!(d.recently_added.len(), 3);
        assert!(d.recently_opened.iter().any(|p| p.missing));
        assert_eq!(ids.len(), 4);
        assert!(db.mark_opened(99_999).is_err());
    }

    #[test]
    fn explainroo_detection_is_read_only_and_specific() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        assert_eq!(
            explainroo_status(Some("  ")).state,
            ExplainrooState::NotConfigured
        );
        let missing = root.join("nope").display().to_string();
        assert_eq!(
            explainroo_status(Some(&missing)).state,
            ExplainrooState::FolderMissing
        );
        let p = root.display().to_string();
        assert_eq!(
            explainroo_status(Some(&p)).state,
            ExplainrooState::NotExplainroo
        );
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::write(root.join("bin/explainroo.js"), "").unwrap();
        fs::write(root.join("package.json"), r#"{"name":"other"}"#).unwrap();
        assert_eq!(
            explainroo_status(Some(&p)).state,
            ExplainrooState::NotExplainroo
        );
        fs::write(
            root.join("package.json"),
            r#"{"name":"explainroo","version":"0.5.0"}"#,
        )
        .unwrap();
        let s = explainroo_status(Some(&p));
        assert_eq!(s.state, ExplainrooState::Found);
        assert_eq!(s.version.as_deref(), Some("0.5.0"));
    }
}

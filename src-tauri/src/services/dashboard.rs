//! Dashboard data. Every number comes from Studio's database or a read-only file-system check.
//! Nothing is estimated or invented: values Studio cannot know yet are reported as untracked.

use crate::db::{AppError, Db};
use crate::services::environment::{ExplainrooStatus, ToolState, explainroo_status};
use crate::services::projects::{PROJECT_COLUMNS, Project};
use serde::Serialize;

const RECENT_LIMIT: usize = 6;

#[derive(Serialize, Default, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCounts {
    pub total: usize,
    pub active: usize,
    pub archived: usize,
    pub missing: usize,
    pub templates: usize,
}

/// Production counts from Studio's own stage runs. Renders made in a terminal are not counted
/// until Studio reads Explainroo's history for every project (M5.4).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductionSummary {
    pub tracked: bool,
    pub runs_recorded: usize,
    /// Active (not archived) projects per production status.
    pub by_status: std::collections::BTreeMap<String, usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dashboard {
    pub counts: ProjectCounts,
    pub recently_opened: Vec<Project>,
    pub recently_added: Vec<Project>,
    pub scan_root_count: usize,
    pub explainroo: ExplainrooStatus,
    /// Filled by the command layer from the environment report.
    pub dependencies: Vec<DependencyBrief>,
    pub production: ProductionSummary,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyBrief {
    pub id: &'static str,
    pub label: &'static str,
    pub state: ToolState,
    pub required: bool,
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

impl Db {
    /// Production stage runs recorded by Studio (Estimate and diagnostics excluded).
    fn count_stage_runs(&self) -> Result<usize, AppError> {
        let conn = self.lock()?;
        let n: i64 = conn.query_row(
            "SELECT count(*) FROM runs WHERE stage LIKE 'stage:%' AND stage <> 'stage:estimate'",
            [],
            |r| r.get(0),
        )?;
        Ok(n as usize)
    }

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
            dependencies: Vec::new(),
            production: {
                let runs_recorded = self.count_stage_runs()?;
                let mut by_status = std::collections::BTreeMap::new();
                for p in all.iter().filter(|p| !p.archived) {
                    let key = serde_json::to_value(p.production)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_string))
                        .unwrap_or_default();
                    *by_status.entry(key).or_insert(0) += 1;
                }
                ProductionSummary {
                    tracked: runs_recorded > 0,
                    runs_recorded,
                    by_status,
                }
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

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
        assert_eq!(
            d.explainroo.state,
            crate::services::environment::ExplainrooState::NotConfigured
        );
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
}

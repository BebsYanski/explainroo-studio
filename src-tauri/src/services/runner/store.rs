//! Persistence of runs in the `runs` table.

use super::{RunRecord, RunStatus};
use crate::db::{AppError, Db};
use rusqlite::{OptionalExtension, params};

const COLUMNS: &str = "id, project_id, mode, stage, argv_json, status, exit_code, started_at, \
                       finished_at, duration_ms, log_path, log_truncated, summary";

fn map(r: &rusqlite::Row<'_>) -> rusqlite::Result<RunRecord> {
    let argv: String = r.get(4)?;
    let status: String = r.get(5)?;
    Ok(RunRecord {
        id: r.get(0)?,
        project_id: r.get(1)?,
        mode: r.get(2)?,
        stage: r.get(3)?,
        argv: serde_json::from_str(&argv).unwrap_or_default(),
        status: RunStatus::from_db(&status),
        exit_code: r.get(6)?,
        started_at: r.get(7)?,
        finished_at: r.get(8)?,
        duration_ms: r.get(9)?,
        log_path: r.get(10)?,
        log_truncated: r.get::<_, i64>(11)? != 0,
        summary: r.get(12)?,
        cancel_requested: false,
    })
}

pub struct NewRun<'a> {
    pub project_id: i64,
    pub mode: &'a str,
    pub stage: &'a str,
    pub argv: &'a [String],
}

impl Db {
    pub(crate) fn insert_run(&self, run: &NewRun<'_>) -> Result<RunRecord, AppError> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO runs (project_id, mode, stage, argv_json, status, started_at)
             VALUES (?1, ?2, ?3, ?4, 'running', strftime('%Y-%m-%d %H:%M:%f', 'now'))",
            params![
                run.project_id,
                run.mode,
                run.stage,
                serde_json::to_string(run.argv).unwrap_or_else(|_| "[]".into())
            ],
        )?;
        let id = conn.last_insert_rowid();
        Ok(conn.query_row(
            &format!("SELECT {COLUMNS} FROM runs WHERE id = ?1"),
            [id],
            map,
        )?)
    }

    pub(crate) fn set_run_log_path(&self, id: i64, path: &str) -> Result<(), AppError> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE runs SET log_path = ?1 WHERE id = ?2",
            params![path, id],
        )?;
        Ok(())
    }

    /// Records the outcome. Only a row that is still `running` is changed, so a late update can
    /// never overwrite a final state.
    pub(crate) fn finish_run(
        &self,
        id: i64,
        status: RunStatus,
        exit_code: Option<i32>,
        duration_ms: i64,
        log_truncated: bool,
        summary: &str,
    ) -> Result<Option<RunRecord>, AppError> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE runs SET status = ?1, exit_code = ?2, duration_ms = ?3, log_truncated = ?4,
                    summary = ?5, finished_at = strftime('%Y-%m-%d %H:%M:%f', 'now')
             WHERE id = ?6 AND status = 'running'",
            params![
                status.as_db(),
                exit_code,
                duration_ms,
                log_truncated as i64,
                summary,
                id
            ],
        )?;
        Ok(conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM runs WHERE id = ?1"),
                [id],
                map,
            )
            .optional()?)
    }

    pub(crate) fn get_run(&self, id: i64) -> Result<RunRecord, AppError> {
        let conn = self.lock()?;
        conn.query_row(
            &format!("SELECT {COLUMNS} FROM runs WHERE id = ?1"),
            [id],
            map,
        )
        .optional()?
        .ok_or_else(|| AppError::Invalid("run not found".into()))
    }

    pub(crate) fn list_runs(
        &self,
        project_id: i64,
        limit: usize,
    ) -> Result<Vec<RunRecord>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM runs WHERE project_id = ?1 ORDER BY started_at DESC, id DESC LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![project_id, limit.min(500) as i64], map)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Startup recovery: runs left `running` by a previous session (crash, power loss) are
    /// marked `interrupted`. Returns how many rows changed.
    pub(crate) fn mark_stale_runs_interrupted(&self) -> Result<usize, AppError> {
        let conn = self.lock()?;
        Ok(conn.execute(
            "UPDATE runs SET status = 'interrupted',
                    finished_at = strftime('%Y-%m-%d %H:%M:%f', 'now'),
                    summary = 'Studio stopped before this run finished'
             WHERE status = 'running'",
            [],
        )?)
    }
}

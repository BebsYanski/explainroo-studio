use rusqlite::Connection;
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("internal lock error")]
    Lock,
    /// The operation conflicts with work in progress (e.g. a run is already active).
    #[error("{0}")]
    Busy(String),
}

// Tauri commands return errors to the UI as plain readable strings.
impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

/// Numbered migrations. Index 0 is version 1. Never edit an applied migration; append a new one.
const MIGRATIONS: &[&str] = &[
    "CREATE TABLE settings (
        key        TEXT PRIMARY KEY NOT NULL,
        value      TEXT NOT NULL,
        updated_at TEXT NOT NULL DEFAULT (datetime('now'))
    );",
    // Migration 2: scan roots and registered projects.
    // No foreign key links projects to scan_roots, so removing a root can never touch a project.
    "CREATE TABLE scan_roots (
        id       INTEGER PRIMARY KEY,
        path     TEXT NOT NULL UNIQUE,
        added_at TEXT NOT NULL DEFAULT (datetime('now'))
    );
    CREATE TABLE projects (
        id              INTEGER PRIMARY KEY,
        path            TEXT NOT NULL UNIQUE,
        display_name    TEXT NOT NULL,
        video_title     TEXT,
        description     TEXT,
        archived        INTEGER NOT NULL DEFAULT 0,
        missing         INTEGER NOT NULL DEFAULT 0,
        is_template     INTEGER NOT NULL DEFAULT 0,
        added_at        TEXT NOT NULL DEFAULT (datetime('now')),
        last_opened_at  TEXT,
        last_scanned_at TEXT
    );",
    // Migration 3: process runs (ARCHITECTURE section 6.1). Status values are enforced here;
    // 'findings' and 'unverified' are reserved for stage verification (M4.3+).
    "CREATE TABLE runs (
        id                 INTEGER PRIMARY KEY,
        project_id         INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        batch_id           TEXT,
        mode               TEXT NOT NULL CHECK (mode IN ('guided','automatic')),
        stage              TEXT NOT NULL,
        argv_json          TEXT NOT NULL,
        status             TEXT NOT NULL CHECK (status IN
                             ('running','succeeded','failed','findings','cancelled','interrupted','unverified')),
        exit_code          INTEGER,
        started_at         TEXT NOT NULL,
        finished_at        TEXT,
        duration_ms        INTEGER,
        explainroo_version TEXT,
        log_path           TEXT,
        log_truncated      INTEGER NOT NULL DEFAULT 0,
        summary            TEXT
    );
    CREATE INDEX idx_runs_project_stage ON runs(project_id, stage, started_at DESC);
    CREATE INDEX idx_runs_status ON runs(status);",
];

/// Only these settings may be written from the UI.
const ALLOWED_KEYS: &[&str] = &["explainroo_path", "theme", "sidebar_collapsed"];
const MAX_VALUE_LEN: usize = 4096;

/// Keys with a closed set of values are validated here, not trusted from the UI.
fn allowed_values(key: &str) -> Option<&'static [&'static str]> {
    match key {
        "theme" => Some(&["dark", "light", "system"]),
        "sidebar_collapsed" => Some(&["true", "false"]),
        _ => None,
    }
}

/// Handle to Studio's database. Cloning is cheap and shares one connection, so background
/// workers (the runner) can record results; every access is serialised by the mutex.
#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
    path: Arc<PathBuf>,
}

pub fn open(path: &Path) -> Result<Db, AppError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
    migrate(&mut conn)?;
    Ok(Db {
        conn: Arc::new(Mutex::new(conn)),
        path: Arc::new(path.to_path_buf()),
    })
}

fn user_version(conn: &Connection) -> Result<usize, AppError> {
    let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    Ok(v.max(0) as usize)
}

fn migrate(conn: &mut Connection) -> Result<(), AppError> {
    let current = user_version(conn)?;
    if current > MIGRATIONS.len() {
        return Err(AppError::Invalid(format!(
            "database schema version {current} is newer than this app supports ({})",
            MIGRATIONS.len()
        )));
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.execute_batch(&format!("PRAGMA user_version = {};", i + 1))?;
        tx.commit()?;
    }
    Ok(())
}

impl Db {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn lock(&self) -> Result<MutexGuard<'_, Connection>, AppError> {
        self.conn.lock().map_err(|_| AppError::Lock)
    }

    pub fn schema_version(&self) -> Result<usize, AppError> {
        let conn = self.lock()?;
        user_version(&conn)
    }

    pub fn all_settings(&self) -> Result<HashMap<String, String>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut map = HashMap::new();
        for row in rows {
            let (k, v) = row?;
            map.insert(k, v);
        }
        Ok(map)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), AppError> {
        if !ALLOWED_KEYS.contains(&key) {
            return Err(AppError::Invalid(format!("unknown setting: {key}")));
        }
        if let Some(values) = allowed_values(key)
            && !values.contains(&value)
        {
            return Err(AppError::Invalid(format!("invalid value for {key}")));
        }
        if value.len() > MAX_VALUE_LEN {
            return Err(AppError::Invalid("setting value is too long".to_string()));
        }
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, datetime('now'))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')",
            rusqlite::params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> (tempfile::TempDir, Db) {
        let dir = tempfile::tempdir().unwrap();
        let db = open(&dir.path().join("nested/studio.db")).unwrap();
        (dir, db)
    }

    #[test]
    fn fresh_database_reaches_latest_schema() {
        let (_dir, db) = fresh();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len());
        let conn = db.lock().unwrap();
        for table in ["settings", "scan_roots", "projects", "runs"] {
            let n: i64 = conn
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "missing table {table}");
        }
    }

    #[test]
    fn reopening_keeps_data_and_does_not_rerun_migrations() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("studio.db");
        {
            let db = open(&path).unwrap();
            db.set_setting("explainroo_path", "/opt/explainroo")
                .unwrap();
        }
        let db = open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len());
        assert_eq!(
            db.all_settings()
                .unwrap()
                .get("explainroo_path")
                .map(String::as_str),
            Some("/opt/explainroo")
        );
    }

    #[test]
    fn upgrades_a_version_1_database_without_losing_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("studio.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.execute_batch(
                "INSERT INTO settings (key, value) VALUES ('explainroo_path', '/x');
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }
        let db = open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len());
        assert_eq!(db.all_settings().unwrap()["explainroo_path"], "/x");
        assert!(db.list_projects().unwrap().is_empty());
    }

    #[test]
    fn refuses_a_database_from_a_newer_app() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("studio.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("PRAGMA user_version = 999;").unwrap();
        }
        let err = open(&path).err().expect("must refuse newer schema");
        assert!(err.to_string().contains("newer"));
    }

    #[test]
    fn settings_only_accept_known_keys_and_bounded_values() {
        let (_dir, db) = fresh();
        assert!(db.set_setting("not_a_key", "x").is_err());
        assert!(
            db.set_setting("explainroo_path", &"a".repeat(MAX_VALUE_LEN + 1))
                .is_err()
        );
        db.set_setting("explainroo_path", "one").unwrap();
        db.set_setting("explainroo_path", "two").unwrap();
        let all = db.all_settings().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all["explainroo_path"], "two");
    }

    #[test]
    fn ui_preferences_accept_only_known_values() {
        let (_dir, db) = fresh();
        db.set_setting("theme", "dark").unwrap();
        db.set_setting("sidebar_collapsed", "true").unwrap();
        assert!(db.set_setting("theme", "neon").is_err());
        assert!(db.set_setting("sidebar_collapsed", "yes").is_err());
        let all = db.all_settings().unwrap();
        assert_eq!(all["theme"], "dark");
        assert_eq!(all["sidebar_collapsed"], "true");
    }

    #[test]
    fn errors_serialize_as_plain_strings_for_the_ui() {
        let json = serde_json::to_string(&AppError::Invalid("bad input".into())).unwrap();
        assert_eq!(json, "\"bad input\"");
    }
}

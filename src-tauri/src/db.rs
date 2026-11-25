use rusqlite::Connection;
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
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
];

/// Only these settings may be written from the UI.
const ALLOWED_KEYS: &[&str] = &["explainroo_path"];
const MAX_VALUE_LEN: usize = 4096;

pub struct Db {
    conn: Mutex<Connection>,
    path: PathBuf,
}

pub fn open(path: &Path) -> Result<Db, AppError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
    migrate(&mut conn)?;
    Ok(Db {
        conn: Mutex::new(conn),
        path: path.to_path_buf(),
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

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::config::Config;

pub const CONTENT_TEXT: &str = "text";
pub const CONTENT_LINK: &str = "link";
pub const CONTENT_HTML: &str = "html";
pub const CONTENT_IMAGE: &str = "image";

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A clipboard history entry, serialized to the frontend. Image payloads are
/// fetched separately via `get_item_image` (they can be large).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItem {
    pub id: String,
    pub content_type: String,
    pub plain_text: Option<String>,
    pub html_content: Option<String>,
    pub created_at: i64,
    pub size_bytes: i64,
}

pub struct NewItem {
    pub id: String,
    pub content_type: String,
    pub plain_text: Option<String>,
    pub html_content: Option<String>,
    pub image_data: Option<Vec<u8>>,
    pub created_at: i64,
    pub size_bytes: i64,
    pub content_hash: String,
}

/// Shared SQLite connection. WAL + busy_timeout make single-connection
/// contention between the poller and IPC commands safe.
#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        Ok(Self(Arc::new(Mutex::new(conn))))
    }

    pub fn init(&self) -> Result<(), String> {
        let conn = self.0.lock().unwrap();
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| e.to_string())?;
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(|e| e.to_string())?;
        conn.busy_timeout(std::time::Duration::from_millis(5000))
            .map_err(|e| e.to_string())?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS clipboard_items (
                id           TEXT PRIMARY KEY,
                content_type TEXT NOT NULL,
                plain_text   TEXT,
                html_content TEXT,
                image_data   BLOB,
                created_at   INTEGER NOT NULL,
                size_bytes   INTEGER NOT NULL,
                content_hash TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_items_created ON clipboard_items(created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_items_hash ON clipboard_items(content_hash);
            CREATE TABLE IF NOT EXISTS settings (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );",
        )
        .map_err(|e| e.to_string())
    }

    /// Insert a new item, or if the same `content_hash` already exists, bump it
    /// to the top (update `created_at`). Returns `true` when a row was inserted
    /// or bumped, `false` when it was a pure no-op.
    pub fn insert_or_bump(&self, item: &NewItem) -> Result<bool, String> {
        let conn = self.0.lock().unwrap();
        let existing: Option<String> = conn
            .query_row(
                "SELECT id FROM clipboard_items WHERE content_hash = ?1",
                params![item.content_hash],
                |r| r.get(0),
            )
            .ok();
        match existing {
            Some(_) => {
                conn.execute(
                    "UPDATE clipboard_items SET created_at = ?1, size_bytes = ?2
                     WHERE content_hash = ?3",
                    params![item.created_at, item.size_bytes, item.content_hash],
                )
                .map_err(|e| e.to_string())?;
                Ok(true)
            }
            None => {
                conn.execute(
                    "INSERT INTO clipboard_items
                     (id, content_type, plain_text, html_content, image_data, created_at, size_bytes, content_hash)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        item.id,
                        item.content_type,
                        item.plain_text,
                        item.html_content,
                        item.image_data,
                        item.created_at,
                        item.size_bytes,
                        item.content_hash,
                    ],
                )
                .map_err(|e| e.to_string())?;
                Ok(true)
            }
        }
    }

    /// Most recent items, newest first.
    pub fn get_items(&self, limit: u64, offset: u64) -> Result<Vec<ClipboardItem>, String> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT id, content_type, plain_text, html_content, created_at, size_bytes
                 FROM clipboard_items ORDER BY created_at DESC LIMIT ?1 OFFSET ?2",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit, offset], row_to_item)
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    /// SQL substring search (used by the "exact" search mode). LIKE wildcards
    /// in the query are escaped so user input is matched literally.
    pub fn search_items(&self, q: &str, limit: u64, offset: u64) -> Result<Vec<ClipboardItem>, String> {
        let escaped = q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        let conn = self.0.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT id, content_type, plain_text, html_content, created_at, size_bytes
                 FROM clipboard_items
                 WHERE plain_text LIKE ?1 ESCAPE '\\'
                 ORDER BY created_at DESC LIMIT ?2 OFFSET ?3",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![pattern, limit, offset], row_to_item)
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_item(&self, id: &str) -> Result<Option<ClipboardItem>, String> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT id, content_type, plain_text, html_content, created_at, size_bytes
                 FROM clipboard_items WHERE id = ?1",
            )
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![id], row_to_item)
            .map_err(|e| e.to_string())?;
        rows.next().transpose().map_err(|e| e.to_string())
    }

    pub fn get_item_image(&self, id: &str) -> Result<Option<Vec<u8>>, String> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT image_data FROM clipboard_items WHERE id = ?1")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![id], |r| r.get::<_, Option<Vec<u8>>>(0))
            .map_err(|e| e.to_string())?;
        rows.next().transpose().map_err(|e| e.to_string())?
            .ok_or_else(|| "item not found".into())
    }

    pub fn get_hash(&self, id: &str) -> Result<Option<String>, String> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT content_hash FROM clipboard_items WHERE id = ?1")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.next().transpose().map_err(|e| e.to_string())
    }

    pub fn delete_item(&self, id: &str) -> Result<(), String> {
        let conn = self.0.lock().unwrap();
        conn.execute("DELETE FROM clipboard_items WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_all(&self) -> Result<(), String> {
        let conn = self.0.lock().unwrap();
        conn.execute("DELETE FROM clipboard_items", [])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Enforce retention / storage / item-count budgets. A value of 0 means
    /// "no limit" for that dimension.
    pub fn cleanup(&self, cfg: &Config) -> Result<(), String> {
        let conn = self.0.lock().unwrap();
        if cfg.max_retention_days > 0 {
            let cutoff = now_ms() - (cfg.max_retention_days as i64) * 86_400_000;
            conn.execute(
                "DELETE FROM clipboard_items WHERE created_at < ?1",
                params![cutoff],
            )
            .map_err(|e| e.to_string())?;
        }
        if cfg.max_storage_mb > 0 {
            let budget = (cfg.max_storage_mb as i64) * 1_000_000;
            loop {
                let size: i64 = conn
                    .query_row(
                        "SELECT COALESCE(SUM(size_bytes), 0) FROM clipboard_items",
                        [],
                        |r| r.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                if size <= budget {
                    break;
                }
                let removed = conn
                    .execute(
                        "DELETE FROM clipboard_items
                         WHERE id = (SELECT id FROM clipboard_items ORDER BY created_at ASC LIMIT 1)",
                        [],
                    )
                    .map_err(|e| e.to_string())?;
                if removed == 0 {
                    break;
                }
            }
        }
        if cfg.max_items > 0 {
            conn.execute(
                "DELETE FROM clipboard_items WHERE id NOT IN (
                     SELECT id FROM (
                         SELECT id FROM clipboard_items ORDER BY created_at DESC LIMIT ?1
                     )
                 )",
                params![cfg.max_items],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT value FROM settings WHERE key = ?1")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![key], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.next().transpose().map_err(|e| e.to_string())
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.0.lock().unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn row_to_item(row: &rusqlite::Row) -> rusqlite::Result<ClipboardItem> {
    Ok(ClipboardItem {
        id: row.get(0)?,
        content_type: row.get(1)?,
        plain_text: row.get(2)?,
        html_content: row.get(3)?,
        created_at: row.get(4)?,
        size_bytes: row.get(5)?,
    })
}

use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// XDG-compliant directories used by Notava Linux.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub artwork_cache_dir: PathBuf,
    pub music_dir: PathBuf,
    pub db_path: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let config_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from(".config"))
            .join("notava");
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from(".local/share"))
            .join("notava");
        let cache_dir = dirs::cache_dir()
            .unwrap_or_else(|| PathBuf::from(".cache"))
            .join("notava");
        let artwork_cache_dir = cache_dir.join("art");
        let music_dir = dirs::audio_dir()
            .unwrap_or_else(|| PathBuf::from("Music"))
            .join("Notava");
        let db_path = data_dir.join("notava.db");
        Self {
            config_dir,
            data_dir,
            cache_dir,
            artwork_cache_dir,
            music_dir,
            db_path,
        }
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            &self.config_dir,
            &self.data_dir,
            &self.cache_dir,
            &self.artwork_cache_dir,
            &self.music_dir,
        ] {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("failed to create directory {}", dir.display()))?;
        }
        Ok(())
    }
}

/// Persisted SQLite database (WAL mode) for settings, history, and future caches.
#[derive(Clone)]
pub struct AppDb {
    conn: Arc<Mutex<Connection>>,
}

impl AppDb {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("failed to open SQLite database at {}", path.display()))?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<()> {
        let conn = self.conn.lock().expect("db lock poisoned");
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY NOT NULL,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS search_history (
                query TEXT PRIMARY KEY NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS schema_meta (
                version INTEGER PRIMARY KEY NOT NULL
            );
            INSERT OR IGNORE INTO schema_meta(version) VALUES (1);
            "#,
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock().ok()?;
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get::<_, String>(0),
        )
        .ok()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock poisoned");
        conn.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        match self.get_setting(key).as_deref() {
            Some("true") | Some("1") => true,
            Some("false") | Some("0") => false,
            _ => default,
        }
    }

    pub fn set_bool(&self, key: &str, value: bool) -> Result<()> {
        self.set_setting(key, if value { "true" } else { "false" })
    }

    pub fn get_f64(&self, key: &str, default: f64) -> f64 {
        self.get_setting(key)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(default)
    }

    pub fn set_f64(&self, key: &str, value: f64) -> Result<()> {
        self.set_setting(key, &format!("{value:.3}"))
    }

    pub fn push_search_history(&self, query: &str) -> Result<()> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let conn = self.conn.lock().expect("db lock poisoned");
        conn.execute(
            "INSERT INTO search_history(query, updated_at) VALUES (?1, ?2)
             ON CONFLICT(query) DO UPDATE SET updated_at = excluded.updated_at",
            params![trimmed, now],
        )?;
        conn.execute(
            "DELETE FROM search_history WHERE query NOT IN (
                 SELECT query FROM search_history ORDER BY updated_at DESC LIMIT 30
             )",
            [],
        )?;
        Ok(())
    }

    pub fn recent_searches(&self, limit: usize) -> Vec<String> {
        let Ok(conn) = self.conn.lock() else {
            return Vec::new();
        };
        let Ok(mut stmt) =
            conn.prepare("SELECT query FROM search_history ORDER BY updated_at DESC LIMIT ?1")
        else {
            return Vec::new();
        };
        stmt.query_map(params![limit as i64], |row| row.get::<_, String>(0))
            .ok()
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_search_history_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let db = AppDb::open(&dir.path().join("notava.db")).unwrap();

        assert!(db.get_bool("minimize_to_tray", true));
        db.set_bool("minimize_to_tray", false).unwrap();
        assert!(!db.get_bool("minimize_to_tray", true));

        db.set_setting("language", "tr").unwrap();
        assert_eq!(db.get_setting("language").as_deref(), Some("tr"));

        db.set_f64("volume", 72.5).unwrap();
        assert!((db.get_f64("volume", 100.0) - 72.5).abs() < 0.01);

        db.push_search_history("Hüsnü Arkan").unwrap();
        db.push_search_history("Radiohead").unwrap();
        let recent = db.recent_searches(10);
        assert_eq!(recent.len(), 2);
        assert!(recent.contains(&"Radiohead".to_string()));
        assert!(recent.contains(&"Hüsnü Arkan".to_string()));
    }
}

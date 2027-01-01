use crate::models::{DownloadedTrack, LocalPlaylist, NotavaBackup, ReplayStats, Song};
use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use std::collections::{BTreeMap, HashMap};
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
    pub cookie_path: PathBuf,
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
        let cookie_path = config_dir.join("session.cookie");
        Self {
            config_dir,
            data_dir,
            cache_dir,
            artwork_cache_dir,
            music_dir,
            db_path,
            cookie_path,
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

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Persisted SQLite database (WAL mode) for settings, library, history, downloads,
/// local tracks, AI caches, and queue persistence.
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

            CREATE TABLE IF NOT EXISTS liked_songs (
                video_id TEXT PRIMARY KEY NOT NULL,
                song_json TEXT NOT NULL,
                liked_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS local_playlists (
                id TEXT PRIMARY KEY NOT NULL,
                title TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS local_playlist_tracks (
                playlist_id TEXT NOT NULL,
                position INTEGER NOT NULL,
                video_id TEXT NOT NULL,
                song_json TEXT NOT NULL,
                PRIMARY KEY (playlist_id, position),
                FOREIGN KEY (playlist_id) REFERENCES local_playlists(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS play_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                video_id TEXT NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                artist_id TEXT,
                album_id TEXT,
                thumbnail_url TEXT,
                duration_secs INTEGER,
                song_json TEXT NOT NULL DEFAULT '',
                played_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS downloads (
                video_id TEXT PRIMARY KEY NOT NULL,
                song_json TEXT NOT NULL,
                file_path TEXT NOT NULL,
                size_bytes INTEGER NOT NULL,
                downloaded_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS local_tracks (
                path TEXT PRIMARY KEY NOT NULL,
                song_json TEXT NOT NULL,
                mtime INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ai_cache (
                cache_key TEXT PRIMARY KEY NOT NULL,
                kind TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS schema_meta (
                version INTEGER PRIMARY KEY NOT NULL
            );
            INSERT OR IGNORE INTO schema_meta(version) VALUES (2);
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

    pub fn delete_setting(&self, key: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock poisoned");
        conn.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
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
        let now = unix_now();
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

    pub fn clear_search_history(&self) -> Result<()> {
        let conn = self.conn.lock().expect("db lock poisoned");
        conn.execute("DELETE FROM search_history", [])?;
        Ok(())
    }

    // --- Liked Songs ---

    pub fn is_song_liked(&self, video_id: &str) -> bool {
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        conn.query_row(
            "SELECT 1 FROM liked_songs WHERE video_id = ?1",
            params![video_id],
            |_| Ok(true),
        )
        .unwrap_or(false)
    }

    pub fn set_song_liked(&self, song: &Song, liked: bool) -> Result<()> {
        let conn = self.conn.lock().expect("db lock poisoned");
        if liked {
            let json = serde_json::to_string(song)?;
            conn.execute(
                "INSERT INTO liked_songs(video_id, song_json, liked_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(video_id) DO UPDATE SET song_json = excluded.song_json, liked_at = excluded.liked_at",
                params![song.video_id, json, unix_now()],
            )?;
        } else {
            conn.execute(
                "DELETE FROM liked_songs WHERE video_id = ?1",
                params![song.video_id],
            )?;
        }
        Ok(())
    }

    pub fn list_liked_songs(&self) -> Vec<Song> {
        let Ok(conn) = self.conn.lock() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare("SELECT song_json FROM liked_songs ORDER BY liked_at DESC")
        else {
            return Vec::new();
        };
        stmt.query_map([], |row| row.get::<_, String>(0))
            .ok()
            .map(|rows| {
                rows.filter_map(Result::ok)
                    .filter_map(|s| serde_json::from_str::<Song>(&s).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    // --- Local Playlists ---

    pub fn create_local_playlist(&self, title: &str, description: &str) -> Result<LocalPlaylist> {
        let now = unix_now();
        let id = format!("local-pl-{now}-{}", (title.len() * 31) % 9973);
        let conn = self.conn.lock().expect("db lock poisoned");
        conn.execute(
            "INSERT INTO local_playlists(id, title, description, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)",
            params![id, title.trim(), description.trim(), now],
        )?;
        Ok(LocalPlaylist {
            id,
            title: title.trim().to_string(),
            description: description.trim().to_string(),
            track_count: 0,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn list_local_playlists(&self) -> Vec<LocalPlaylist> {
        let Ok(conn) = self.conn.lock() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT p.id, p.title, p.description, p.created_at, p.updated_at,
                    (SELECT COUNT(*) FROM local_playlist_tracks t WHERE t.playlist_id = p.id)
             FROM local_playlists p ORDER BY p.updated_at DESC",
        ) else {
            return Vec::new();
        };
        stmt.query_map([], |row| {
            Ok(LocalPlaylist {
                id: row.get(0)?,
                title: row.get(1)?,
                description: row.get(2)?,
                created_at: row.get(3)?,
                updated_at: row.get(4)?,
                track_count: row.get::<_, i64>(5)?.max(0) as usize,
            })
        })
        .ok()
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }

    pub fn get_local_playlist_tracks(&self, playlist_id: &str) -> Vec<Song> {
        let Ok(conn) = self.conn.lock() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT song_json FROM local_playlist_tracks WHERE playlist_id = ?1 ORDER BY position ASC",
        ) else {
            return Vec::new();
        };
        stmt.query_map(params![playlist_id], |row| row.get::<_, String>(0))
            .ok()
            .map(|rows| {
                rows.filter_map(Result::ok)
                    .filter_map(|s| serde_json::from_str::<Song>(&s).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn add_song_to_local_playlist(&self, playlist_id: &str, song: &Song) -> Result<()> {
        let conn = self.conn.lock().expect("db lock poisoned");
        let next_pos: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM local_playlist_tracks WHERE playlist_id = ?1",
                params![playlist_id],
                |row| row.get(0),
            )
            .unwrap_or(0);
        let json = serde_json::to_string(song)?;
        conn.execute(
            "INSERT INTO local_playlist_tracks(playlist_id, position, video_id, song_json)
             VALUES (?1, ?2, ?3, ?4)",
            params![playlist_id, next_pos, song.video_id, json],
        )?;
        conn.execute(
            "UPDATE local_playlists SET updated_at = ?2 WHERE id = ?1",
            params![playlist_id, unix_now()],
        )?;
        Ok(())
    }

    pub fn delete_local_playlist(&self, playlist_id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock poisoned");
        conn.execute(
            "DELETE FROM local_playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
        )?;
        conn.execute(
            "DELETE FROM local_playlists WHERE id = ?1",
            params![playlist_id],
        )?;
        Ok(())
    }

    // --- Play History & Replay ---

    pub fn record_play(&self, song: &Song) -> Result<()> {
        let conn = self.conn.lock().expect("db lock poisoned");
        let json = serde_json::to_string(song)?;
        conn.execute(
            "INSERT INTO play_history(video_id, title, artist, artist_id, album_id, thumbnail_url, duration_secs, song_json, played_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                song.video_id,
                song.title,
                song.artist,
                song.artist_id,
                song.album_id,
                song.thumbnail_url,
                song.duration_secs.map(|d| d as i64),
                json,
                unix_now(),
            ],
        )?;
        conn.execute(
            "DELETE FROM play_history WHERE id NOT IN (
                 SELECT id FROM play_history ORDER BY played_at DESC LIMIT 2000
             )",
            [],
        )?;
        Ok(())
    }

    pub fn recent_plays(&self, limit: usize) -> Vec<Song> {
        let Ok(conn) = self.conn.lock() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT song_json, video_id, title, artist, artist_id, album_id, thumbnail_url, duration_secs
             FROM play_history ORDER BY played_at DESC LIMIT ?1",
        ) else {
            return Vec::new();
        };
        let mut seen = std::collections::HashSet::new();
        stmt.query_map(params![(limit * 3) as i64], |row| {
            let json: String = row.get(0)?;
            if let Ok(song) = serde_json::from_str::<Song>(&json) {
                return Ok(song);
            }
            Ok(Song {
                video_id: row.get(1)?,
                title: row.get(2)?,
                artist: row.get(3)?,
                artist_id: row.get(4)?,
                album_id: row.get(5)?,
                album_name: None,
                thumbnail_url: row.get(6)?,
                duration_text: None,
                duration_secs: row.get::<_, Option<i64>>(7)?.map(|v| v.max(0) as u64),
                is_explicit: false,
                is_video: false,
                local_path: None,
            })
        })
        .ok()
        .map(|rows| {
            rows.filter_map(Result::ok)
                .filter(|s| seen.insert(s.video_id.clone()))
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
    }

    pub fn replay_stats(&self) -> ReplayStats {
        let Ok(conn) = self.conn.lock() else {
            return ReplayStats::default();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT song_json, video_id, title, artist, artist_id, album_id, thumbnail_url, duration_secs, played_at
             FROM play_history ORDER BY played_at DESC",
        ) else {
            return ReplayStats::default();
        };

        let mut total_plays = 0u64;
        let mut total_seconds = 0u64;
        let mut song_counts: HashMap<String, (Song, u64)> = HashMap::new();
        let mut artist_counts: HashMap<String, (Option<String>, u64)> = HashMap::new();
        let mut recent_plays = Vec::new();

        let rows = stmt.query_map([], |row| {
            let json: String = row.get(0)?;
            let played_at: i64 = row.get(8)?;
            let song = serde_json::from_str::<Song>(&json).unwrap_or_else(|_| Song {
                video_id: row.get(1).unwrap_or_default(),
                title: row.get(2).unwrap_or_default(),
                artist: row.get(3).unwrap_or_default(),
                artist_id: row.get(4).ok().flatten(),
                album_id: row.get(5).ok().flatten(),
                album_name: None,
                thumbnail_url: row.get(6).ok().flatten(),
                duration_text: None,
                duration_secs: row
                    .get::<_, Option<i64>>(7)
                    .ok()
                    .flatten()
                    .map(|v| v.max(0) as u64),
                is_explicit: false,
                is_video: false,
                local_path: None,
            });
            Ok((song, played_at))
        });

        if let Ok(iter) = rows {
            for item in iter.filter_map(Result::ok) {
                let (song, ts) = item;
                total_plays += 1;
                total_seconds += song.duration_secs.unwrap_or(210);
                if recent_plays.len() < 30 {
                    recent_plays.push((song.clone(), ts));
                }
                let entry = song_counts
                    .entry(song.video_id.clone())
                    .or_insert_with(|| (song.clone(), 0));
                entry.1 += 1;
                if !song.artist.trim().is_empty() {
                    let a_entry = artist_counts
                        .entry(song.artist.clone())
                        .or_insert_with(|| (song.artist_id.clone(), 0));
                    a_entry.1 += 1;
                    if a_entry.0.is_none() && song.artist_id.is_some() {
                        a_entry.0 = song.artist_id.clone();
                    }
                }
            }
        }

        let mut top_songs: Vec<(Song, u64)> = song_counts.into_values().collect();
        top_songs.sort_by_key(|a| std::cmp::Reverse(a.1));
        top_songs.truncate(20);

        let mut top_artists: Vec<(String, Option<String>, u64)> = artist_counts
            .into_iter()
            .map(|(name, (aid, count))| (name, aid, count))
            .collect();
        top_artists.sort_by_key(|a| std::cmp::Reverse(a.2));
        top_artists.truncate(15);

        ReplayStats {
            total_plays,
            total_seconds,
            top_songs,
            top_artists,
            recent_plays,
        }
    }

    // --- Downloads ---

    pub fn record_download(&self, song: &Song, file_path: &Path, size_bytes: u64) -> Result<()> {
        let conn = self.conn.lock().expect("db lock poisoned");
        let mut stored = song.clone();
        stored.local_path = Some(file_path.to_path_buf());
        let json = serde_json::to_string(&stored)?;
        conn.execute(
            "INSERT INTO downloads(video_id, song_json, file_path, size_bytes, downloaded_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(video_id) DO UPDATE SET song_json = excluded.song_json,
               file_path = excluded.file_path, size_bytes = excluded.size_bytes,
               downloaded_at = excluded.downloaded_at",
            params![
                song.video_id,
                json,
                file_path.to_string_lossy().into_owned(),
                size_bytes as i64,
                unix_now(),
            ],
        )?;
        Ok(())
    }

    pub fn get_download_path(&self, video_id: &str) -> Option<PathBuf> {
        let conn = self.conn.lock().ok()?;
        let p: String = conn
            .query_row(
                "SELECT file_path FROM downloads WHERE video_id = ?1",
                params![video_id],
                |row| row.get(0),
            )
            .ok()?;
        let path = PathBuf::from(p);
        path.is_file().then_some(path)
    }

    pub fn list_downloads(&self) -> Vec<DownloadedTrack> {
        let Ok(conn) = self.conn.lock() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT song_json, file_path, size_bytes, downloaded_at FROM downloads ORDER BY downloaded_at DESC",
        ) else {
            return Vec::new();
        };
        stmt.query_map([], |row| {
            let json: String = row.get(0)?;
            let path: String = row.get(1)?;
            let size: i64 = row.get(2)?;
            let ts: i64 = row.get(3)?;
            Ok((json, PathBuf::from(path), size.max(0) as u64, ts))
        })
        .ok()
        .map(|rows| {
            rows.filter_map(Result::ok)
                .filter_map(|(json, file_path, size_bytes, downloaded_at)| {
                    if !file_path.is_file() {
                        return None;
                    }
                    let mut song: Song = serde_json::from_str(&json).ok()?;
                    song.local_path = Some(file_path.clone());
                    Some(DownloadedTrack {
                        song,
                        file_path,
                        size_bytes,
                        downloaded_at,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
    }

    pub fn delete_download(&self, video_id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock poisoned");
        conn.execute(
            "DELETE FROM downloads WHERE video_id = ?1",
            params![video_id],
        )?;
        Ok(())
    }

    // --- Local Music Tracks ---

    pub fn replace_local_tracks(&self, tracks: &[(Song, i64)]) -> Result<()> {
        let conn = self.conn.lock().expect("db lock poisoned");
        conn.execute("DELETE FROM local_tracks", [])?;
        for (song, mtime) in tracks {
            if let Some(ref p) = song.local_path {
                let json = serde_json::to_string(song)?;
                conn.execute(
                    "INSERT OR REPLACE INTO local_tracks(path, song_json, mtime) VALUES (?1, ?2, ?3)",
                    params![p.to_string_lossy().into_owned(), json, mtime],
                )?;
            }
        }
        Ok(())
    }

    pub fn list_local_tracks(&self) -> Vec<Song> {
        let Ok(conn) = self.conn.lock() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare("SELECT song_json FROM local_tracks ORDER BY path ASC")
        else {
            return Vec::new();
        };
        stmt.query_map([], |row| row.get::<_, String>(0))
            .ok()
            .map(|rows| {
                rows.filter_map(Result::ok)
                    .filter_map(|s| serde_json::from_str::<Song>(&s).ok())
                    .filter(|s| s.local_path.as_ref().map(|p| p.is_file()).unwrap_or(false))
                    .collect()
            })
            .unwrap_or_default()
    }

    // --- AI Cache ---

    pub fn get_ai_cache(&self, cache_key: &str) -> Option<String> {
        let conn = self.conn.lock().ok()?;
        conn.query_row(
            "SELECT payload_json FROM ai_cache WHERE cache_key = ?1",
            params![cache_key],
            |row| row.get(0),
        )
        .ok()
    }

    pub fn set_ai_cache(&self, cache_key: &str, kind: &str, payload_json: &str) -> Result<()> {
        let conn = self.conn.lock().expect("db lock poisoned");
        conn.execute(
            "INSERT INTO ai_cache(cache_key, kind, payload_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(cache_key) DO UPDATE SET kind = excluded.kind,
               payload_json = excluded.payload_json, updated_at = excluded.updated_at",
            params![cache_key, kind, payload_json, unix_now()],
        )?;
        Ok(())
    }

    // --- Queue State Persistence ---

    pub fn save_queue_json(&self, json: &str) -> Result<()> {
        self.set_setting("persisted_queue", json)
    }

    pub fn load_queue_json(&self) -> Option<String> {
        self.get_setting("persisted_queue")
    }

    // --- Portable Notava Backup JSON ---

    pub fn export_backup_json(&self) -> Result<String> {
        let liked_songs = self.list_liked_songs();
        let playlists_meta = self.list_local_playlists();
        let local_playlists = playlists_meta
            .into_iter()
            .map(|pl| {
                let tracks = self.get_local_playlist_tracks(&pl.id);
                (pl, tracks)
            })
            .collect();
        let play_history = self.replay_stats().recent_plays;
        let mut settings = BTreeMap::new();
        for key in [
            "language",
            "theme_mode",
            "reduce_animations",
            "eq_enabled",
            "eq_bands",
            "eq_balance",
            "loudness_norm",
            "ai_provider",
            "ai_model",
            "ai_base_url",
            "local_folders",
        ] {
            if let Some(v) = self.get_setting(key) {
                settings.insert(key.to_string(), v);
            }
        }
        let backup = NotavaBackup {
            version: 1,
            exported_at: unix_now(),
            liked_songs,
            local_playlists,
            play_history,
            settings,
        };
        Ok(serde_json::to_string_pretty(&backup)?)
    }

    pub fn import_backup_json(&self, raw: &str) -> Result<usize> {
        let backup: NotavaBackup =
            serde_json::from_str(raw).context("invalid Notava backup JSON")?;
        let mut count = 0usize;
        for song in &backup.liked_songs {
            if self.set_song_liked(song, true).is_ok() {
                count += 1;
            }
        }
        for (pl, tracks) in &backup.local_playlists {
            if let Ok(created) = self.create_local_playlist(&pl.title, &pl.description) {
                for t in tracks {
                    let _ = self.add_song_to_local_playlist(&created.id, t);
                    count += 1;
                }
            }
        }
        for (song, _ts) in &backup.play_history {
            let _ = self.record_play(song);
        }
        for (k, v) in &backup.settings {
            let _ = self.set_setting(k, v);
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_song(id: &str, title: &str, artist: &str) -> Song {
        Song {
            video_id: id.into(),
            title: title.into(),
            artist: artist.into(),
            artist_id: Some("UC123".into()),
            album_id: None,
            album_name: None,
            thumbnail_url: None,
            duration_text: Some("3:30".into()),
            duration_secs: Some(210),
            is_explicit: false,
            is_video: false,
            local_path: None,
        }
    }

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
        db.clear_search_history().unwrap();
        assert!(db.recent_searches(10).is_empty());
    }

    #[test]
    fn library_replay_and_backup_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let db = AppDb::open(&dir.path().join("notava.db")).unwrap();
        let s = sample_song("abcdefghijk", "Test Song", "Test Artist");

        assert!(!db.is_song_liked(&s.video_id));
        db.set_song_liked(&s, true).unwrap();
        assert!(db.is_song_liked(&s.video_id));
        assert_eq!(db.list_liked_songs().len(), 1);

        let pl = db.create_local_playlist("Favorites", "Best").unwrap();
        db.add_song_to_local_playlist(&pl.id, &s).unwrap();
        assert_eq!(db.get_local_playlist_tracks(&pl.id).len(), 1);

        db.record_play(&s).unwrap();
        db.record_play(&s).unwrap();
        let stats = db.replay_stats();
        assert_eq!(stats.total_plays, 2);
        assert_eq!(stats.total_seconds, 420);
        assert_eq!(stats.top_songs[0].1, 2);

        let json = db.export_backup_json().unwrap();
        let db2 = AppDb::open(&dir.path().join("notava2.db")).unwrap();
        let imported = db2.import_backup_json(&json).unwrap();
        assert!(imported >= 2);
        assert!(db2.is_song_liked(&s.video_id));
        assert_eq!(db2.list_local_playlists().len(), 1);
    }
}

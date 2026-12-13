//! The SQLite media index: schema, lookups and writes.
//!
//! Tables (plain SQLite types, so the seeder can copy them into Postgres as is):
//! - `media_assets`: one row per file, keyed by `media_path` as `ads.media_path` stores it.
//! - `media_frames`: one row per described video frame.
//! - `media_index_meta`: key and value pairs (model, prompt version, frame step, frame width).

use crate::Result;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS media_assets (
    media_path TEXT PRIMARY KEY NOT NULL,
    brand_dir TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('image', 'video')),
    sha256 TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    duration_ms INTEGER,
    frame_count INTEGER NOT NULL,
    model TEXT NOT NULL,
    prompt_version TEXT NOT NULL,
    summary TEXT,
    facts_json TEXT,
    input_tokens INTEGER NOT NULL,
    output_tokens INTEGER NOT NULL,
    complete INTEGER NOT NULL CHECK (complete IN (0, 1))
);
CREATE TABLE IF NOT EXISTS media_frames (
    media_path TEXT NOT NULL,
    t_ms INTEGER NOT NULL,
    reasons TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    summary TEXT,
    on_screen_text_json TEXT,
    facts_json TEXT NOT NULL,
    model TEXT NOT NULL,
    prompt_version TEXT NOT NULL,
    input_tokens INTEGER NOT NULL,
    output_tokens INTEGER NOT NULL,
    PRIMARY KEY (media_path, t_ms)
);
CREATE TABLE IF NOT EXISTS media_index_meta (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);
";

/// An open media index.
#[derive(Debug)]
pub struct Store {
    conn: Connection,
}

/// One finished asset row.
#[derive(Debug, Clone)]
pub struct AssetRow<'a> {
    /// Path as `ads.media_path` stores it.
    pub media_path: &'a str,
    /// First folder under `media/` (the brand).
    pub brand_dir: &'a str,
    /// `image` or `video`.
    pub kind: &'a str,
    /// File hash.
    pub sha256: &'a str,
    /// File size.
    pub bytes: u64,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Video length.
    pub duration_ms: Option<u64>,
    /// Frames described (0 for images).
    pub frame_count: usize,
    /// Vision model.
    pub model: &'a str,
    /// Prompt version.
    pub prompt_version: &'a str,
    /// One-sentence summary (images).
    pub summary: Option<&'a str>,
    /// Full facts JSON (images).
    pub facts_json: Option<&'a str>,
    /// Prompt tokens spent on this asset and its frames.
    pub input_tokens: u64,
    /// Completion tokens spent on this asset and its frames.
    pub output_tokens: u64,
}

/// One described frame.
#[derive(Debug, Clone)]
pub struct FrameRow<'a> {
    /// Path of the video.
    pub media_path: &'a str,
    /// Timestamp in milliseconds.
    pub t_ms: u64,
    /// Comma-separated reasons (`step`, `segment_start`, `segment_end`).
    pub reasons: &'a str,
    /// Hash of the video file.
    pub sha256: &'a str,
    /// One-sentence summary.
    pub summary: Option<&'a str>,
    /// `on_screen_text` as JSON.
    pub on_screen_text_json: Option<&'a str>,
    /// Full facts JSON.
    pub facts_json: &'a str,
    /// Vision model.
    pub model: &'a str,
    /// Prompt version.
    pub prompt_version: &'a str,
    /// Prompt tokens.
    pub input_tokens: u64,
    /// Completion tokens.
    pub output_tokens: u64,
}

impl Store {
    /// Opens or creates the index and its tables.
    ///
    /// # Arguments
    /// * `path` - SQLite file; parent folders are created.
    ///
    /// # Errors
    /// [`crate::MediaError::Io`] or [`crate::MediaError::Sqlite`].
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    /// Tells whether an asset is indexed completely with this hash, model and prompt version.
    ///
    /// # Errors
    /// [`crate::MediaError::Sqlite`].
    pub fn is_current(
        &self,
        media_path: &str,
        sha256: &str,
        model: &str,
        prompt_version: &str,
    ) -> Result<bool> {
        let found = self
            .conn
            .query_row(
                "SELECT 1 FROM media_assets WHERE media_path = ?1 AND sha256 = ?2 AND model = ?3
                 AND prompt_version = ?4 AND complete = 1",
                params![media_path, sha256, model, prompt_version],
                |_| Ok(()),
            )
            .optional()?;
        Ok(found.is_some())
    }

    /// Tells whether one frame is stored for this hash, model and prompt version.
    ///
    /// # Errors
    /// [`crate::MediaError::Sqlite`].
    pub fn has_frame(
        &self,
        media_path: &str,
        t_ms: u64,
        sha256: &str,
        model: &str,
        prompt_version: &str,
    ) -> Result<bool> {
        let found = self
            .conn
            .query_row(
                "SELECT 1 FROM media_frames WHERE media_path = ?1 AND t_ms = ?2 AND sha256 = ?3
                 AND model = ?4 AND prompt_version = ?5",
                params![media_path, t_ms as i64, sha256, model, prompt_version],
                |_| Ok(()),
            )
            .optional()?;
        Ok(found.is_some())
    }

    /// Sums the tokens already stored for one video's frames.
    ///
    /// # Errors
    /// [`crate::MediaError::Sqlite`].
    pub fn frame_tokens(&self, media_path: &str) -> Result<(u64, u64)> {
        let (i, o): (i64, i64) = self.conn.query_row(
            "SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0) FROM media_frames
             WHERE media_path = ?1",
            params![media_path],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok((i as u64, o as u64))
    }

    /// Removes frames of a video that belong to an older hash, model or prompt version.
    ///
    /// # Errors
    /// [`crate::MediaError::Sqlite`].
    pub fn drop_stale_frames(
        &self,
        media_path: &str,
        sha256: &str,
        model: &str,
        prompt_version: &str,
    ) -> Result<()> {
        self.conn.execute(
            "DELETE FROM media_frames WHERE media_path = ?1 AND NOT (sha256 = ?2 AND model = ?3 AND prompt_version = ?4)",
            params![media_path, sha256, model, prompt_version],
        )?;
        Ok(())
    }

    /// Writes or replaces one frame row.
    ///
    /// # Errors
    /// [`crate::MediaError::Sqlite`].
    pub fn put_frame(&self, f: &FrameRow<'_>) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO media_frames VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                f.media_path,
                f.t_ms as i64,
                f.reasons,
                f.sha256,
                f.summary,
                f.on_screen_text_json,
                f.facts_json,
                f.model,
                f.prompt_version,
                f.input_tokens as i64,
                f.output_tokens as i64
            ],
        )?;
        Ok(())
    }

    /// Writes or replaces one asset row and marks it complete.
    ///
    /// # Errors
    /// [`crate::MediaError::Sqlite`].
    pub fn put_asset(&self, a: &AssetRow<'_>) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO media_assets VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 1)",
            params![
                a.media_path,
                a.brand_dir,
                a.kind,
                a.sha256,
                a.bytes as i64,
                a.width,
                a.height,
                a.duration_ms.map(|d| d as i64),
                a.frame_count as i64,
                a.model,
                a.prompt_version,
                a.summary,
                a.facts_json,
                a.input_tokens as i64,
                a.output_tokens as i64
            ],
        )?;
        Ok(())
    }

    /// Sets one metadata value.
    ///
    /// # Errors
    /// [`crate::MediaError::Sqlite`].
    pub fn put_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO media_index_meta VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    /// Counts rows in `media_assets` and `media_frames`.
    ///
    /// # Errors
    /// [`crate::MediaError::Sqlite`].
    pub fn counts(&self) -> Result<(u64, u64)> {
        let a: i64 =
            self.conn
                .query_row("SELECT count(*) FROM media_assets WHERE complete = 1", [], |r| {
                    r.get(0)
                })?;
        let f: i64 = self
            .conn
            .query_row("SELECT count(*) FROM media_frames", [], |r| r.get(0))?;
        Ok((a as u64, f as u64))
    }
}

//! Facts about the campaign images and videos, stored in a SQLite media index.
//!
//! `build-media-index` scans `dataset/media`, plans video frames at every second and every
//! segment boundary, asks a vision model to describe each image or frame, and writes the answers
//! to `code/media_index/media_index.sqlite`. The seeder copies that file into Postgres.
//!
//! Exports:
//! - [`scan`]: finds assets and hashes them.
//! - [`plan`]: video frame timestamps.
//! - [`ffmpeg`]: probes media and extracts JPEG frames.
//! - [`vision`]: the [`vision::Describer`] trait and the OpenAI-compatible client.
//! - [`store`]: the SQLite schema and writes.
//! - [`build`]: the indexing loop.
//! - [`MediaError`]: errors of this crate.

pub mod build;
pub mod ffmpeg;
pub mod plan;
pub mod scan;
pub mod store;
pub mod vision;

/// Default location of the media index, relative to the repository root.
pub const DEFAULT_INDEX_PATH: &str = "code/media_index/media_index.sqlite";

/// Version of the prompts; a change re-indexes every asset.
pub const PROMPT_VERSION: &str = "v1";

/// Errors of the media crate.
#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    /// File system failure.
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    /// SQLite failure.
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// HTTP failure talking to the vision model.
    #[error("http: {0}")]
    Http(#[from] reqwest::Error),
    /// JSON encode or decode failure.
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    /// ffmpeg or ffprobe failed or printed something unexpected.
    #[error("ffmpeg: {0}")]
    Ffmpeg(String),
    /// The vision model answered with an unusable reply.
    #[error("vision model: {0}")]
    Vision(String),
}

/// Result alias using [`MediaError`].
pub type Result<T> = std::result::Result<T, MediaError>;

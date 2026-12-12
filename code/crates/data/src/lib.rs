//! Access to the kickoff dataset.
//!
//! Lists the source tables and seeds Postgres from them (task #4). Task #5 adds cutoff-aware
//! case bundles from Postgres or straight from the SQLite files.
//!
//! Exports:
//! - [`SQLITE_SOURCES`]: the SQLite files and the table each one holds.
//! - [`sqlite_path`]: path of one source file inside the dataset folder.
//! - [`MEDIA_INDEX_PATH`]: default path of the media index.
//! - [`model`]: typed dataset rows.
//! - [`load`]: the in-memory [`load::Dataset`] from the files or from Postgres.
//! - [`bundle`]: the per-case [`bundle::CaseBundle`] with cutoff visibility flags.
//! - [`read`]: typed tables from SQLite, CSV and the briefs.
//! - [`seed`]: copies the sources into a Postgres schema.

pub mod bundle;
pub mod load;
pub mod model;
pub mod read;
pub mod seed;

use std::path::{Path, PathBuf};

/// SQLite source files in `dataset/`; each holds one table of the same name.
pub const SQLITE_SOURCES: [&str; 8] = [
    "ab_tests",
    "ad_limits",
    "ads",
    "case_scopes",
    "delivery_report",
    "outcome_reports",
    "secondary_reports",
    "video_segment_metrics",
];

/// Default media index file, relative to the repository root.
pub const MEDIA_INDEX_PATH: &str = "code/media_index/media_index.sqlite";

/// Returns the path of a SQLite source file.
///
/// # Arguments
/// * `dataset_dir` - the dataset folder.
/// * `table` - a name from [`SQLITE_SOURCES`].
///
/// # Returns
/// `<dataset_dir>/<table>.sqlite`.
pub fn sqlite_path(dataset_dir: &Path, table: &str) -> PathBuf {
    dataset_dir.join(format!("{table}.sqlite"))
}

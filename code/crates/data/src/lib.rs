//! Access to the kickoff dataset.
//!
//! Lists the source tables, and from tasks #4 and #5 seeds Postgres and builds cutoff-aware
//! case bundles from Postgres or straight from the SQLite files.
//!
//! Exports:
//! - [`SQLITE_SOURCES`]: the SQLite files and the table each one holds.
//! - [`sqlite_path`]: path of one source file inside the dataset folder.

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

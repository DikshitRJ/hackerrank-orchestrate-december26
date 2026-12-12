//! The published output contract for `output.csv`.
//!
//! Holds the column header and, from task #17, the typed JSON column records and the CSV writer.
//!
//! Exports:
//! - [`HEADER`]: the eight output columns in order.
//! - [`read_header`]: reads the header row of a CSV file.

use std::path::Path;

/// Output columns, in the order the contract and `dataset/output.csv` give them.
pub const HEADER: [&str; 8] = [
    "case_id",
    "allocations_json",
    "unallocated_budget_usd",
    "decision_metrics_json",
    "creative_recommendations_json",
    "comparisons_json",
    "evidence_refs_json",
    "rationale",
];

/// Reads the header row of a CSV file.
///
/// # Arguments
/// * `path` - CSV file to read.
///
/// # Returns
/// The column names in file order.
///
/// # Errors
/// Returns a [`csv::Error`] when the file cannot be opened or parsed.
pub fn read_header(path: &Path) -> Result<Vec<String>, csv::Error> {
    let mut reader = csv::Reader::from_path(path)?;
    Ok(reader.headers()?.iter().map(str::to_owned).collect())
}

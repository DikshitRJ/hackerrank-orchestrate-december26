//! The deterministic core: evidence resolution, allocation and analyses.
//!
//! Exports:
//! - [`evidence`]: per (ad, scope) metrics from the authoritative reports at the cutoff.
//! - [`solve`]: the greedy, one-block and full-budget-alternative solvers.
//! - [`ab`]: completed comparisons, proposed-test cost and timing, video segment rates.
//! - [`Status`]: metric status values of the output contract.

pub mod ab;
pub mod evidence;
pub mod solve;

use serde::Serialize;

/// Status of a metric value at the cutoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Settled by the cutoff.
    Confirmed,
    /// Still expected.
    Pending,
    /// No usable value (missing report or zero denominator).
    Unavailable,
    /// Covers part of the measurement window.
    PartialWindow,
    /// From a forecast.
    Projected,
}

impl Status {
    /// Returns the contract string.
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Confirmed => "confirmed",
            Status::Pending => "pending",
            Status::Unavailable => "unavailable",
            Status::PartialWindow => "partial_window",
            Status::Projected => "projected",
        }
    }
}

//! Run metrics, thresholds and the plan-diff release gate.
//!
//! Exports: `cli`.

use anyhow::Result;

/// Runs a `campaign-ops monitor` command.
///
/// # Errors
/// Always, until the monitor task implements it.
pub async fn cli(args: Vec<String>) -> Result<()> {
    anyhow::bail!("monitor {args:?}: not implemented yet")
}

//! Thompson-sampling budget recommendations.
//!
//! Exports: `cli`.

use anyhow::Result;

/// Runs a `campaign-ops bandit` command.
///
/// # Errors
/// Always, until the bandit task implements it.
pub async fn cli(args: Vec<String>) -> Result<()> {
    anyhow::bail!("bandit {args:?}: not implemented yet")
}

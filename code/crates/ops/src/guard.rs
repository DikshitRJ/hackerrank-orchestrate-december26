//! Spend policy, approval queue, dry run and kill switch.
//!
//! Exports: `cli`.

use anyhow::Result;

/// Runs a `campaign-ops guard` command.
///
/// # Errors
/// Always, until the guard task implements it.
pub async fn cli(args: Vec<String>) -> Result<()> {
    anyhow::bail!("guard {args:?}: not implemented yet")
}

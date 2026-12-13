//! Review queue for trace flags and the golden set.
//!
//! Exports: `cli`.

use anyhow::Result;

/// Runs a `campaign-ops flags` command.
///
/// # Errors
/// Always, until the flags task implements it.
pub async fn cli(args: Vec<String>) -> Result<()> {
    anyhow::bail!("flags {args:?}: not implemented yet")
}

//! Content-hash media watcher, optional OCR and speech-to-text.
//!
//! Exports: `cli`.

use anyhow::Result;

/// Runs a `campaign-ops media` command.
///
/// # Errors
/// Always, until the media task implements it.
pub async fn cli(args: Vec<String>) -> Result<()> {
    anyhow::bail!("media {args:?}: not implemented yet")
}

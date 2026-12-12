//! File recordings of decision-model replies, so replay runs ask the same questions offline.
//!
//! Each reply body is stored as `<dir>/<cache_key>.json`, next to the LLM recordings.

use ca_core::{Error, Result};
use ca_decide::{DecisionCache, Request};
use std::path::PathBuf;

/// A [`DecisionCache`] over a folder of JSON files.
#[derive(Debug, Clone)]
pub struct FileDecisionCache {
    dir: PathBuf,
}

impl FileDecisionCache {
    /// Creates the cache over `dir` (created on the first write).
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }
}

impl DecisionCache for FileDecisionCache {
    async fn get(&self, key: &str) -> Result<Option<String>> {
        match std::fs::read_to_string(self.dir.join(format!("{key}.json"))) {
            Ok(s) => Ok(Some(s)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::Other(format!("decision recording: {e}"))),
        }
    }

    async fn put(&self, key: &str, _request: &Request, body: &str) -> Result<()> {
        std::fs::create_dir_all(&self.dir).map_err(|e| Error::Other(format!("decision recording: {e}")))?;
        std::fs::write(self.dir.join(format!("{key}.json")), body)
            .map_err(|e| Error::Other(format!("decision recording: {e}")))
    }
}

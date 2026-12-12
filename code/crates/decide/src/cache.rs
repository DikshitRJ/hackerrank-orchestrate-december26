//! Cache hook for decision responses.
//!
//! The client looks up every batch before it calls the model and stores each fresh reply.
//! The store crate implements [`DecisionCache`] over Postgres; replay reads the same entries.
//!
//! Imports: `ca_core` (errors), `sha2` (keys).
//! Exports: [`DecisionCache`], [`NoCache`], [`MemoryCache`], [`cache_key`].
//! Functions: [`cache_key`] hashes one request.

use crate::Request;
use ca_core::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

/// Storage for raw response bodies, keyed by [`cache_key`].
pub trait DecisionCache: Send + Sync {
    /// Returns the stored body for `key`, or `None`.
    ///
    /// # Errors
    /// When the storage cannot be read.
    fn get(&self, key: &str) -> impl Future<Output = Result<Option<String>>> + Send;

    /// Stores the body the model returned for `request`.
    ///
    /// # Errors
    /// When the storage cannot be written.
    fn put(&self, key: &str, request: &Request, body: &str) -> impl Future<Output = Result<()>> + Send;
}

/// A cache that never holds anything.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoCache;

impl DecisionCache for NoCache {
    async fn get(&self, _key: &str) -> Result<Option<String>> {
        Ok(None)
    }

    async fn put(&self, _key: &str, _request: &Request, _body: &str) -> Result<()> {
        Ok(())
    }
}

/// An in-process cache for tests and single runs.
#[derive(Debug, Default)]
pub struct MemoryCache(Mutex<HashMap<String, String>>);

impl DecisionCache for Arc<MemoryCache> {
    async fn get(&self, key: &str) -> Result<Option<String>> {
        let map = self.0.lock().map_err(|e| Error::Other(e.to_string()))?;
        Ok(map.get(key).cloned())
    }

    async fn put(&self, key: &str, _request: &Request, body: &str) -> Result<()> {
        let mut map = self.0.lock().map_err(|e| Error::Other(e.to_string()))?;
        map.insert(key.to_owned(), body.to_owned());
        Ok(())
    }
}

/// Hashes the model, state and questions of a request.
///
/// # Arguments
/// * `request` - one batch as it goes on the wire.
///
/// # Returns
/// The SHA-256 of the request JSON in lower-case hex.
///
/// # Errors
/// When the request cannot be serialized.
pub fn cache_key(request: &Request) -> Result<String> {
    let json = serde_json::to_vec(request).map_err(|e| Error::Other(e.to_string()))?;
    Ok(Sha256::digest(json).iter().map(|b| format!("{b:02x}")).collect())
}

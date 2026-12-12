//! Record and replay of model responses in `cache.model_responses`.
//!
//! The key is a SHA-256 of provider, model and request body with sorted object keys.
//! Live mode always calls the model and records the answer. Replay mode only reads.
//!
//! Imports: `ca_core` (model mode), `serde_json` (request body), `sha2` (hash), `sqlx` (Postgres).
//! Exports: [`ModelRequest`], [`CachedResponse`], [`ResponseCache`].
//! Functions: `ModelRequest::hash`, `ResponseCache::new`, `get`, `put`, `respond`.

use crate::StoreError;
use ca_core::config::ModelMode;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgPool;

/// Everything that decides a model's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRequest {
    /// Provider name.
    pub provider: String,
    /// Model name.
    pub model: String,
    /// Request body, including messages, parameters and tool definitions.
    pub body: Value,
}

impl ModelRequest {
    /// Returns the hex SHA-256 cache key. Object key order does not change it.
    pub fn hash(&self) -> String {
        let mut text = String::new();
        canonical(
            &Value::Array(vec![
                self.provider.clone().into(),
                self.model.clone().into(),
                self.body.clone(),
            ]),
            &mut text,
        );
        Sha256::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
}

/// Writes JSON with sorted object keys.
fn canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            out.push('{');
            for (key, item) in entries {
                out.push_str(&Value::from(key.as_str()).to_string());
                out.push(':');
                canonical(item, out);
                out.push(',');
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for item in items {
                canonical(item, out);
                out.push(',');
            }
            out.push(']');
        }
        scalar => out.push_str(&scalar.to_string()),
    }
}

/// A model response and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedResponse {
    /// Response body exactly as recorded.
    pub bytes: Vec<u8>,
    /// Cache key of the request.
    pub request_hash: String,
    /// `true` when read from the cache.
    pub cached: bool,
}

/// Response cache bound to one model mode.
#[derive(Debug, Clone)]
pub struct ResponseCache {
    pool: PgPool,
    mode: ModelMode,
}

impl ResponseCache {
    /// Wraps a pool of a role that may read, and in live mode write, the `cache` schema.
    pub fn new(pool: PgPool, mode: ModelMode) -> Self {
        Self { pool, mode }
    }

    /// Returns the recorded bytes of a request hash, or `None`.
    ///
    /// # Errors
    /// [`StoreError::Postgres`] on a database failure.
    pub async fn get(&self, request_hash: &str) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT response_bytes FROM cache.model_responses WHERE request_hash = $1")
                .bind(request_hash)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    /// Records the response of a request, replacing an earlier one.
    ///
    /// # Returns
    /// The request hash.
    ///
    /// # Errors
    /// [`StoreError::Postgres`] on a database failure.
    pub async fn put(&self, request: &ModelRequest, response: &[u8]) -> Result<String, StoreError> {
        let hash = request.hash();
        sqlx::query(
            "INSERT INTO cache.model_responses (request_hash, provider, model, request, response_bytes) \
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (request_hash) DO UPDATE \
             SET response_bytes = EXCLUDED.response_bytes, created_at = now()",
        )
        .bind(&hash)
        .bind(&request.provider)
        .bind(&request.model)
        .bind(&request.body)
        .bind(response)
        .execute(&self.pool)
        .await?;
        Ok(hash)
    }

    /// Answers a request according to the mode.
    ///
    /// # Arguments
    /// * `request` - the model request.
    /// * `call` - performs the live call; replay mode never runs it.
    ///
    /// # Returns
    /// The response bytes.
    ///
    /// # Errors
    /// [`StoreError::CacheMiss`] in replay mode without a recording, the error of `call`, or
    /// [`StoreError::Postgres`].
    pub async fn respond<F, Fut>(&self, request: &ModelRequest, call: F) -> Result<CachedResponse, StoreError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<Vec<u8>, StoreError>>,
    {
        match self.mode {
            ModelMode::Live => {
                let bytes = call().await?;
                let request_hash = self.put(request, &bytes).await?;
                Ok(CachedResponse {
                    bytes,
                    request_hash,
                    cached: false,
                })
            }
            ModelMode::Replay => {
                let request_hash = request.hash();
                match self.get(&request_hash).await? {
                    Some(bytes) => Ok(CachedResponse {
                        bytes,
                        request_hash,
                        cached: true,
                    }),
                    None => Err(StoreError::CacheMiss {
                        provider: request.provider.clone(),
                        model: request.model.clone(),
                        request_hash,
                    }),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hash_ignores_key_order_and_covers_the_model() {
        let request = |model: &str, body: Value| ModelRequest {
            provider: "p".into(),
            model: model.into(),
            body,
        };
        let a = request("m", serde_json::from_str(r#"{"a":1,"b":2}"#).unwrap_or_default());
        let b = request("m", serde_json::from_str(r#"{"b":2,"a":1}"#).unwrap_or_default());
        assert_eq!(a.hash(), b.hash());
        assert_ne!(a.hash(), request("n", json!({"a": 1, "b": 2})).hash());
    }
}

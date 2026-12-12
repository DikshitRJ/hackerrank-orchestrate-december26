//! Run records and the model response cache in Postgres.
//!
//! Holds the migrations of the `run`, `cache` and `eval` schemas, run logging and record and
//! replay of model responses. Trace and usage exports come in task #16.
//!
//! Imports: `ca_core` (model mode), `sqlx` (Postgres and migrations), `thiserror` (errors).
//!
//! Exports:
//! - [`migrate`]: creates or updates the schemas.
//! - [`log`]: [`Store`], [`RunId`], [`ModelCall`].
//! - [`cache`]: [`ResponseCache`], [`ModelRequest`], [`CachedResponse`].
//! - [`StoreError`]: every failure of this crate.

pub mod cache;
pub mod log;

pub use cache::{CachedResponse, ModelRequest, ResponseCache};
pub use log::{ModelCall, RunId, Store};

use sqlx::PgPool;

/// Errors of the store.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// Postgres failure.
    #[error("postgres: {0}")]
    Postgres(#[from] sqlx::Error),
    /// A migration failed.
    #[error("migration: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    /// Replay mode found no recorded response.
    #[error("replay cache miss for {provider}/{model}, request {request_hash}")]
    CacheMiss {
        /// Provider of the request.
        provider: String,
        /// Model of the request.
        model: String,
        /// Hash that has no entry.
        request_hash: String,
    },
    /// The live model call failed.
    #[error("model call: {0}")]
    Model(String),
}

/// Creates or updates the `run`, `cache` and `eval` schemas. A second call changes nothing.
///
/// # Arguments
/// * `pool` - pool of the owner role.
///
/// # Errors
/// [`StoreError::Migrate`] when a migration fails or an applied one has changed.
pub async fn migrate(pool: &PgPool) -> Result<(), StoreError> {
    sqlx::migrate!("./migrations").run(pool).await?;
    Ok(())
}

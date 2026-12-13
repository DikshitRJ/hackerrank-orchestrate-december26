//! Durable job queue in `ops.jobs`.
//!
//! Imports: `sqlx`. Exports: `enqueue`, `cli`.

use anyhow::Result;
use sqlx::PgPool;

/// Queues a job unless an open job (queued or running) has the same kind and key.
///
/// # Arguments
/// * `pool` - the database.
/// * `kind` - the job kind, for example `replan` or `index_media`.
/// * `key` - the idempotency key, for example a case ID or a media path with its hash.
/// * `payload` - the job's arguments.
///
/// # Returns
/// The new job's ID, or `None` when an open job with the key exists.
///
/// # Errors
/// When the insert fails.
pub async fn enqueue(
    pool: &PgPool,
    kind: &str,
    key: &str,
    payload: &serde_json::Value,
) -> Result<Option<i64>> {
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO ops.jobs (kind, idem_key, payload) VALUES ($1, $2, $3)
         ON CONFLICT (kind, idem_key) WHERE status IN ('queued', 'running') DO NOTHING RETURNING id",
    )
    .bind(kind)
    .bind(key)
    .bind(payload)
    .fetch_optional(pool)
    .await?;
    Ok(id)
}

/// Runs a `campaign-ops queue` command.
///
/// # Errors
/// Always, until the queue task implements it.
pub async fn cli(args: Vec<String>) -> Result<()> {
    anyhow::bail!("queue {args:?}: not implemented yet")
}

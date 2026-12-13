//! Connection to Postgres and the idempotent `ops` schema runner.
//!
//! Every file in `migrations/` uses `CREATE ... IF NOT EXISTS`, so the files can run in any order
//! and on every start. The `ops` schema is separate from the agent's `run`, `eval` and `cache`
//! schemas, which `sqlx::migrate!` in `ca-store` manages.
//!
//! Imports: `sqlx`. Exports: `connect`, `migrate`, `MIGRATIONS`.

use anyhow::{Context, Result};
use sqlx::PgPool;

/// The schema files, one per module, in run order.
pub const MIGRATIONS: [(&str, &str); 4] = [
    ("queue", include_str!("../migrations/queue.sql")),
    ("guard", include_str!("../migrations/guard.sql")),
    ("flags", include_str!("../migrations/flags.sql")),
    ("media", include_str!("../migrations/media.sql")),
];

/// Connects to the database named by `DATABASE_URL`.
///
/// # Errors
/// When `DATABASE_URL` is unset or the server refuses the connection.
pub async fn connect() -> Result<PgPool> {
    let url = std::env::var("DATABASE_URL").context("DATABASE_URL is not set")?;
    let pool = PgPool::connect(&url)
        .await
        .context("cannot connect to Postgres")?;
    Ok(pool)
}

/// Creates the `ops` schema and every module's tables when they are missing.
///
/// # Errors
/// When a schema file fails.
pub async fn migrate(pool: &PgPool) -> Result<()> {
    sqlx::raw_sql("CREATE SCHEMA IF NOT EXISTS ops")
        .execute(pool)
        .await?;
    for (name, sql) in MIGRATIONS {
        sqlx::raw_sql(sql)
            .execute(pool)
            .await
            .with_context(|| format!("ops schema file {name}.sql failed"))?;
    }
    Ok(())
}

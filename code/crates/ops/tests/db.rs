//! Checks that the `ops` schema runner is idempotent.
//!
//! Needs `DATABASE_URL`; skips otherwise. Functions: `the_schema_runs_twice_and_a_key_queues_once`.

/// Runs the schema twice and queues one job twice with the same key.
#[tokio::test]
async fn the_schema_runs_twice_and_a_key_queues_once() -> anyhow::Result<()> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        eprintln!("skipped: DATABASE_URL is not set");
        return Ok(());
    };
    let pool = sqlx::PgPool::connect(&url).await?;
    ca_ops::db::migrate(&pool).await?;
    ca_ops::db::migrate(&pool).await?;
    let key = format!(
        "db-test-{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    );
    let v = serde_json::json!({});
    let first = ca_ops::queue::enqueue(&pool, "test", &key, &v).await?;
    let second = ca_ops::queue::enqueue(&pool, "test", &key, &v).await?;
    assert!(first.is_some());
    assert!(second.is_none());
    Ok(())
}

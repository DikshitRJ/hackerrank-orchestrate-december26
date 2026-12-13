//! Integration tests of the durable job queue.
//!
//! Database tests need `DATABASE_URL` and skip otherwise. Each test uses its own job kind, so
//! tests run in parallel. Two ignored tests print the numbers in `docs/production/queue.md`.
//!
//! Imports: `ca_ops::queue`, `sqlx`, `tokio`. Functions: `pool`, `unique`, the tests.

use ca_ops::queue;
use serde_json::json;
use sqlx::PgPool;
use std::collections::BTreeSet;
use std::path::Path;

/// One schema run per test process: parallel `CREATE ... IF NOT EXISTS` can collide.
static SCHEMA: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Connects and creates the schema, or returns `None` when `DATABASE_URL` is unset.
async fn pool() -> anyhow::Result<Option<PgPool>> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        eprintln!("skipped: DATABASE_URL is not set");
        return Ok(None);
    };
    let pool = PgPool::connect(&url).await?;
    let _guard = SCHEMA.lock().await;
    ca_ops::db::migrate(&pool).await?;
    Ok(Some(pool))
}

/// Returns a job kind that no other test or run uses.
fn unique(name: &str) -> String {
    let nanos = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0);
    format!("t-{name}-{}-{nanos}", std::process::id())
}

/// Reads the status of a job.
async fn status(pool: &PgPool, id: i64) -> anyhow::Result<String> {
    Ok(sqlx::query_scalar("SELECT status FROM ops.jobs WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await?)
}

/// Scenario: a duplicate job is not queued twice, also while the first one runs.
#[tokio::test]
async fn a_duplicate_job_is_not_queued_twice() -> anyhow::Result<()> {
    let Some(pool) = pool().await? else {
        return Ok(());
    };
    let kind = unique("dup");
    let v = json!({});
    assert!(queue::enqueue(&pool, &kind, "case_1", &v).await?.is_some());
    assert!(queue::enqueue(&pool, &kind, "case_1", &v).await?.is_none());
    assert!(queue::claim(&pool, &[&kind]).await?.is_some());
    assert!(queue::enqueue(&pool, &kind, "case_1", &v).await?.is_none());
    Ok(())
}

/// Scenario: a failed job is retried after a delay, then fails for good.
#[tokio::test]
async fn a_failed_job_is_retried_with_backoff() -> anyhow::Result<()> {
    let Some(pool) = pool().await? else {
        return Ok(());
    };
    let kind = unique("retry");
    let Some(id) = queue::enqueue(&pool, &kind, "k", &json!({})).await? else {
        anyhow::bail!("not queued");
    };
    sqlx::query("UPDATE ops.jobs SET max_attempts = 2 WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await?;

    assert!(queue::claim(&pool, &[&kind]).await?.is_some());
    queue::fail(&pool, id, "boom").await?;
    assert_eq!(status(&pool, id).await?, "queued");
    assert!(queue::claim(&pool, &[&kind]).await?.is_none(), "no delay");
    let delay: i32 = sqlx::query_scalar(
        "SELECT extract(epoch FROM run_after - updated_at)::int FROM ops.jobs WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await?;
    assert_eq!(i64::from(delay), queue::BACKOFF_BASE_SECS * 2);

    sqlx::query("UPDATE ops.jobs SET run_after = now() WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await?;
    let again = queue::claim(&pool, &[&kind]).await?;
    assert_eq!(again.map(|j| j.attempts), Some(2));
    queue::fail(&pool, id, "boom").await?;
    assert_eq!(status(&pool, id).await?, "failed");
    Ok(())
}

/// A job of a worker that died goes back to the queue.
#[tokio::test]
async fn a_dead_workers_job_is_recovered() -> anyhow::Result<()> {
    let Some(pool) = pool().await? else {
        return Ok(());
    };
    let kind = unique("stale");
    queue::enqueue(&pool, &kind, "k", &json!({})).await?;
    assert!(queue::claim(&pool, &[&kind]).await?.is_some());
    assert_eq!(queue::recover(&pool, &[&kind]).await?, 0);
    sqlx::query("UPDATE ops.jobs SET updated_at = now() - interval '1 hour' WHERE kind = $1")
        .bind(&kind)
        .execute(&pool)
        .await?;
    assert_eq!(queue::recover(&pool, &[&kind]).await?, 1);
    assert!(queue::claim(&pool, &[&kind]).await?.is_some());
    Ok(())
}

/// Concurrent workers never claim the same job.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_workers_never_claim_the_same_job() -> anyhow::Result<()> {
    let Some(pool) = pool().await? else {
        return Ok(());
    };
    let kind = unique("claim");
    for n in 0..100 {
        queue::enqueue(&pool, &kind, &n.to_string(), &json!({})).await?;
    }
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let (pool, kind) = (pool.clone(), kind.clone());
        set.spawn(async move {
            let mut ids = Vec::new();
            while let Some(job) = queue::claim(&pool, &[&kind]).await? {
                queue::complete(&pool, job.id).await?;
                ids.push(job.id);
            }
            anyhow::Ok(ids)
        });
    }
    let mut all = Vec::new();
    while let Some(ids) = set.join_next().await {
        all.extend(ids??);
    }
    assert_eq!(all.len(), 100);
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), 100);
    Ok(())
}

/// The worker completes a job on exit 0, fails it otherwise, and refuses unsafe values.
#[tokio::test]
async fn the_worker_runs_the_command_per_job() -> anyhow::Result<()> {
    let Some(pool) = pool().await? else {
        return Ok(());
    };
    let kind = unique("work");
    let dir = tempfile::tempdir()?;
    let ok = json!({"case_id": "case_1", "as_of": "2026-12-20"});
    let bad = json!({"case_id": "x; touch pwned", "as_of": "2026-12-20"});
    let Some(good) = queue::enqueue(&pool, &kind, "good", &ok).await? else {
        anyhow::bail!("not queued");
    };
    let Some(unsafe_job) = queue::enqueue(&pool, &kind, "bad", &bad).await? else {
        anyhow::bail!("not queued");
    };
    let command = format!("touch {}/{{case_id}}_{{as_of}}", dir.path().display());
    queue::work(&pool, std::slice::from_ref(&kind), &command, true, 2).await?;
    assert!(dir.path().join("case_1_2026-12-20").exists());
    assert_eq!(status(&pool, good).await?, "done");
    assert_eq!(status(&pool, unsafe_job).await?, "queued");
    Ok(())
}

/// A report for a case that already has an open replan is merged, not lost.
#[tokio::test]
async fn a_new_report_updates_the_open_replan() -> anyhow::Result<()> {
    let Some(pool) = pool().await? else {
        return Ok(());
    };
    let kind = unique("merge");
    let case = |as_of: &str, id: &str| queue::Affected {
        case_id: "case_1".into(),
        as_of: as_of.into(),
        report_ids: vec![id.into()],
    };
    assert!(queue::replan(&pool, &kind, &case("2026-01-02", "r1")).await?);
    assert!(!queue::replan(&pool, &kind, &case("2026-01-05", "r2")).await?);
    let Some(job) = queue::claim(&pool, &[&kind]).await? else {
        anyhow::bail!("no job");
    };
    assert_eq!(job.payload["as_of"], "2026-01-05");
    assert_eq!(job.payload["report_ids"], json!(["r1", "r2"]));
    // A report that arrives while the job runs makes it run once more.
    assert!(!queue::replan(&pool, &kind, &case("2026-01-09", "r3")).await?);
    queue::complete(&pool, job.id).await?;
    let next = queue::claim(&pool, &[&kind]).await?;
    assert_eq!(
        next.map(|j| j.payload["as_of"].clone()),
        Some(json!("2026-01-09"))
    );
    Ok(())
}

/// The dataset of the repository.
fn dataset() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../dataset"))
}

/// A report affects the case of its scope, with an `as_of` that includes the report.
#[test]
fn a_report_affects_the_case_of_its_scope() -> anyhow::Result<()> {
    let data = queue::Reports::load(dataset())?;
    let hit = data.affected(&["outcome-report_4979".to_owned()])?;
    assert_eq!(hit.len(), 1);
    assert_eq!(hit[0].case_id, "case_36");
    assert!(data.affected(&["outcome-report_nope".to_owned()]).is_err());
    Ok(())
}

/// Prints how many cases one report affects, over every report in the dataset.
#[test]
#[ignore = "prints numbers for the docs"]
fn fan_out() -> anyhow::Result<()> {
    let data = queue::Reports::load(dataset())?;
    let ids = data.report_ids();
    let mut counts = std::collections::BTreeMap::<usize, usize>::new();
    for id in &ids {
        *counts
            .entry(data.affected(std::slice::from_ref(id))?.len())
            .or_default() += 1;
    }
    let total: usize = counts.iter().map(|(cases, n)| cases * n).sum();
    println!(
        "reports={} cases_per_report_avg={:.3} max={:?} reports_by_case_count={counts:?}",
        ids.len(),
        total as f64 / ids.len() as f64,
        counts.keys().max()
    );
    Ok(())
}

/// Prints the throughput of enqueue, claim and complete for 1,000 jobs.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "prints numbers for the docs"]
async fn throughput() -> anyhow::Result<()> {
    let Some(pool) = pool().await? else {
        return Ok(());
    };
    for workers in [1, 4, 8] {
        let kind = unique("bench");
        let start = std::time::Instant::now();
        let mut set = tokio::task::JoinSet::new();
        for w in 0..workers {
            let (pool, kind) = (pool.clone(), kind.clone());
            set.spawn(async move {
                let mut suppressed = 0;
                for n in (w..1000).step_by(workers) {
                    let key = n.to_string();
                    queue::enqueue(&pool, &kind, &key, &json!({})).await?;
                    // The same report delivered twice.
                    if queue::enqueue(&pool, &kind, &key, &json!({})).await?.is_none() {
                        suppressed += 1;
                    }
                }
                anyhow::Ok(suppressed)
            });
        }
        let mut suppressed = 0;
        while let Some(n) = set.join_next().await {
            suppressed += n??;
        }
        let queued = start.elapsed();
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..workers {
            let (pool, kind) = (pool.clone(), kind.clone());
            set.spawn(async move {
                let mut done = 0;
                while let Some(job) = queue::claim(&pool, &[&kind]).await? {
                    queue::complete(&pool, job.id).await?;
                    done += 1;
                }
                anyhow::Ok(done)
            });
        }
        let mut done = 0;
        while let Some(n) = set.join_next().await {
            done += n??;
        }
        let total = start.elapsed();
        println!(
            "workers={workers} jobs={done} duplicates_suppressed={suppressed} enqueue_s={:.2} claim_complete_s={:.2} total_s={:.2} jobs_per_s={:.0}",
            queued.as_secs_f64(),
            (total - queued).as_secs_f64(),
            total.as_secs_f64(),
            1000.0 / total.as_secs_f64()
        );
        sqlx::query("DELETE FROM ops.jobs WHERE kind = $1")
            .bind(&kind)
            .execute(&pool)
            .await?;
    }
    Ok(())
}

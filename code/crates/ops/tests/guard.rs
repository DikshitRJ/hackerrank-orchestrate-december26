//! Integration tests for the spend guard, run through the `campaign-ops` binary.
//!
//! The dry-run tests need no database. The others skip when `DATABASE_URL` is unset.
//!
//! Imports: `ca_ops::db` (schema), `sqlx` (row checks), `tempfile` (CSV inputs).
//! Functions: `inputs`, `guard`, `pool`, `unique`, `statuses`, and one function per scenario.

use std::path::Path;
use std::process::{Command, Output};

use anyhow::{Context, Result};
use sqlx::PgPool;
use tempfile::TempDir;

/// Writes an output CSV and a requests CSV. Each plan is (case, budget, amount per ad).
fn inputs(plans: &[(&str, f64, &[f64])]) -> Result<TempDir> {
    let dir = tempfile::tempdir()?;
    let mut out = csv::Writer::from_path(dir.path().join("output.csv"))?;
    let mut requests = csv::Writer::from_path(dir.path().join("requests.csv"))?;
    out.write_record(["case_id", "allocations_json"])?;
    requests.write_record(["case_id", "budget_usd"])?;
    for (case, budget, amounts) in plans {
        let allocations: Vec<_> = amounts
            .iter()
            .enumerate()
            .map(|(i, usd)| {
                serde_json::json!({"ad_variant_id": format!("ad_{i}"),
                    "scope": {"scope_id": "scope_1"}, "allocation_usd": usd})
            })
            .collect();
        out.write_record([*case, &serde_json::to_string(&allocations)?])?;
        requests.write_record([*case, &budget.to_string()])?;
    }
    out.flush()?;
    requests.flush()?;
    Ok(dir)
}

/// Runs `campaign-ops guard <args>` in `dir` with the given extra environment.
fn guard(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_campaign-ops"))
        .arg("guard")
        .args(args)
        .current_dir(dir)
        .env_remove("OPS_KILL_SWITCH")
        .env_remove("OPS_KILL_SWITCH_FILE")
        .envs(env.iter().copied())
        .output()
        .context("cannot run campaign-ops")
}

/// The arguments of a check over the files that `inputs` writes.
const CHECK: [&str; 5] = ["check", "--output", "output.csv", "--requests", "requests.csv"];

/// Returns stdout, or fails with stderr when the command failed.
fn ok(out: Output) -> Result<String> {
    anyhow::ensure!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    Ok(String::from_utf8(out.stdout)?)
}

/// A migrated pool, or `None` when `DATABASE_URL` is unset.
async fn pool() -> Result<Option<PgPool>> {
    if std::env::var("DATABASE_URL").is_err() {
        eprintln!("skipped: DATABASE_URL is not set");
        return Ok(None);
    }
    let pool = ca_ops::db::connect().await?;
    ca_ops::db::migrate(&pool).await?;
    Ok(Some(pool))
}

/// A case id that no other test run uses.
fn unique(name: &str) -> String {
    format!(
        "guard-{name}-{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    )
}

/// The statuses of a case's rows, oldest first.
async fn statuses(pool: &PgPool, case: &str) -> Result<Vec<(i64, String, String)>> {
    Ok(sqlx::query_as(
        "SELECT id, status, COALESCE(reason, '') FROM ops.approvals WHERE case_id = $1 ORDER BY id",
    )
    .bind(case)
    .fetch_all(pool)
    .await?)
}

/// An overspend, a negative amount and a too large share are blocked. No database is needed.
#[test]
fn a_dry_run_blocks_overspend_and_writes_nothing() -> Result<()> {
    let dir = inputs(&[
        ("over", 100.0, &[60.0, 60.0]),
        ("negative", 100.0, &[-1.0]),
        ("share", 100.0, &[90.0]),
        ("fine", 100.0, &[40.0, 40.0]),
    ])?;
    std::fs::write(dir.path().join("policy.json"), r#"{"max_share_per_ad": 0.8}"#)?;
    let args = [&CHECK[..], &["--policy", "policy.json", "--dry-run"]].concat();
    let text = ok(guard(dir.path(), &args, &[("DATABASE_URL", "")])?)?;
    assert!(
        text.contains("plans 4: bookable 1, needs approval 0, blocked 3"),
        "{text}"
    );
    Ok(())
}

/// Scenario: kill switch blocks every plan, by variable and by file.
#[test]
fn the_kill_switch_blocks_every_plan() -> Result<()> {
    let dir = inputs(&[("a", 100.0, &[10.0]), ("b", 100.0, &[])])?;
    std::fs::write(dir.path().join("stop"), "")?;
    let args = [&CHECK[..], &["--dry-run"]].concat();
    for env in [("OPS_KILL_SWITCH", "1"), ("OPS_KILL_SWITCH_FILE", "stop")] {
        let text = ok(guard(dir.path(), &args, &[env])?)?;
        assert!(text.contains("bookable 0, needs approval 0, blocked 2"), "{text}");
        assert!(text.contains("2 x kill switch"), "{text}");
    }
    Ok(())
}

/// Scenario: a plan above the threshold waits for approval, and a rerun keeps the decision.
#[tokio::test]
async fn a_plan_above_the_threshold_waits_for_approval() -> Result<()> {
    let Some(pool) = pool().await? else {
        return Ok(());
    };
    let (big, small) = (unique("big"), unique("small"));
    let dir = inputs(&[(&big, 200.0, &[180.0]), (&small, 200.0, &[100.0])])?;
    ok(guard(dir.path(), &CHECK, &[])?)?;
    ok(guard(dir.path(), &CHECK, &[])?)?;
    let rows = statuses(&pool, &big).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, "pending");
    assert_eq!(statuses(&pool, &small).await?[0].1, "bookable");

    let id = rows[0].0.to_string();
    let listed = ok(guard(dir.path(), &["list", "--status", "pending"], &[])?)?;
    assert!(listed.contains(&big) && !listed.contains(&small), "{listed}");
    let halted = guard(
        dir.path(),
        &["approve", &id, "--by", "ana"],
        &[("OPS_KILL_SWITCH", "1")],
    )?;
    assert!(!halted.status.success());
    ok(guard(dir.path(), &["approve", &id, "--by", "ana"], &[])?)?;
    assert!(
        !guard(dir.path(), &["approve", &id, "--by", "ana"], &[])?
            .status
            .success()
    );
    ok(guard(dir.path(), &CHECK, &[])?)?;
    let rows = statuses(&pool, &big).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, "approved");

    ok(guard(dir.path(), &CHECK, &[("OPS_KILL_SWITCH", "1")])?)?;
    assert_eq!(statuses(&pool, &big).await?.len(), 2);
    ok(guard(dir.path(), &CHECK, &[])?)?;
    assert_eq!(statuses(&pool, &big).await?.len(), 1);
    Ok(())
}

/// A rejected plan stays rejected, and the kill switch turns an open row into a blocked row.
#[tokio::test]
async fn a_rejection_stays_and_the_kill_switch_blocks_open_rows() -> Result<()> {
    let Some(pool) = pool().await? else {
        return Ok(());
    };
    let (no, open) = (unique("no"), unique("open"));
    let dir = inputs(&[(&no, 200.0, &[180.0]), (&open, 200.0, &[100.0])])?;
    ok(guard(dir.path(), &CHECK, &[])?)?;
    let id = statuses(&pool, &no).await?[0].0.to_string();
    let reject = ["reject", &id, "--by", "ana", "--reason", "too much"];
    ok(guard(dir.path(), &reject, &[])?)?;
    ok(guard(dir.path(), &CHECK, &[])?)?;
    let rows = statuses(&pool, &no).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].1.as_str(), rows[0].2.as_str()), ("rejected", "too much"));

    ok(guard(dir.path(), &CHECK, &[("OPS_KILL_SWITCH", "1")])?)?;
    let rows = statuses(&pool, &open).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].1.as_str(), rows[0].2.as_str()),
        ("blocked", "kill switch")
    );
    Ok(())
}

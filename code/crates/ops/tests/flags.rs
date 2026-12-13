//! Imports trace flags, resolves one, and checks the golden set.
//!
//! Needs `DATABASE_URL`; skips otherwise. Imports: `ca_ops`, `serde_json`, `sqlx`, `tempfile`.
//! Functions: `a_resolved_flag_joins_the_golden_set`, `each_trace_record_gets_its_kind`,
//! `the_golden_seed_matches_the_flag_shape`.

use ca_ops::flags;
use serde_json::{Value, json};

/// Imports one trace twice, resolves a flag and reads the golden file back.
#[tokio::test]
async fn a_resolved_flag_joins_the_golden_set() -> anyhow::Result<()> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        eprintln!("skipped: DATABASE_URL is not set");
        return Ok(());
    };
    let pool = sqlx::PgPool::connect(&url).await?;
    ca_ops::db::migrate(&pool).await?;
    let case = format!(
        "flags-test-{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    );
    let dir = tempfile::tempdir()?;
    let trace = json!({
        "case_id": case,
        "cascade": {
            "decisions": [
                "llm extraction: not applied: one booking only (only one)",
                "decision_model: closest to requirement [0] is ad_1 (share 0.51; phrasings 3); verdicts kept",
                "decision_model: ad_2 fails requirement [0] (confidence 1.00)"
            ],
            "rejected": ["exclusion of ad_3 rejected (quote found: true)"]
        },
        "narrative": {"source": "template"}
    });
    std::fs::write(dir.path().join(format!("case_{case}.json")), trace.to_string())?;
    let golden = dir.path().join("golden.jsonl");

    let first = flags::import(&pool, dir.path()).await?;
    let second = flags::import(&pool, dir.path()).await?;
    assert_eq!((first.added, first.cases), (4, 1));
    assert_eq!((second.found, second.added), (4, 0));

    let open = flags::list(&pool, Some("open"), Some("extraction_not_applied")).await?;
    let flag = open.iter().find(|f| f.case_id == case);
    let id = flag
        .map(|f| f.id)
        .ok_or_else(|| anyhow::anyhow!("flag missing"))?;
    flags::resolve(&pool, id, "real", "count rule", "tester", &golden).await?;
    let again = flags::resolve(&pool, id, "real", "count rule", "tester", &golden).await;
    assert!(again.is_err(), "a resolved flag cannot be resolved twice");

    let lines = std::fs::read_to_string(&golden)?;
    assert_eq!(lines.lines().count(), 1);
    let entry: Value = serde_json::from_str(lines.trim())?;
    assert_eq!(entry["case_id"], case.as_str());
    assert_eq!(entry["kind"], "extraction_not_applied");
    assert_eq!(entry["verdict"], "real");
    assert_eq!(entry["resolution"], "count rule");
    assert_eq!(entry["resolved_by"], "tester");

    sqlx::query("DELETE FROM ops.flags WHERE case_id = $1")
        .bind(&case)
        .execute(&pool)
        .await?;
    Ok(())
}

/// Parses one record of each kind and ignores an ordinary decision.
#[test]
fn each_trace_record_gets_its_kind() {
    let trace = json!({
        "cascade": {
            "decisions": [
                "llm extraction: not applied: one booking only (only one)",
                "decision_model: closest to requirement [0] is ad_1 (share 0.51); verdicts kept",
                "decision_model: ad_2 fails requirement [0] (confidence 1.00)"
            ],
            "rejected": ["exclusion of ad_3 rejected (quote found: true)"]
        },
        "narrative": {"source": "template"}
    });
    let kinds: Vec<&str> = flags::parse(&trace).iter().map(|f| f.0).collect();
    assert_eq!(
        kinds,
        [
            "extraction_not_applied",
            "close_call_kept",
            "exclusion_rejected",
            "template_narrative"
        ]
    );
    assert!(flags::parse(&json!({"narrative": {"source": "llm"}})).is_empty());
}

/// Checks that the seeded golden lines are the two flags checked by hand.
#[test]
fn the_golden_seed_matches_the_flag_shape() -> anyhow::Result<()> {
    let seed = include_str!("../../../golden/resolved_flags.jsonl");
    let entries = seed
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    let pairs: Vec<_> = entries
        .iter()
        .map(|e| (e["case_id"].as_str(), e["verdict"].as_str()))
        .collect();
    assert!(pairs.contains(&(Some("case_477"), Some("real"))));
    assert!(pairs.contains(&(Some("case_307"), Some("false_alarm"))));
    Ok(())
}

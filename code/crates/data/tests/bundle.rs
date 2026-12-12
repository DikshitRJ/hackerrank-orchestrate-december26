//! Checks case bundles: completeness for a sample case and identical bundles from both sources.

use ca_data::bundle::CaseBundle;
use ca_data::load::{load_files, load_postgres};
use ca_data::seed::{seed, sources};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

#[test]
fn case_01_bundle_is_complete() -> Result<(), Box<dyn std::error::Error>> {
    let ds = load_files(&root().join("dataset"), &root().join(ca_data::MEDIA_INDEX_PATH))?;
    assert_eq!((ds.requests.len(), ds.sample_requests.len()), (500, 37));
    let req = ds.request("case_01").ok_or("case_01 missing")?;
    let b = CaseBundle::build(&ds, req);
    assert!(b.brief.is_some(), "brief found by campaign_id");
    assert!(b.eligible_scopes().count() >= 1);
    assert!(!b.deliveries.is_empty());
    for d in &b.deliveries {
        assert!(b.ad(&d.ad_id).is_some(), "ad of {} present", d.delivery_id);
        assert!(
            b.outcomes.iter().any(|o| o.row.delivery_id == d.delivery_id),
            "outcomes of {}",
            d.delivery_id
        );
    }
    assert!(b.outcomes.iter().any(|o| o.visible));
    Ok(())
}

#[tokio::test]
async fn bundles_match_between_files_and_postgres() -> Result<(), Box<dyn std::error::Error>> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set: skipping");
        return Ok(());
    };
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await?;
    let schema = format!("bundle_test_{}", std::process::id());
    let media = root().join(ca_data::MEDIA_INDEX_PATH);
    seed(&pool, &schema, &sources(&root().join("dataset"), &media), false).await?;
    let from_files = load_files(&root().join("dataset"), &media)?;
    let from_pg = load_postgres(&pool, &schema).await?;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA \"{schema}\" CASCADE")))
        .execute(&pool)
        .await?;
    assert_eq!(from_files.requests, from_pg.requests);
    assert_eq!(from_files.outcomes, from_pg.outcomes);
    assert_eq!(from_files.limits, from_pg.limits);
    assert_eq!(from_files, from_pg);
    for case in ["case_01", "case_37", "case_249"] {
        let r = from_files.request(case).ok_or("missing case")?;
        assert_eq!(
            CaseBundle::build(&from_files, r),
            CaseBundle::build(&from_pg, r),
            "{case}"
        );
    }
    Ok(())
}

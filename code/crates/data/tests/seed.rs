//! Seeds a throwaway schema and checks row counts against the sources and that a rerun is a no-op.
//!
//! Needs `DATABASE_URL` of a role that may create schemas; skips otherwise.

use ca_data::read::read_sqlite;
use ca_data::seed::{SourceKind, seed, sources};
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

#[tokio::test]
async fn seeds_every_source_then_skips_on_rerun() -> Result<(), Box<dyn std::error::Error>> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set: skipping the seed test");
        return Ok(());
    };
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await?;
    let schema = format!("seed_test_{}", std::process::id());
    let root = repo_root();
    let all = sources(&root.join("dataset"), &root.join(ca_data::MEDIA_INDEX_PATH));
    assert!(all.len() >= 12, "8 SQLite files, 3 CSV files and the briefs");

    let first = seed(&pool, &schema, &all, false).await?;
    assert_eq!(first.loaded.len(), all.len());
    for source in &all {
        let expected: Vec<(String, i64)> = match &source.kind {
            SourceKind::Sqlite => read_sqlite(&source.path)?
                .into_iter()
                .map(|t| (t.name, t.rows.len() as i64))
                .collect(),
            SourceKind::Csv(table) => {
                let rows = csv::Reader::from_path(&source.path)?.records().count();
                vec![(table.clone(), rows as i64)]
            }
            SourceKind::Briefs => {
                let n = std::fs::read_dir(&source.path)?
                    .filter(|e| {
                        e.as_ref()
                            .is_ok_and(|e| e.path().extension().is_some_and(|x| x == "md"))
                    })
                    .count();
                vec![("campaign_briefs".to_owned(), n as i64)]
            }
        };
        for (table, rows) in expected {
            let got: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT count(*) FROM \"{schema}\".\"{table}\""
            )))
            .fetch_one(&pool)
            .await?;
            assert_eq!(got, rows, "{table} row count");
        }
    }

    let second = seed(&pool, &schema, &all, false).await?;
    assert!(second.loaded.is_empty(), "rerun loaded {:?}", second.loaded);
    assert_eq!(second.skipped.len(), all.len());

    sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA \"{schema}\" CASCADE")))
        .execute(&pool)
        .await?;
    Ok(())
}

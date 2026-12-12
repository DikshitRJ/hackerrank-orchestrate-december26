//! Checks that every SQLite source opens and holds its table, and that Postgres answers when configured.

use std::path::PathBuf;

fn dataset_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../dataset")
}

#[test]
fn every_sqlite_source_has_its_table() -> Result<(), rusqlite::Error> {
    for table in ca_data::SQLITE_SOURCES {
        let conn = rusqlite::Connection::open_with_flags(
            ca_data::sqlite_path(&dataset_dir(), table),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let rows: i64 = conn.query_row(&format!("SELECT count(*) FROM \"{table}\""), [], |r| r.get(0))?;
        assert!(rows > 0, "{table} is empty");
    }
    Ok(())
}

#[tokio::test]
async fn postgres_answers_when_configured() -> Result<(), sqlx::Error> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set: skipping the Postgres check");
        return Ok(());
    };
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await?;
    let one: i32 = sqlx::query_scalar("SELECT 1").fetch_one(&pool).await?;
    assert_eq!(one, 1);
    Ok(())
}

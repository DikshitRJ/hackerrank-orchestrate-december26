//! `seed`: copies every dataset source and the media index into the Postgres schema `dataset`,
//! after creating the `run`, `cache` and `eval` tables with [`ca_store::migrate`].
//!
//! Run from the repository root with `DATABASE_URL` of the owner role. Unchanged sources are skipped.

use anyhow::{Context, Result};
use clap::Parser;
use std::path::PathBuf;

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(version, about = "Seed Postgres from the kickoff dataset and the media index")]
struct Args {
    /// Reseed even when the source checksums match.
    #[arg(long)]
    force: bool,
    /// Target schema.
    #[arg(long, default_value = "dataset")]
    schema: String,
    /// Media index file; skipped when missing.
    #[arg(long, default_value = ca_data::MEDIA_INDEX_PATH)]
    media_index: PathBuf,
}

/// Seeds the Postgres `dataset` schema from the SQLite files and the media index.
///
/// # Errors
/// When `DATABASE_URL` is missing, a source cannot be read, or a copy fails.
#[tokio::main]
async fn main() -> Result<()> {
    ca_core::init_tracing();
    let args = Args::parse();
    let cfg = ca_core::Config::from_env()?;
    let url = cfg.database_url.clone().context("DATABASE_URL is not set")?;
    // Hide NOTICE messages such as "table does not exist, skipping" from DROP TABLE IF EXISTS.
    let options = url
        .parse::<sqlx::postgres::PgConnectOptions>()?
        .options([("client_min_messages", "warning")]);
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options)
        .await?;
    ca_store::migrate(&pool).await?;
    let sources = ca_data::seed::sources(&cfg.dataset_dir, &args.media_index);
    if !args.media_index.is_file() {
        tracing::warn!(path = %args.media_index.display(), "media index not found; seeding without it");
    }
    let report = ca_data::seed::seed(&pool, &args.schema, &sources, args.force).await?;
    for (name, rows) in &report.loaded {
        println!("loaded  {name:<32} {rows:>6} rows");
    }
    for name in &report.skipped {
        println!("skipped {name:<32} unchanged");
    }
    Ok(())
}

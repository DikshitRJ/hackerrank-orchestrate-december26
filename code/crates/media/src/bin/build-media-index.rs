//! `build-media-index`: describes every image and video once and writes the SQLite media index.
//!
//! Run from the repository root. Unchanged assets are skipped; an interrupted run resumes.

use anyhow::Result;
use ca_media::build::{Options, build};
use ca_media::store::Store;
use ca_media::vision::OpenAiVision;
use clap::Parser;
use std::path::PathBuf;

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(version, about = "Build the SQLite media index with a vision model")]
struct Args {
    /// Media index file.
    #[arg(long, default_value = ca_media::DEFAULT_INDEX_PATH)]
    db: PathBuf,
    /// Re-describe assets that are already current.
    #[arg(long)]
    force: bool,
    /// Index only assets whose media path contains this text.
    #[arg(long)]
    only: Option<String>,
    /// Stop after this many assets that needed work.
    #[arg(long)]
    limit: Option<usize>,
    /// Spacing of regular video frames in milliseconds.
    #[arg(long, default_value_t = 1_000)]
    step_ms: u64,
}

#[tokio::main]
async fn main() -> Result<()> {
    ca_core::init_tracing();
    let args = Args::parse();
    let cfg = ca_core::Config::from_env()?;
    tracing::info!(model = %cfg.media.model, db = %args.db.display(), "build-media-index");
    let store = Store::open(&args.db)?;
    let vision = OpenAiVision::new(cfg.media.clone())?;
    let opts = Options {
        force: args.force,
        only: args.only,
        limit: args.limit,
        step_ms: args.step_ms,
        ..Options::default()
    };
    let sum = build(&cfg.dataset_dir, &store, &vision, &opts).await?;
    let (assets, frames) = store.counts()?;
    tracing::info!(?sum, assets, frames, "done");
    println!(
        "assets {assets}, frames {frames}, model calls this run {}",
        sum.calls
    );
    Ok(())
}

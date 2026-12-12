//! `seed`: copies every dataset table into the Postgres schema `dataset`.
//!
//! Implemented in task #4; this entry point parses arguments and reads the configuration.

use anyhow::Result;
use clap::Parser;

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(version, about = "Seed Postgres from the kickoff dataset")]
struct Args {
    /// Reseed even when the source checksums match.
    #[arg(long)]
    force: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    ca_core::init_tracing();
    let args = Args::parse();
    let cfg = ca_core::Config::from_env()?;
    tracing::info!(dataset = %cfg.dataset_dir.display(), force = args.force, "seed");
    Err(ca_core::Error::NotImplemented("seed (issue #4)").into())
}

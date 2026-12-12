//! `build-media-index`: describes every image and video once with the vision model.
//!
//! Implemented in task #13; this entry point parses arguments and reads the configuration.

use anyhow::Result;
use clap::Parser;

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(version, about = "Build the cached media index")]
struct Args {
    /// Re-describe assets whose hash is already cached.
    #[arg(long)]
    force: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    ca_core::init_tracing();
    let args = Args::parse();
    let cfg = ca_core::Config::from_env()?;
    tracing::info!(model = %cfg.media.model, force = args.force, "build-media-index");
    Err(ca_core::Error::NotImplemented("build-media-index (issue #13)").into())
}

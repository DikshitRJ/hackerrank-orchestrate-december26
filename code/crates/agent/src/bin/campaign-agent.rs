//! `campaign-agent`: writes one budget plan per scored request to `output.csv`.
//!
//! Implemented in task #19; this entry point parses arguments and reads the configuration.

use anyhow::Result;
use clap::Parser;
use std::path::PathBuf;

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(version, about = "Write campaign budget plans for every request")]
struct Args {
    /// Request CSV to answer.
    #[arg(long, default_value = "dataset/marketing_requests.csv")]
    requests: PathBuf,
    /// Output CSV path.
    #[arg(long, default_value = "output.csv")]
    output: PathBuf,
    /// Read model responses only from the cache.
    #[arg(long)]
    replay: bool,
    /// Process only these case IDs (repeatable).
    #[arg(long = "case")]
    cases: Vec<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    ca_core::init_tracing();
    let args = Args::parse();
    let cfg = ca_core::Config::from_env()?;
    tracing::info!(requests = %args.requests.display(), output = %args.output.display(),
        replay = args.replay, llm = ?cfg.llm, "campaign-agent");
    Err(ca_core::Error::NotImplemented("campaign-agent (issue #19)").into())
}

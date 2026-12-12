//! `evaluate`: gives one verdict per scored case and writes `code/evaluation/evaluation.md`.
//!
//! Implemented in task #20; this entry point parses arguments and reads the configuration.

use anyhow::Result;
use clap::Parser;
use std::path::PathBuf;

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(version, about = "Evaluate output.csv case by case")]
struct Args {
    /// Plans to evaluate.
    #[arg(long, default_value = "output.csv")]
    output: PathBuf,
    /// Report to write.
    #[arg(long, default_value = "code/evaluation/evaluation.md")]
    report: PathBuf,
}

#[tokio::main]
async fn main() -> Result<()> {
    ca_core::init_tracing();
    let args = Args::parse();
    let _cfg = ca_core::Config::from_env()?;
    tracing::info!(output = %args.output.display(), report = %args.report.display(), "evaluate");
    Err(ca_core::Error::NotImplemented("evaluate (issue #20)").into())
}

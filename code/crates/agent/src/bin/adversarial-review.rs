//! `adversarial-review`: an LLM solves sampled scored cases and the report lists where it differs
//! from the engine.
//!
//! Imports: `ca_agent` (review logic, model client), `ca_core` (config), `ca_data` (SQLite
//! loader).
//!
//! Exports: none.
//!
//! Functions: `main` samples, reviews one case at a time and writes the report.

use anyhow::{Context, Result};
use ca_agent::adversarial;
use ca_agent::llm::Llm;
use ca_core::config::ModelMode;
use clap::Parser;
use std::path::PathBuf;

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(
    version,
    about = "Compare LLM plans with engine plans on sampled scored cases"
)]
struct Args {
    /// Report path.
    #[arg(long, default_value = "code/evaluation/adversarial_review.md")]
    output: PathBuf,
    /// Published rules sent to the model.
    #[arg(long, default_value = "problem_statement.md")]
    rules: PathBuf,
    /// Folder of recorded model responses.
    #[arg(long, env = "LLM_CACHE_DIR", default_value = "code/recordings/llm")]
    cache: PathBuf,
    /// Read model responses only from the recordings.
    #[arg(long)]
    replay: bool,
    /// Cases per solver mode and request template.
    #[arg(long, default_value_t = 2)]
    per_group: usize,
}

/// Runs the review.
///
/// # Errors
/// When an input cannot be read, the report cannot be written, or no case got an answer.
#[tokio::main]
async fn main() -> Result<()> {
    ca_core::init_tracing();
    let args = Args::parse();
    let mut cfg = ca_core::Config::from_env()?;
    if args.replay {
        cfg.mode = ModelMode::Replay;
    }
    let params = std::env::var("LLM_PARAMS_JSON")
        .ok()
        .map(|s| serde_json::from_str(&s))
        .transpose()
        .context("LLM_PARAMS_JSON is not JSON")?
        .unwrap_or_else(adversarial::params);
    let llm = Llm::new(&cfg.llm, cfg.mode, args.cache, params);
    let rules =
        std::fs::read_to_string(&args.rules).with_context(|| format!("read {}", args.rules.display()))?;
    let system = adversarial::system(&rules);
    let ds = ca_data::load::load_files(&cfg.dataset_dir, ca_data::MEDIA_INDEX_PATH.as_ref())?;
    let sample = adversarial::sample(&ds, args.per_group);
    let total = sample.len();
    let mut reviews = Vec::with_capacity(total);
    for (n, s) in sample.into_iter().enumerate() {
        eprintln!("[{}/{total}] {} {}", n + 1, s.request.case_id, s.group);
        reviews.push(adversarial::review(&ds, s, &llm, &system).await);
    }
    if let Some(dir) = args.output.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&args.output, adversarial::report(&reviews, llm.model()))?;
    eprintln!("wrote {}", args.output.display());
    anyhow::ensure!(reviews.iter().any(|r| r.outcome.is_ok()), "no case got an answer");
    Ok(())
}

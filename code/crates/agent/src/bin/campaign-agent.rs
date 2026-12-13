//! `campaign-agent`: writes one budget plan per request to `output.csv`, one trace per case to
//! `code/traces/`, and the run's model usage to `code/traces/usage.json`.
//!
//! Live mode calls the models and records every response; `--replay` reads only recordings.

use anyhow::{Context, Result};
use ca_agent::llm::{Llm, ModelCall};
use ca_agent::run::{Models, plan_case};
use ca_core::config::ModelMode;
use ca_data::load::{Dataset, load_files, load_postgres};
use ca_store::{ModelCall as StoreCall, RunId, Store};
use clap::Parser;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Semaphore;

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(version, about = "Write campaign budget plans for every request")]
struct Args {
    /// Answer the 37 sample requests instead of the scored ones.
    #[arg(long)]
    samples: bool,
    /// Output CSV path.
    #[arg(long, default_value = "output.csv")]
    output: PathBuf,
    /// Folder for per-case traces and the usage file.
    #[arg(long, default_value = "code/traces")]
    traces: PathBuf,
    /// Folder of recorded model responses.
    #[arg(long, env = "LLM_CACHE_DIR", default_value = "code/recordings/llm")]
    cache: PathBuf,
    /// Read model responses only from the recordings.
    #[arg(long)]
    replay: bool,
    /// Skips the LLM tier (narrative templates only). Add `--no-laya` for a run with no model calls.
    #[arg(long)]
    no_llm: bool,
    /// Skip the decision model tier.
    #[arg(long)]
    no_laya: bool,
    /// Process only these case IDs (repeatable).
    #[arg(long = "case")]
    cases: Vec<String>,
    /// Process at most this many cases.
    #[arg(long)]
    limit: Option<usize>,
    /// Read the SQLite files even when DATABASE_URL is set.
    #[arg(long)]
    files: bool,
}

/// Loads the dataset from Postgres when connected, else from the SQLite files.
async fn dataset(pool: Option<&sqlx::PgPool>, cfg: &ca_core::Config, files: bool) -> Result<Dataset> {
    match (pool, files) {
        (Some(pool), false) => Ok(load_postgres(pool, "dataset").await?),
        _ => Ok(load_files(
            &cfg.dataset_dir,
            std::path::Path::new(ca_data::MEDIA_INDEX_PATH),
        )?),
    }
}

/// Current git commit, for the run record.
fn git_commit() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|| std::env::var("GIT_COMMIT").unwrap_or_default())
}

/// Writes one finished case to the `run` schema: the trace and every model call.
async fn log_case(store: &Store, run: RunId, res: &ca_agent::run::CaseResult) -> Result<()> {
    let case = res.row.case_id.as_str();
    store.start_case(run, case).await?;
    store.log_decision(run, case, "trace", &res.trace).await?;
    for c in &res.calls {
        let call = StoreCall {
            provider: c.provider.clone(),
            model: c.model.clone(),
            purpose: c.purpose.clone(),
            request_hash: c.request_hash.clone(),
            input_tokens: i64::try_from(c.input_tokens).unwrap_or(i64::MAX),
            output_tokens: i64::try_from(c.output_tokens).unwrap_or(i64::MAX),
            ms: i64::try_from(c.ms).unwrap_or(i64::MAX),
            cached: c.cached,
        };
        store.log_model_call(run, case, &call).await?;
    }
    store.finish_case(run, case, None).await?;
    Ok(())
}

/// Runs the agent on the selected requests and writes output.csv, the traces and usage.json.
///
/// # Errors
/// On bad flags or config, an unreadable dataset, or a failed write.
#[tokio::main]
async fn main() -> Result<()> {
    ca_core::init_tracing();
    let args = Args::parse();
    let mut cfg = ca_core::Config::from_env()?;
    if args.replay {
        cfg.mode = ModelMode::Replay;
    }
    let pool = match &cfg.database_url {
        Some(url) => Some(
            sqlx::postgres::PgPoolOptions::new()
                .max_connections(4)
                .connect(url)
                .await
                .context("connect to Postgres")?,
        ),
        None => None,
    };
    let ds = Arc::new(dataset(pool.as_ref(), &cfg, args.files).await?);
    if let Some(p) = &pool {
        // The seed job runs the migrations as owner; a restricted role may not read their table.
        if let Err(e) = ca_store::migrate(p).await {
            eprintln!("warning: store migrations not run ({e}); expecting the seed job to have run them");
        }
    }
    let store = pool.clone().map(Store::new);
    let run = match &store {
        Some(s) => {
            let config = serde_json::json!({"llm": cfg.llm.model, "llm_url_local": ca_core::config::is_local_url(&cfg.llm.base_url),
                "decision": cfg.decision.model, "media": cfg.media.model, "no_llm": args.no_llm, "samples": args.samples});
            Some(s.start_run(cfg.mode, &config, &git_commit()).await?)
        }
        None => None,
    };
    let params: serde_json::Value = std::env::var("LLM_PARAMS_JSON")
        .ok()
        .map(|s| serde_json::from_str(&s))
        .transpose()
        .context("LLM_PARAMS_JSON is not JSON")?
        .unwrap_or_else(|| serde_json::json!({"seed": 7}));
    let models = Models {
        llm: (!args.no_llm).then(|| Llm::new(&cfg.llm, cfg.mode, args.cache.clone(), params)),
        // DECISION_MODEL=none: no systemone endpoint (for example OpenAI only); the LLM decides.
        laya: if args.no_laya || cfg.decision.model.eq_ignore_ascii_case("none") {
            None
        } else {
            Some(
                ca_decide::DecisionClient::new(&cfg.decision, cfg.mode)
                    .context("build the decision client")?
                    .with_cache(ca_agent::recordings::FileDecisionCache::new(
                        args.cache.with_file_name("decide"),
                    )),
            )
        },
    };
    let pool = if args.samples {
        &ds.sample_requests
    } else {
        &ds.requests
    };
    let mut reqs: Vec<_> = pool
        .iter()
        .filter(|r| args.cases.is_empty() || args.cases.contains(&r.case_id))
        .cloned()
        .collect();
    if let Some(n) = args.limit {
        reqs.truncate(n);
    }
    std::fs::create_dir_all(&args.traces)?;
    tracing::info!(cases = reqs.len(), llm = ?cfg.llm.model, mode = ?cfg.mode, "campaign-agent");
    let sem = Arc::new(Semaphore::new(cfg.concurrency.max(1)));
    let total = reqs.len();
    let done = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut tasks = Vec::new();
    for r in reqs {
        let (ds, models, sem, traces, done) = (
            ds.clone(),
            models.clone(),
            sem.clone(),
            args.traces.clone(),
            done.clone(),
        );
        tasks.push(tokio::spawn(async move {
            let _permit = sem.acquire_owned().await;
            let res = plan_case(&ds, &r, &models).await;
            let path = traces.join(format!("{}.json", r.case_id));
            if let Err(e) = std::fs::write(&path, serde_json::to_vec_pretty(&res.trace).unwrap_or_default()) {
                tracing::warn!(%e, "trace write failed");
            }
            let n = done.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            eprintln!(
                "[{n}/{total}] {} {}",
                r.case_id,
                res.trace["narrative"]["source"].as_str().unwrap_or("")
            );
            res
        }));
    }
    let mut rows = Vec::new();
    let mut calls: Vec<ModelCall> = Vec::new();
    let mut misses: Vec<String> = Vec::new();
    for t in tasks {
        let res = t.await?;
        // A miss falls back to the template inside the case; in replay it means the settings differ.
        if cfg.mode == ModelMode::Replay && res.trace.to_string().contains("replay cache miss") {
            misses.push(res.row.case_id.clone());
        }
        if let (Some(s), Some(r)) = (&store, run) {
            log_case(s, r, &res).await?;
        }
        calls.extend(res.calls);
        rows.push(res.row);
    }
    if !misses.is_empty() {
        misses.sort();
        anyhow::bail!(
            "{} cases missed the recordings in replay mode (first: {}). LLM_MODEL, LLM_PARAMS_JSON and DECISION_MODEL must match the recorded run: copy .env.example to .env",
            misses.len(),
            misses[0]
        );
    }
    let order: Vec<String> = pool.iter().map(|r| r.case_id.clone()).collect();
    rows.sort_by_key(|r| order.iter().position(|c| *c == r.case_id));
    let file =
        std::fs::File::create(&args.output).with_context(|| format!("create {}", args.output.display()))?;
    ca_output::write_csv(file, &rows)?;
    let usage = serde_json::json!({"requests": rows.len(), "mode": format!("{:?}", cfg.mode), "run_id": run.map(|r| r.0), "calls": calls});
    std::fs::write(args.traces.join("usage.json"), serde_json::to_vec_pretty(&usage)?)?;
    let requests = if args.samples {
        "sample_marketing_requests.csv"
    } else {
        "marketing_requests.csv"
    };
    let problems = ca_output::check_generated_contract(
        std::fs::File::open(&args.output)?,
        std::fs::File::open(cfg.dataset_dir.join(requests))?,
    );
    if args.cases.is_empty() && args.limit.is_none() && !problems.is_empty() {
        for p in problems.iter().take(20) {
            eprintln!("contract: {p}");
        }
        anyhow::bail!("{} contract problems", problems.len());
    }
    eprintln!("wrote {} rows to {}", rows.len(), args.output.display());
    Ok(())
}

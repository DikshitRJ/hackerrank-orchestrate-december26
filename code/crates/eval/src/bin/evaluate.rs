//! Evaluates the submitted CSV and writes case verdicts to Markdown and Postgres.
//!
//! Imports: evaluator checks, output CSV parser, store, SQLx and Clap.
//! Exports: the evaluate command.
//! Functions: main, read_plans, check_trace and check_pairs.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use ca_eval::{Request, Verdict};
use ca_output::OutputRow;
use ca_store::{RunId, Store};
use clap::Parser;
use serde_json::Value;
use sqlx::PgPool;

/// Command-line arguments for one report.
#[derive(Debug, Parser)]
#[command(version, about = "Evaluate output.csv case by case")]
struct Args {
    /// Plans to evaluate.
    #[arg(long, default_value = "output.csv")]
    output: PathBuf,
    /// Request CSV. The default follows the selected mode.
    #[arg(long)]
    requests: Option<PathBuf>,
    /// Per-case JSON trace directory.
    #[arg(long, default_value = "code/traces")]
    traces: PathBuf,
    /// Report to write.
    #[arg(long, default_value = "code/evaluation/evaluation.md")]
    report: PathBuf,
    /// Check the published sample fixtures.
    #[arg(long)]
    samples: bool,
    /// Existing Postgres run to attach verdicts to.
    #[arg(long)]
    run_id: Option<i64>,
}

/// Checks every expected case, renders the report, and returns an error on failed cases.
#[tokio::main]
async fn main() -> Result<()> {
    ca_core::init_tracing();
    let args = Args::parse();
    let requests_path = args.requests.clone().unwrap_or_else(|| {
        PathBuf::from(if args.samples {
            "dataset/sample_marketing_requests.csv"
        } else {
            "dataset/marketing_requests.csv"
        })
    });
    let requests: Vec<Request> = csv::Reader::from_path(requests_path)?
        .deserialize()
        .collect::<Result<_, _>>()?;
    let plans = read_plans(&args.output)?;
    let gold = if args.samples {
        read_plans(Path::new("dataset/sample_output.csv"))?
    } else {
        BTreeMap::new()
    };
    if args.samples {
        ensure!(
            requests.len() == gold.len()
                && requests.iter().all(|request| gold.contains_key(&request.case_id)),
            "sample mode requires every reference sample case"
        );
    }
    let database_url = std::env::var("DATABASE_URL").ok().filter(|url| !url.is_empty());
    let pool = match database_url.as_deref() {
        Some(url) => Some(PgPool::connect(url).await?),
        None if args.samples => None,
        None => bail!("DATABASE_URL is required for scored SQL evaluation"),
    };
    let mut verdicts = BTreeMap::new();
    let sources = match &pool {
        Some(pool) if !args.samples => ca_eval::sources(pool).await?,
        _ => BTreeMap::new(),
    };
    for request in &requests {
        let mut verdict = Verdict::default();
        if let Some(plan) = plans.get(&request.case_id) {
            ca_eval::budget(request, plan, &mut verdict);
            if args.samples {
                let reference = gold.get(&request.case_id).context("missing reference sample")?;
                ca_eval::samples(plan, reference, &mut verdict);
            } else if let Some(pool) = &pool {
                ca_eval::review(pool, request, plan, &sources, &mut verdict)
                    .await
                    .with_context(|| format!("review {}", request.case_id))?;
                check_trace(&args.traces, &request.case_id, &mut verdict);
            }
        } else {
            verdict.decision.push("output row missing".into());
        }
        ensure!(
            verdicts.insert(request.case_id.clone(), verdict).is_none(),
            "duplicate request {}",
            request.case_id
        );
    }
    if !args.samples
        && let Some(pool) = &pool
    {
        check_pairs(pool, &requests, &plans, &mut verdicts).await?;
    }
    if let Some(directory) = args.report.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(directory)?;
    }
    fs::write(&args.report, ca_eval::report(&verdicts))?;
    let extras: Vec<_> = plans.keys().filter(|id| !verdicts.contains_key(*id)).collect();
    ensure!(extras.is_empty(), "unexpected output case IDs: {extras:?}");
    if let Some(pool) = pool {
        let store = Store::new(pool.clone());
        let run = match args.run_id {
            Some(id) => RunId(id),
            None => {
                let ids: Vec<_> = verdicts.keys().cloned().collect();
                let latest: Option<i64> = sqlx::query_scalar(
                    "SELECT run_id FROM run.cases WHERE case_id = ANY($1)
                     GROUP BY run_id HAVING count(*) = cardinality($1) ORDER BY run_id DESC LIMIT 1",
                )
                .bind(ids)
                .fetch_optional(&pool)
                .await?;
                match latest {
                    Some(id) => RunId(id),
                    None => store
                        .start_run(
                            ca_core::config::ModelMode::Replay,
                            &serde_json::json!({"command": "evaluate"}),
                            env!("CARGO_PKG_VERSION"),
                        )
                        .await
                        .context("no matching run in Postgres; supply --run-id or use the database owner")?,
                }
            }
        };
        let records = verdicts
            .iter()
            .map(|(case, verdict)| {
                let checks: BTreeMap<_, _> = verdict.checks().into_iter().collect();
                Ok((
                    case.clone(),
                    (verdict.status(), verdict.reason(), serde_json::to_value(checks)?),
                ))
            })
            .collect::<Result<_, serde_json::Error>>()?;
        store.save_verdicts(run, &records).await?;
    }
    ensure!(
        verdicts.values().all(|row| row.status() != "FAIL"),
        "evaluation failed for {} cases (see {})",
        verdicts.values().filter(|row| row.status() == "FAIL").count(),
        args.report.display()
    );
    Ok(())
}

/// Parses typed CSV rows and rejects duplicate IDs.
fn read_plans(path: &Path) -> Result<BTreeMap<String, OutputRow>> {
    let mut plans = BTreeMap::new();
    for row in ca_output::read_csv(fs::File::open(path).with_context(|| format!("open {}", path.display()))?)?
    {
        let id = row.case_id.clone();
        ensure!(
            plans.insert(id.clone(), row).is_none(),
            "duplicate output case {id}"
        );
    }
    Ok(plans)
}

/// Warns if a scored case lacks a complete JSON trace.
fn check_trace(directory: &Path, case: &str, verdict: &mut Verdict) {
    if case.is_empty()
        || !case
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        verdict.warnings.push("case ID cannot name a trace file".into());
        return;
    }
    let trace = fs::read(directory.join(format!("{case}.json")))
        .ok()
        .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok());
    let keys = [
        "retrieved",
        "spec",
        "evidence",
        "plan",
        "comparisons",
        "test",
        "narrative",
        "model_calls",
    ];
    if !trace.is_some_and(|trace| {
        keys.iter().all(|key| {
            trace
                .get(key)
                .is_some_and(|field| *key == "test" || !field.is_null())
        }) && trace.get("case_id").is_none_or(|id| id.as_str() == Some(case))
    }) {
        verdict.warnings.push("case trace missing or incomplete".into());
    }
}

/// Compares allocations on equivalent placements when requests differ by one fact.
async fn check_pairs(
    pool: &PgPool,
    requests: &[Request],
    plans: &BTreeMap<String, OutputRow>,
    verdicts: &mut BTreeMap<String, Verdict>,
) -> Result<()> {
    let placements: BTreeMap<String, String> = sqlx::query_as::<_, (String, String)>(
        "SELECT scope_id, (to_jsonb(s) - ARRAY['scope_id', 'case_id', 'eligible', 'max_spend_usd'])::text
         FROM dataset.case_scopes s",
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();
    let normalized = |plan: &OutputRow| {
        let mut sums = BTreeMap::new();
        for ((ad, scope), cents) in ca_eval::allocations(plan) {
            *sums
                .entry((
                    ad.to_owned(),
                    placements.get(scope).map_or(scope, String::as_str).to_owned(),
                ))
                .or_insert(0) += cents;
        }
        sums
    };
    let normalized_plans: BTreeMap<_, _> = plans.iter().map(|(id, plan)| (id, normalized(plan))).collect();
    let mut groups: BTreeMap<_, Vec<&Request>> = BTreeMap::new();
    for request in requests {
        groups.entry(&request.campaign_id).or_default().push(request);
    }
    for group in groups.values() {
        for (i, a) in group.iter().enumerate() {
            for b in &group[i + 1..] {
                let Some((fact, predicts_change)) = a.pair_fact(b) else {
                    continue;
                };
                let (Some(left), Some(right)) =
                    (normalized_plans.get(&a.case_id), normalized_plans.get(&b.case_id))
                else {
                    continue;
                };
                if predicts_change == (left == right) {
                    let observation = if predicts_change {
                        "identical allocations"
                    } else {
                        "different allocations"
                    };
                    for (case, peer) in [(&a.case_id, &b.case_id), (&b.case_id, &a.case_id)] {
                        if let Some(verdict) = verdicts.get_mut(case) {
                            let detail = match (fact, a.creative_requirement(), b.creative_requirement()) {
                                ("creative requirement", Some(left), Some(right)) => {
                                    format!("{fact}: {left} vs. {right}")
                                }
                                _ => fact.to_owned(),
                            };
                            verdict
                                .warnings
                                .push(format!("{observation} for peer {peer} ({detail})"));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

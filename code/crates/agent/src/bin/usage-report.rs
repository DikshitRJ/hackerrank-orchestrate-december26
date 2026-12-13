//! `usage-report`: writes `evaluation/usage_report.md` from the run's model calls.
//!
//! Reads `code/traces/usage.json` (written by `campaign-agent`). When `DATABASE_URL` is set and
//! the usage file names a run ID, it also checks that the totals equal the SQL sums in
//! `run.model_calls`. The one-time media index build is reported in its own section from the
//! token columns of the media index.
//!
//! Prices come from `MODEL_PRICES_JSON`, for example
//! `{"gpt-x": {"input_per_mtok": 0.4, "output_per_mtok": 1.6}}`; a model without a price costs 0.

use anyhow::{Context, Result};
use ca_agent::llm::ModelCall;
use clap::Parser;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(version, about = "Write the token usage and cost report of a run")]
struct Args {
    /// Usage file written by campaign-agent.
    #[arg(long, default_value = "code/traces/usage.json")]
    usage: PathBuf,
    /// Report path.
    #[arg(long, default_value = "code/evaluation/usage_report.md")]
    out: PathBuf,
    /// Media index with the token counts of the build.
    #[arg(long, default_value = ca_data::MEDIA_INDEX_PATH)]
    media_index: PathBuf,
}

#[derive(Debug, Deserialize)]
struct Usage {
    requests: usize,
    mode: String,
    #[serde(default)]
    run_id: Option<i64>,
    calls: Vec<ModelCall>,
}

#[derive(Debug, Deserialize, Clone, Copy, Default)]
struct Price {
    input_per_mtok: f64,
    output_per_mtok: f64,
}

#[derive(Debug, Default, Clone, Copy)]
struct Tally {
    calls: u64,
    cached: u64,
    input: u64,
    output: u64,
    cost: f64,
}

impl Tally {
    /// Adds one model call and its estimated cost to the tally.
    fn add(&mut self, input: u64, output: u64, cached: bool, price: Price) {
        self.calls += 1;
        self.cached += u64::from(cached);
        self.input += input;
        self.output += output;
        self.cost += input as f64 / 1e6 * price.input_per_mtok + output as f64 / 1e6 * price.output_per_mtok;
    }
    /// Adds another tally into this one.
    fn merge(&mut self, o: &Tally) {
        self.calls += o.calls;
        self.cached += o.cached;
        self.input += o.input;
        self.output += o.output;
        self.cost += o.cost;
    }
}

/// Sums the media index's description calls by provider and model.
///
/// # Errors
/// When the media index cannot be opened or read.
fn media_tallies(
    path: &std::path::Path,
    prices: &BTreeMap<String, Price>,
) -> Result<BTreeMap<String, Tally>> {
    let mut out: BTreeMap<String, Tally> = BTreeMap::new();
    if !path.exists() {
        return Ok(out);
    }
    let conn = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    for table in ["media_assets", "media_frames"] {
        let sql = format!(
            "SELECT model, input_tokens, output_tokens FROM {table} WHERE input_tokens > 0 OR output_tokens > 0"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
        })?;
        for row in rows {
            let (model, i, o) = row?;
            let p = prices.get(&model).copied().unwrap_or_default();
            out.entry(model).or_default().add(
                u64::try_from(i).unwrap_or(0),
                u64::try_from(o).unwrap_or(0),
                false,
                p,
            );
        }
    }
    Ok(out)
}

/// Writes a Markdown usage table with one row per provider and model, plus a total row.
fn table(s: &mut String, rows: &BTreeMap<(String, String), Tally>, total: &Tally) -> std::fmt::Result {
    writeln!(
        s,
        "| Provider | Model | Calls | From cache | Input tokens | Output tokens | Total tokens | Est. cost (USD) |"
    )?;
    writeln!(s, "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |")?;
    for ((provider, model), t) in rows {
        writeln!(
            s,
            "| {provider} | {model} | {} | {} | {} | {} | {} | {:.4} |",
            t.calls,
            t.cached,
            t.input,
            t.output,
            t.input + t.output,
            t.cost
        )?;
    }
    writeln!(
        s,
        "| **Total** | | {} | {} | {} | {} | {} | {:.4} |",
        total.calls,
        total.cached,
        total.input,
        total.output,
        total.input + total.output,
        total.cost
    )
}

/// Compares the run's totals with the `run` schema rows when `DATABASE_URL` is set.
///
/// Returns `None` without a database, otherwise a one-line verdict.
///
/// # Errors
/// When the query fails.
async fn sql_check(run_id: i64, total: &Tally) -> Result<Option<String>> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        return Ok(None);
    };
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await?;
    let row: (i64, Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT count(*), sum(input_tokens)::bigint, sum(output_tokens)::bigint FROM run.model_calls WHERE run_id = $1",
    )
    .bind(run_id)
    .fetch_one(&pool)
    .await?;
    let ok = u64::try_from(row.0).ok() == Some(total.calls)
        && u64::try_from(row.1.unwrap_or(0)).ok() == Some(total.input)
        && u64::try_from(row.2.unwrap_or(0)).ok() == Some(total.output);
    Ok(Some(format!(
        "SQL check against `run.model_calls` for run {run_id}: {} calls, {} input and {} output tokens. {}",
        row.0,
        row.1.unwrap_or(0),
        row.2.unwrap_or(0),
        if ok {
            "The totals match."
        } else {
            "MISMATCH with the usage file."
        }
    )))
}

/// Reads usage.json and the media index, and writes evaluation/usage_report.md.
///
/// # Errors
/// When an input cannot be read or the report cannot be written.
#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let usage: Usage = serde_json::from_slice(
        &std::fs::read(&args.usage).with_context(|| format!("read {}", args.usage.display()))?,
    )?;
    let prices: BTreeMap<String, Price> = std::env::var("MODEL_PRICES_JSON")
        .ok()
        .map(|s| serde_json::from_str(&s))
        .transpose()
        .context("MODEL_PRICES_JSON is not JSON")?
        .unwrap_or_default();
    let mut rows: BTreeMap<(String, String), Tally> = BTreeMap::new();
    let mut by_purpose: BTreeMap<String, Tally> = BTreeMap::new();
    let mut total = Tally::default();
    for c in &usage.calls {
        let p = prices.get(&c.model).copied().unwrap_or_default();
        rows.entry((c.provider.clone(), c.model.clone()))
            .or_default()
            .add(c.input_tokens, c.output_tokens, c.cached, p);
        by_purpose
            .entry(c.purpose.clone())
            .or_default()
            .add(c.input_tokens, c.output_tokens, c.cached, p);
    }
    for t in rows.values() {
        total.merge(t);
    }
    let n = usage.requests.max(1) as f64;
    let mut s = String::new();
    writeln!(s, "# Token usage and cost")?;
    writeln!(s)?;
    writeln!(
        s,
        "Run of `campaign-agent` that produced `output.csv`: {} requests, mode `{}`.",
        usage.requests,
        usage.mode.to_lowercase()
    )?;
    writeln!(s)?;
    writeln!(s, "## Agent run")?;
    writeln!(s)?;
    table(&mut s, &rows, &total)?;
    writeln!(s)?;
    writeln!(s, "| Per request | Value |")?;
    writeln!(s, "| --- | ---: |")?;
    writeln!(s, "| Model calls | {:.2} |", total.calls as f64 / n)?;
    writeln!(s, "| Input tokens | {:.1} |", total.input as f64 / n)?;
    writeln!(s, "| Output tokens | {:.1} |", total.output as f64 / n)?;
    writeln!(
        s,
        "| Total tokens | {:.1} |",
        (total.input + total.output) as f64 / n
    )?;
    writeln!(s, "| Est. cost (USD) | {:.6} |", total.cost / n)?;
    writeln!(s)?;
    writeln!(s, "### Calls by purpose")?;
    writeln!(s)?;
    writeln!(s, "| Purpose | Calls | Input tokens | Output tokens |")?;
    writeln!(s, "| --- | ---: | ---: | ---: |")?;
    for (k, t) in &by_purpose {
        writeln!(s, "| {k} | {} | {} | {} |", t.calls, t.input, t.output)?;
    }
    writeln!(s)?;
    let media = media_tallies(&args.media_index, &prices)?;
    if !media.is_empty() {
        let mut mt = Tally::default();
        let mrows: BTreeMap<(String, String), Tally> = media
            .iter()
            .map(|(m, t)| (("openai-compatible".to_owned(), m.clone()), *t))
            .collect();
        for t in mrows.values() {
            mt.merge(t);
        }
        writeln!(s, "## Media index build (one time, cached by file hash)")?;
        writeln!(s)?;
        writeln!(
            s,
            "The agent reads the stored descriptions; a run makes no vision calls."
        )?;
        writeln!(s)?;
        table(&mut s, &mrows, &mt)?;
        writeln!(s)?;
        writeln!(s, "## Total cost of the submission")?;
        writeln!(s)?;
        writeln!(
            s,
            "The submitted `output.csv` needs the agent run and the media index it reads, so both count."
        )?;
        writeln!(s)?;
        writeln!(
            s,
            "| Part | Calls | Input tokens | Output tokens | Est. cost (USD) | Per request (USD) |"
        )?;
        writeln!(s, "| --- | ---: | ---: | ---: | ---: | ---: |")?;
        let mut all = total;
        all.merge(&mt);
        for (label, t) in [
            ("Agent run", &total),
            ("Media index build (one time)", &mt),
            ("**Total**", &all),
        ] {
            writeln!(
                s,
                "| {label} | {} | {} | {} | {:.4} | {:.6} |",
                t.calls,
                t.input,
                t.output,
                t.cost,
                t.cost / n
            )?;
        }
        writeln!(s)?;
    }
    writeln!(s, "## Notes")?;
    writeln!(s)?;
    if prices.is_empty() {
        writeln!(
            s,
            "- No prices were set (`MODEL_PRICES_JSON`). Local models have no API cost, so the cost columns are 0."
        )?;
    } else {
        let list: Vec<String> = prices
            .iter()
            .map(|(m, p)| {
                format!(
                    "{m}: ${}/M input, ${}/M output",
                    p.input_per_mtok, p.output_per_mtok
                )
            })
            .collect();
        writeln!(s, "- Prices used (USD per million tokens): {}.", list.join("; "))?;
    }
    writeln!(
        s,
        "- Calls served from the response cache are counted with the tokens of the recorded call; they cost nothing again."
    )?;
    if total.calls > 0 && total.cached == total.calls {
        writeln!(
            s,
            "- Every call of this run came from the recordings of earlier live runs, so it made no new paid call. The tokens and costs above are those of the recorded calls: what the same run costs from an empty cache."
        )?;
    }
    writeln!(
        s,
        "- The decision model (OpenAI Decisions API or Laya) reports input tokens only, so its output tokens are 0."
    )?;
    if let Some(run) = usage.run_id
        && let Some(line) = sql_check(run, &total).await?
    {
        writeln!(s, "- {line}")?;
    }
    if let Some(dir) = args.out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&args.out, s)?;
    eprintln!("wrote {}", args.out.display());
    Ok(())
}

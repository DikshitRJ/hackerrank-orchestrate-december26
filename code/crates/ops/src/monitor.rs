//! Run metrics, thresholds and the plan-diff release gate.
//!
//! The module reads the trace files and `output.csv` of a run. It needs no database and no model.
//!
//! Imports: `csv` (output rows), `serde_json` (traces, thresholds, allocations), `anyhow`.
//! Exports: `cli`, `metrics`, `Metrics`, `Usage`.
//! Functions:
//! - `cli`: runs `metrics`, `check` or `gate`.
//! - `metrics`: computes the run metrics.
//! - `check`: compares metrics with thresholds.
//! - `gate`: compares the allocations of two output files.
//! - `plans`: reads the allocations of each case from an output file.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::Value;

/// The command line help.
const USAGE: &str = "usage: campaign-ops monitor \
    metrics --traces <dir> --output <csv> [--format json|prom] | \
    check --traces <dir> --output <csv> --thresholds <json> | \
    gate --baseline <csv> --candidate <csv> [--allow <file>]";

/// Model calls and tokens of one purpose.
#[derive(Debug, Default, Clone, Serialize)]
pub struct Usage {
    /// Number of calls, cached calls included.
    pub calls: u64,
    /// Calls answered from the cache.
    pub cached: u64,
    /// Input tokens.
    pub input_tokens: u64,
    /// Output tokens.
    pub output_tokens: u64,
}

/// The metrics of one run.
#[derive(Debug, Default, Serialize)]
pub struct Metrics {
    /// Number of trace files.
    pub cases: u64,
    /// Sentences that the parser did not read.
    pub unparsed_sentences: u64,
    /// Mean unparsed sentences for each case.
    pub unparsed_sentences_per_case: f64,
    /// The largest number of unparsed sentences in one case.
    pub unparsed_sentences_case_max: u64,
    /// Model extractions that the agent did not apply.
    pub flags: u64,
    /// Output rows with no funded amount.
    pub zero_funded: u64,
    /// Model exclusions that the agent rejected.
    pub rejected_exclusions: u64,
    /// Close calls where the agent kept the verdicts.
    pub kept_close_calls: u64,
    /// Rationales that come from the template.
    pub template_narratives: u64,
    /// Narrative drafts that the checks rejected.
    pub rejected_drafts: u64,
    /// Model calls, cached calls included.
    pub model_calls: u64,
    /// Input tokens of all calls.
    pub input_tokens: u64,
    /// Output tokens of all calls.
    pub output_tokens: u64,
    /// Cached calls divided by all calls.
    pub cache_hit_rate: f64,
    /// Sum of all allocations in the output file, in USD.
    pub total_funded_usd: f64,
    /// Calls and tokens for each purpose.
    pub by_purpose: BTreeMap<String, Usage>,
}

/// One allocation: ad, scope and amount in cents.
type Allocation = (String, String, i64);

/// Reads the allocations of each case from an output CSV.
///
/// # Errors
/// When the file, a column or an allocation is not readable, or a case occurs twice.
fn plans(path: &Path) -> Result<BTreeMap<String, BTreeSet<Allocation>>> {
    let mut reader =
        csv::Reader::from_path(path).with_context(|| format!("cannot read {}", path.display()))?;
    let headers = reader.headers()?.clone();
    let column = |name: &str| {
        headers
            .iter()
            .position(|h| h == name)
            .with_context(|| format!("{} has no column {name}", path.display()))
    };
    let (case, json) = (column("case_id")?, column("allocations_json")?);
    let mut plans = BTreeMap::new();
    for record in reader.records() {
        let record = record?;
        let id = record.get(case).context("row has no case_id")?.to_owned();
        let items: Vec<Value> = serde_json::from_str(record.get(json).unwrap_or_default())
            .with_context(|| format!("bad allocations_json of {id}"))?;
        let mut set = BTreeSet::new();
        for item in &items {
            let text = |v: &Value| v.as_str().map(str::to_owned);
            let (Some(ad), Some(scope), Some(usd)) = (
                text(&item["ad_variant_id"]),
                text(&item["scope"]["scope_id"]),
                item["allocation_usd"].as_f64(),
            ) else {
                anyhow::bail!("bad allocation in {id}: {item}");
            };
            #[allow(clippy::cast_possible_truncation)]
            let cents = (usd * 100.0).round() as i64;
            set.insert((ad, scope, cents));
        }
        anyhow::ensure!(plans.insert(id.clone(), set).is_none(), "{id} occurs twice");
    }
    Ok(plans)
}

/// Returns the items of a JSON array, or nothing.
fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// Computes the metrics from the trace directory and the output CSV.
///
/// # Errors
/// When the directory has no `case_*.json` trace, or a file is not readable.
pub fn metrics(traces: &Path, output: &Path) -> Result<Metrics> {
    let mut m = Metrics::default();
    let dir = std::fs::read_dir(traces).with_context(|| format!("cannot read {}", traces.display()))?;
    for entry in dir {
        let path = entry?.path();
        // The directory also holds run files such as `usage.json`.
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if !name.starts_with("case_") || path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let trace: Value = std::fs::read_to_string(&path)
            .map_err(anyhow::Error::from)
            .and_then(|text| Ok(serde_json::from_str(&text)?))
            .with_context(|| format!("bad trace {}", path.display()))?;
        m.cases += 1;
        let unparsed = items(&trace["spec"]["leftovers"]).count() as u64;
        m.unparsed_sentences += unparsed;
        m.unparsed_sentences_case_max = m.unparsed_sentences_case_max.max(unparsed);
        for line in items(&trace["cascade"]["decisions"]).filter_map(Value::as_str) {
            m.flags += u64::from(line.starts_with("llm extraction: not applied:"));
            m.kept_close_calls += u64::from(
                line.starts_with("decision_model: closest to requirement") && line.ends_with("verdicts kept"),
            );
        }
        for line in items(&trace["cascade"]["rejected"]).filter_map(Value::as_str) {
            m.rejected_exclusions +=
                u64::from(line.starts_with("exclusion of ") && line.contains(" rejected"));
        }
        m.template_narratives += u64::from(trace["narrative"]["source"] == "template");
        m.rejected_drafts += items(&trace["narrative"]["rejected_drafts"]).count() as u64;
        for call in items(&trace["model_calls"]) {
            let purpose = call["purpose"].as_str().unwrap_or("unknown").to_owned();
            let usage = m.by_purpose.entry(purpose).or_default();
            usage.calls += 1;
            usage.cached += u64::from(call["cached"] == true);
            usage.input_tokens += call["input_tokens"].as_u64().unwrap_or(0);
            usage.output_tokens += call["output_tokens"].as_u64().unwrap_or(0);
        }
    }
    anyhow::ensure!(m.cases > 0, "no traces in {}", traces.display());

    let mut cached = 0;
    for usage in m.by_purpose.values() {
        m.model_calls += usage.calls;
        m.input_tokens += usage.input_tokens;
        m.output_tokens += usage.output_tokens;
        cached += usage.cached;
    }
    let mut cents = 0;
    for allocations in plans(output)?.values() {
        let funded: i64 = allocations.iter().map(|a| a.2).sum();
        m.zero_funded += u64::from(funded == 0);
        cents += funded;
    }
    #[allow(clippy::cast_precision_loss)]
    {
        m.total_funded_usd = cents as f64 / 100.0;
        m.unparsed_sentences_per_case = m.unparsed_sentences as f64 / m.cases as f64;
        if m.model_calls > 0 {
            m.cache_hit_rate = cached as f64 / m.model_calls as f64;
        }
    }
    Ok(m)
}

/// Renders the metrics in the Prometheus text format.
///
/// # Errors
/// When the metrics do not serialize.
fn prometheus(m: &Metrics) -> Result<String> {
    let mut text = String::new();
    let value = serde_json::to_value(m)?;
    for (name, number) in value.as_object().into_iter().flatten() {
        if number.is_number() {
            writeln!(text, "campaign_{name} {number}")?;
        }
    }
    for (purpose, usage) in &m.by_purpose {
        let usage = serde_json::to_value(usage)?;
        for (name, number) in usage.as_object().into_iter().flatten() {
            writeln!(text, "campaign_purpose_{name}{{purpose=\"{purpose}\"}} {number}")?;
        }
    }
    Ok(text)
}

/// Compares the metrics with a JSON object of `<metric>_max` and `<metric>_min` limits.
///
/// # Errors
/// When a limit names no metric, or a metric breaks a limit. The message names each breach.
fn check(m: &Metrics, thresholds: &Path) -> Result<()> {
    let text = std::fs::read_to_string(thresholds)
        .with_context(|| format!("cannot read {}", thresholds.display()))?;
    let limits: BTreeMap<String, f64> = serde_json::from_str(&text)?;
    let value = serde_json::to_value(m)?;
    let mut breaches = Vec::new();
    for (key, limit) in &limits {
        let (name, is_max) = match (key.strip_suffix("_max"), key.strip_suffix("_min")) {
            (Some(name), _) => (name, true),
            (None, Some(name)) => (name, false),
            _ => anyhow::bail!("threshold {key} does not end in _max or _min"),
        };
        let actual = value[name]
            .as_f64()
            .with_context(|| format!("threshold {key} names no metric"))?;
        if (is_max && actual > *limit) || (!is_max && actual < *limit) {
            breaches.push(format!("{key} (value {actual}, limit {limit})"));
        }
    }
    anyhow::ensure!(breaches.is_empty(), "breached: {}", breaches.join(", "));
    println!("{} thresholds hold for {} cases", limits.len(), m.cases);
    Ok(())
}

/// Formats the allocations of one case, or `absent` when the file has no row for it.
fn describe(plan: Option<&BTreeSet<Allocation>>) -> String {
    let Some(plan) = plan else {
        return "absent".to_owned();
    };
    let parts: Vec<String> = plan
        .iter()
        .map(|(ad, scope, cents)| format!("{ad}@{scope}=${}.{:02}", cents / 100, cents % 100))
        .collect();
    format!("[{}]", parts.join(", "))
}

/// Compares the allocations of each case and lists every changed case.
///
/// The allow file has one case ID on each line. Lines that start with `#` are comments.
///
/// # Errors
/// When a changed case is not in the allow file. The message names those cases.
fn gate(baseline: &Path, candidate: &Path, allow: Option<&Path>) -> Result<()> {
    let allowed = match allow {
        Some(path) => {
            std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?
        }
        None => String::new(),
    };
    let allowed: BTreeSet<&str> = allowed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    let (before, after) = (plans(baseline)?, plans(candidate)?);
    let cases: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let (mut changed, mut blocked) = (0, Vec::new());
    for case in &cases {
        let (old, new) = (before.get(*case), after.get(*case));
        if old == new {
            continue;
        }
        changed += 1;
        let verdict = if allowed.contains(case.as_str()) {
            "allowed"
        } else {
            blocked.push(case.as_str());
            "BLOCKED"
        };
        println!("{verdict} {case}: {} -> {}", describe(old), describe(new));
    }
    println!(
        "{} cases compared, {changed} changed, {} blocked",
        cases.len(),
        blocked.len()
    );
    anyhow::ensure!(
        blocked.is_empty(),
        "unexplained plan changes: {}",
        blocked.join(", ")
    );
    Ok(())
}

/// Runs a `campaign-ops monitor` command.
///
/// # Errors
/// When the arguments are wrong, a file is not readable, a threshold is breached or the gate
/// finds a change that is not allowed.
pub async fn cli(args: Vec<String>) -> Result<()> {
    let (command, rest) = args.split_first().context(USAGE)?;
    let known: &[&str] = match command.as_str() {
        "metrics" => &["--traces", "--output", "--format"],
        "check" => &["--traces", "--output", "--thresholds"],
        "gate" => &["--baseline", "--candidate", "--allow"],
        _ => anyhow::bail!(USAGE),
    };
    let mut flags = BTreeMap::new();
    for pair in rest.chunks(2) {
        let [name, value] = pair else {
            anyhow::bail!(USAGE);
        };
        anyhow::ensure!(known.contains(&name.as_str()), "unknown flag {name}. {USAGE}");
        flags.insert(name.as_str(), value.as_str());
    }
    let path = |name: &str| {
        flags
            .get(name)
            .map(Path::new)
            .with_context(|| format!("missing {name}. {USAGE}"))
    };
    match command.as_str() {
        "gate" => gate(
            path("--baseline")?,
            path("--candidate")?,
            flags.get("--allow").map(Path::new),
        ),
        "check" => check(
            &metrics(path("--traces")?, path("--output")?)?,
            path("--thresholds")?,
        ),
        _ => {
            let m = metrics(path("--traces")?, path("--output")?)?;
            match flags.get("--format").copied().unwrap_or("json") {
                "json" => println!("{}", serde_json::to_string_pretty(&m)?),
                "prom" => print!("{}", prometheus(&m)?),
                other => anyhow::bail!("unknown format {other}"),
            }
            Ok(())
        }
    }
}

//! Review queue for trace flags and the golden set.
//!
//! A trace records what the agent could not apply or had to overrule. `import` turns these records
//! into rows of `ops.flags`. A reviewer resolves a row, and the answer is appended to the golden
//! set as one JSON line.
//!
//! Imports: `sqlx` (the `ops.flags` table), `serde_json` (traces and golden lines), `chrono`
//! (the resolution time).
//! Exports:
//! - `Flag`: one row of the queue.
//! - `ImportReport`: the counts of one import.
//! - `DEFAULT_GOLDEN`: the default golden-set path.
//! - `parse`, `import`, `list`, `resolve`, `cli`.
//!
//! Functions:
//! - `parse`: the flags of one trace.
//! - `import`: adds the new flags of a trace directory.
//! - `list`: reads rows by status and kind.
//! - `resolve`: closes a row and appends it to the golden set.
//! - `append_golden`: writes one line unless the file has the flag.
//! - `options`: reads `--name value` pairs.
//! - `cli`: runs a `campaign-ops flags` command.

use std::collections::{BTreeSet, HashMap};
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use sqlx::PgPool;

/// The golden set, relative to the repository root.
pub const DEFAULT_GOLDEN: &str = "code/golden/resolved_flags.jsonl";

/// The command usage.
const USAGE: &str = "usage: flags import --traces <dir> | flags list [--status s] [--kind k] | \
    flags resolve <id> --verdict real|false_alarm --resolution <text> --by <name> [--golden <path>]";

/// One row of the review queue.
#[derive(Debug)]
pub struct Flag {
    /// Row id, used by `resolve`.
    pub id: i64,
    /// The case that raised the flag.
    pub case_id: String,
    /// One of the four flag kinds.
    pub kind: String,
    /// The trace record.
    pub text: String,
    /// `open`, `resolved` or `dismissed`.
    pub status: String,
    /// `real` or `false_alarm` after review.
    pub verdict: Option<String>,
}

/// The counts of one import.
#[derive(Debug)]
pub struct ImportReport {
    /// Trace files read.
    pub files: usize,
    /// Flags found in the files.
    pub found: usize,
    /// Rows added by this import.
    pub added: u64,
    /// Cases with at least one flag.
    pub cases: usize,
}

/// Returns the flags of one trace as `(kind, text)` pairs.
pub fn parse(trace: &Value) -> Vec<(&'static str, String)> {
    let strings = |key: &str| {
        trace["cascade"][key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
    };
    let mut flags = Vec::new();
    for line in strings("decisions") {
        if line.starts_with("llm extraction: not applied: ") {
            flags.push(("extraction_not_applied", line.to_owned()));
        } else if line.starts_with("decision_model: closest to requirement")
            && line.ends_with("verdicts kept")
        {
            flags.push(("close_call_kept", line.to_owned()));
        }
    }
    for line in strings("rejected") {
        if line.starts_with("exclusion of ") && line.contains(" rejected") {
            flags.push(("exclusion_rejected", line.to_owned()));
        }
    }
    if trace["narrative"]["source"] == "template" {
        flags.push(("template_narrative", "narrative source is template".to_owned()));
    }
    flags
}

/// Adds the flags of every `case_*.json` file in `dir`. Rows that exist stay unchanged.
///
/// # Errors
/// When a file cannot be read, is not a trace, or the database fails. Then no row is added.
pub async fn import(pool: &PgPool, dir: &Path) -> Result<ImportReport> {
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if name.starts_with("case_") && name.ends_with(".json") {
            paths.push(path);
        }
    }
    paths.sort();
    if paths.is_empty() {
        bail!("no case_*.json files in {}", dir.display());
    }
    let mut report = ImportReport {
        files: paths.len(),
        found: 0,
        added: 0,
        cases: 0,
    };
    let mut cases = BTreeSet::new();
    let mut tx = pool.begin().await?;
    for path in &paths {
        let trace: Value = serde_json::from_slice(&std::fs::read(path)?)
            .with_context(|| format!("bad JSON in {}", path.display()))?;
        let case_id = trace["case_id"]
            .as_str()
            .with_context(|| format!("no case_id in {}", path.display()))?;
        for (kind, text) in parse(&trace) {
            report.found += 1;
            cases.insert(case_id.to_owned());
            report.added += sqlx::query(
                "INSERT INTO ops.flags (case_id, kind, text) VALUES ($1, $2, $3) \
                 ON CONFLICT (case_id, kind, text) DO NOTHING",
            )
            .bind(case_id)
            .bind(kind)
            .bind(text)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        }
    }
    tx.commit().await?;
    report.cases = cases.len();
    Ok(report)
}

/// Reads rows in case order, filtered by status and kind when they are given.
///
/// # Errors
/// When the query fails.
pub async fn list(pool: &PgPool, status: Option<&str>, kind: Option<&str>) -> Result<Vec<Flag>> {
    let rows: Vec<(i64, String, String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, case_id, kind, text, status, verdict FROM ops.flags \
         WHERE ($1::text IS NULL OR status = $1) AND ($2::text IS NULL OR kind = $2) \
         ORDER BY case_id, kind, id",
    )
    .bind(status)
    .bind(kind)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, case_id, kind, text, status, verdict)| Flag {
            id,
            case_id,
            kind,
            text,
            status,
            verdict,
        })
        .collect())
}

/// Resolves one open flag and appends it to the golden set at `golden`.
///
/// # Errors
/// When the verdict is unknown, no open flag has the id, or the file cannot be written. The flag
/// then stays open.
pub async fn resolve(
    pool: &PgPool,
    id: i64,
    verdict: &str,
    resolution: &str,
    by: &str,
    golden: &Path,
) -> Result<()> {
    if !matches!(verdict, "real" | "false_alarm") {
        bail!("verdict must be real or false_alarm, not {verdict}");
    }
    let mut tx = pool.begin().await?;
    let row: Option<(String, String, String)> = sqlx::query_as(
        "UPDATE ops.flags SET status = 'resolved', verdict = $2, resolution = $3, \
         resolved_by = $4, resolved_at = now() WHERE id = $1 AND status = 'open' \
         RETURNING case_id, kind, text",
    )
    .bind(id)
    .bind(verdict)
    .bind(resolution)
    .bind(by)
    .fetch_optional(&mut *tx)
    .await?;
    let (case_id, kind, text) = row.with_context(|| format!("no open flag with id {id}"))?;
    let entry = json!({
        "case_id": case_id,
        "kind": kind,
        "text": text,
        "verdict": verdict,
        "resolution": resolution,
        "resolved_by": by,
        "resolved_at": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    });
    append_golden(golden, &entry)?;
    tx.commit().await?;
    Ok(())
}

/// Appends `entry` as one line, unless the file already has the same case, kind and text.
///
/// # Errors
/// When the file cannot be read or written.
fn append_golden(path: &Path, entry: &Value) -> Result<()> {
    let old = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    let known = old
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .any(|e| ["case_id", "kind", "text"].iter().all(|k| e[k] == entry[k]));
    if known {
        println!("the golden set already has this flag");
        return Ok(());
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .with_context(|| format!("cannot write {}", path.display()))?;
    let gap = if old.is_empty() || old.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    writeln!(file, "{gap}{entry}")?;
    Ok(())
}

/// Reads `--name value` pairs.
///
/// # Errors
/// When a name is not in `allowed` or has no value.
fn options<'a>(args: &'a [String], allowed: &[&str]) -> Result<HashMap<&'a str, &'a str>> {
    let mut found = HashMap::new();
    for pair in args.chunks(2) {
        let [name, value] = pair else { bail!("{USAGE}") };
        if !allowed.contains(&name.as_str()) {
            bail!("unknown option {name}; {USAGE}");
        }
        found.insert(name.as_str(), value.as_str());
    }
    Ok(found)
}

/// Runs a `campaign-ops flags` command.
///
/// # Errors
/// On a bad command line, or when the database or a file fails.
pub async fn cli(args: Vec<String>) -> Result<()> {
    let Some((command, rest)) = args.split_first() else {
        bail!("{USAGE}")
    };
    match command.as_str() {
        "import" => {
            let opts = options(rest, &["--traces"])?;
            let dir = opts.get("--traces").context(USAGE)?;
            let pool = crate::db::connect().await?;
            crate::db::migrate(&pool).await?;
            let start = std::time::Instant::now();
            let r = import(&pool, Path::new(dir)).await?;
            println!(
                "files {}, flags {}, added {}, cases {}, seconds {:.2}",
                r.files,
                r.found,
                r.added,
                r.cases,
                start.elapsed().as_secs_f64()
            );
        }
        "list" => {
            let opts = options(rest, &["--status", "--kind"])?;
            let pool = crate::db::connect().await?;
            crate::db::migrate(&pool).await?;
            let rows = list(&pool, opts.get("--status").copied(), opts.get("--kind").copied()).await?;
            for f in &rows {
                println!(
                    "{}\t{}\t{}\t{}\t{}\t{}",
                    f.id,
                    f.case_id,
                    f.kind,
                    f.status,
                    f.verdict.as_deref().unwrap_or("-"),
                    f.text
                );
            }
            println!("{} flags", rows.len());
        }
        "resolve" => {
            let (id, rest) = rest.split_first().context(USAGE)?;
            let id: i64 = id.parse().with_context(|| format!("bad id {id}"))?;
            let opts = options(rest, &["--verdict", "--resolution", "--by", "--golden"])?;
            let verdict = opts.get("--verdict").context(USAGE)?;
            let resolution = opts.get("--resolution").context(USAGE)?;
            let by = opts.get("--by").context(USAGE)?;
            let golden = opts.get("--golden").copied().unwrap_or(DEFAULT_GOLDEN);
            let pool = crate::db::connect().await?;
            crate::db::migrate(&pool).await?;
            resolve(&pool, id, verdict, resolution, by, Path::new(golden)).await?;
            println!("flag {id} resolved as {verdict}");
        }
        other => bail!("unknown command {other}; {USAGE}"),
    }
    Ok(())
}

//! Durable job queue in `ops.jobs`, with report-triggered replans.
//!
//! Workers claim jobs with `FOR UPDATE SKIP LOCKED`, so several workers can run. A failed job
//! waits for an exponential delay. A job of a dead worker returns to the queue.
//!
//! Imports: `sqlx` (the queue), `rusqlite` and `csv` (report links in the dataset), `tokio`
//! (workers and commands), `serde_json` (payloads).
//! Exports:
//! - [`enqueue`], [`claim`], [`complete`], [`fail`], [`recover`]: job state changes.
//! - [`work`]: the worker loop.
//! - [`Reports`], [`Affected`], [`replan`]: from new reports to replan jobs.
//! - [`Job`], [`BACKOFF_BASE_SECS`], [`cli`].

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

/// Base of the retry delay in seconds. The delay is `base * 2^attempts`.
pub const BACKOFF_BASE_SECS: i64 = 30;

/// How often a worker marks its running job as alive.
const HEARTBEAT: Duration = Duration::from_secs(30);

/// A claimed job.
#[derive(Debug, Clone)]
pub struct Job {
    /// Row ID.
    pub id: i64,
    /// Job kind.
    pub kind: String,
    /// Idempotency key.
    pub key: String,
    /// Arguments.
    pub payload: Value,
    /// Claims made so far, this one included.
    pub attempts: i32,
}

/// Queues a job unless an open job (queued or running) has the same kind and key.
///
/// # Arguments
/// * `pool` - the database.
/// * `kind` - the job kind, for example `replan` or `index_media`.
/// * `key` - the idempotency key, for example a case ID or a media path with its hash.
/// * `payload` - the job's arguments.
///
/// # Returns
/// The new job's ID, or `None` when an open job with the key exists.
///
/// # Errors
/// When the insert fails.
pub async fn enqueue(
    pool: &PgPool,
    kind: &str,
    key: &str,
    payload: &serde_json::Value,
) -> Result<Option<i64>> {
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO ops.jobs (kind, idem_key, payload) VALUES ($1, $2, $3)
         ON CONFLICT (kind, idem_key) WHERE status IN ('queued', 'running') DO NOTHING RETURNING id",
    )
    .bind(kind)
    .bind(key)
    .bind(payload)
    .fetch_optional(pool)
    .await?;
    Ok(id)
}

/// Takes the oldest ready job of the kinds and marks it as running.
///
/// # Arguments
/// * `pool` - the database.
/// * `kinds` - the job kinds this worker handles.
///
/// # Returns
/// The job, or `None` when no job is ready. Two callers never get the same job.
///
/// # Errors
/// When the update fails.
pub async fn claim(pool: &PgPool, kinds: &[&str]) -> Result<Option<Job>> {
    let row: Option<(i64, String, String, Value, i32)> = sqlx::query_as(
        "UPDATE ops.jobs SET status = 'running', attempts = attempts + 1,
                payload = payload - 'rerun', updated_at = now()
         WHERE id = (SELECT id FROM ops.jobs
                     WHERE status = 'queued' AND run_after <= now() AND kind = ANY($1)
                     ORDER BY run_after, id FOR UPDATE SKIP LOCKED LIMIT 1)
         RETURNING id, kind, idem_key, payload, attempts",
    )
    .bind(kinds)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id, kind, key, payload, attempts)| Job {
        id,
        kind,
        key,
        payload,
        attempts,
    }))
}

/// Marks a running job as done. A job that got new data while it ran is queued again.
///
/// # Errors
/// When the update fails.
pub async fn complete(pool: &PgPool, id: i64) -> Result<()> {
    sqlx::query(
        "UPDATE ops.jobs SET
             status = CASE WHEN payload ? 'rerun' THEN 'queued' ELSE 'done' END,
             attempts = CASE WHEN payload ? 'rerun' THEN 0 ELSE attempts END,
             run_after = now(), last_error = NULL, updated_at = now()
         WHERE id = $1 AND status = 'running'",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Records a failed attempt. The job waits `base * 2^attempts` seconds, or becomes `failed`
/// when it has no attempts left.
///
/// # Arguments
/// * `pool` - the database.
/// * `id` - the running job.
/// * `error` - why the attempt failed.
///
/// # Errors
/// When the update fails.
pub async fn fail(pool: &PgPool, id: i64, error: &str) -> Result<()> {
    sqlx::query(
        "UPDATE ops.jobs SET
             status = CASE WHEN attempts >= max_attempts AND NOT payload ? 'rerun'
                           THEN 'failed' ELSE 'queued' END,
             attempts = CASE WHEN attempts >= max_attempts AND payload ? 'rerun'
                             THEN 0 ELSE attempts END,
             run_after = now() + make_interval(secs => $3 * power(2, attempts)),
             last_error = $2, updated_at = now()
         WHERE id = $1 AND status = 'running'",
    )
    .bind(id)
    .bind(error)
    .bind(BACKOFF_BASE_SECS)
    .execute(pool)
    .await?;
    Ok(())
}

/// Returns jobs with no heartbeat for five minutes to the queue, or fails them when they have
/// no attempts left.
///
/// # Returns
/// The number of jobs recovered.
///
/// # Errors
/// When the update fails.
pub async fn recover(pool: &PgPool, kinds: &[&str]) -> Result<u64> {
    let done = sqlx::query(
        "UPDATE ops.jobs SET
             status = CASE WHEN attempts >= max_attempts THEN 'failed' ELSE 'queued' END,
             run_after = now(), last_error = 'worker stopped', updated_at = now()
         WHERE status = 'running' AND kind = ANY($1)
           AND updated_at < now() - interval '5 minutes'",
    )
    .bind(kinds)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// Fills `{case_id}` and `{as_of}` in a command template.
///
/// The case ID is the payload's `case_id`, or the job key. Values go into a shell line, so only
/// letters, digits and `_.:-` are allowed.
///
/// # Errors
/// When a value that the template uses is missing or has another character.
fn render(template: &str, job: &Job) -> Result<String> {
    let mut command = template.to_owned();
    for (name, fallback) in [("case_id", Some(job.key.as_str())), ("as_of", None)] {
        let slot = format!("{{{name}}}");
        if !command.contains(&slot) {
            continue;
        }
        let value = job.payload[name]
            .as_str()
            .or(fallback)
            .with_context(|| format!("job has no {name}"))?;
        let safe = |c: char| c.is_ascii_alphanumeric() || "_.:-".contains(c);
        if value.is_empty() || !value.chars().all(safe) {
            bail!("unsafe {name}: {value:?}");
        }
        command = command.replace(&slot, value);
    }
    Ok(command)
}

/// Runs a job's command through `sh -c` and keeps the job's heartbeat.
///
/// # Errors
/// When the command cannot start or does not exit with 0.
async fn run(pool: &PgPool, job: &Job, template: &str) -> Result<()> {
    let mut child = tokio::process::Command::new("sh")
        .arg("-c")
        .arg(render(template, job)?)
        .spawn()
        .context("cannot start sh")?;
    let status = loop {
        match tokio::time::timeout(HEARTBEAT, child.wait()).await {
            Ok(status) => break status?,
            Err(_) => {
                sqlx::query("UPDATE ops.jobs SET updated_at = now() WHERE id = $1")
                    .bind(job.id)
                    .execute(pool)
                    .await?;
            }
        }
    };
    if !status.success() {
        bail!("command ended with {status}");
    }
    Ok(())
}

/// One worker: claims and runs jobs until none is ready (`once`) or forever.
async fn worker(pool: PgPool, kinds: Vec<String>, command: String, once: bool) -> Result<()> {
    let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
    loop {
        recover(&pool, &kinds).await?;
        let Some(job) = claim(&pool, &kinds).await? else {
            if once {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        };
        match run(&pool, &job, &command).await {
            Ok(()) => complete(&pool, job.id).await?,
            Err(e) => {
                eprintln!("job {} ({} {}): {e:#}", job.id, job.kind, job.key);
                fail(&pool, job.id, &format!("{e:#}")).await?;
            }
        }
    }
}

/// Runs `concurrency` workers that execute `command` once per job.
///
/// # Arguments
/// * `pool` - the database.
/// * `kinds` - the job kinds to handle.
/// * `command` - a shell line; `{case_id}` and `{as_of}` come from the job.
/// * `once` - stop when no job is ready.
/// * `concurrency` - the number of parallel workers, at least one.
///
/// # Errors
/// When the database fails. A failed command fails its job only.
pub async fn work(
    pool: &PgPool,
    kinds: &[String],
    command: &str,
    once: bool,
    concurrency: usize,
) -> Result<()> {
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..concurrency.max(1) {
        set.spawn(worker(pool.clone(), kinds.to_vec(), command.to_owned(), once));
    }
    while let Some(done) = set.join_next().await {
        done??;
    }
    Ok(())
}

/// A case that new or corrected reports affect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Affected {
    /// The scored case.
    pub case_id: String,
    /// The new evidence cutoff: the case's `as_of`, or the latest report date if later.
    pub as_of: String,
    /// The reports that affect the case.
    pub report_ids: Vec<String>,
}

/// The links from report IDs to scored cases.
///
/// A report belongs to a delivery, and a delivery to a scope. A report affects the case that
/// owns the scope, and every case whose question names the delivery.
#[derive(Debug, Default)]
pub struct Reports {
    /// Report ID to delivery ID and report date.
    reports: BTreeMap<String, (String, String)>,
    /// Delivery ID to the cases it affects.
    cases_of: BTreeMap<String, BTreeSet<String>>,
    /// Case ID to its `as_of`.
    as_of: BTreeMap<String, String>,
}

/// Reads rows of up to three text columns from one SQLite file. A NULL reads as empty text.
fn rows(file: &Path, sql: &str) -> Result<Vec<Vec<String>>> {
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY;
    let db = rusqlite::Connection::open_with_flags(file, flags)
        .with_context(|| format!("cannot open {}", file.display()))?;
    let mut statement = db.prepare(sql)?;
    let n = statement.column_count();
    let rows = statement.query_map([], |r| {
        (0..n)
            .map(|i| Ok(r.get::<_, Option<String>>(i)?.unwrap_or_default()))
            .collect::<rusqlite::Result<Vec<String>>>()
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

impl Reports {
    /// Loads the links from the dataset folder.
    ///
    /// # Errors
    /// When a file or a column is missing.
    pub fn load(dataset: &Path) -> Result<Self> {
        let mut data = Self::default();
        let mut csv = csv::Reader::from_path(dataset.join("marketing_requests.csv"))?;
        let header = csv.headers()?.clone();
        let column = |name: &str| {
            header
                .iter()
                .position(|h| h == name)
                .with_context(|| format!("no column {name}"))
        };
        let (case_at, as_of_at, question_at) = (column("case_id")?, column("as_of")?, column("question")?);
        let mention = regex::Regex::new(r"delivery_\d+")?;
        for record in csv.records() {
            let record = record?;
            let case = record[case_at].to_owned();
            for found in mention.find_iter(&record[question_at]) {
                data.cases_of
                    .entry(found.as_str().to_owned())
                    .or_default()
                    .insert(case.clone());
            }
            data.as_of.insert(case, record[as_of_at].to_owned());
        }
        let scopes: BTreeMap<String, String> = rows(
            &dataset.join("case_scopes.sqlite"),
            "SELECT scope_id, case_id FROM case_scopes",
        )?
        .into_iter()
        .map(|r| (r[0].clone(), r[1].clone()))
        .collect();
        for r in rows(
            &dataset.join("delivery_report.sqlite"),
            "SELECT delivery_id, scope_id FROM delivery_report",
        )? {
            // Peer scopes have no case, and sample cases are not scored.
            if let Some(case) = scopes.get(&r[1]).filter(|c| data.as_of.contains_key(*c)) {
                data.cases_of
                    .entry(r[0].clone())
                    .or_default()
                    .insert(case.clone());
            }
        }
        for (file, table) in [
            ("outcome_reports.sqlite", "outcome_reports"),
            ("secondary_reports.sqlite", "secondary_reports"),
        ] {
            let sql = format!("SELECT report_id, delivery_id, reported_on FROM {table}");
            for r in rows(&dataset.join(file), &sql)? {
                data.reports.insert(r[0].clone(), (r[1].clone(), r[2].clone()));
            }
        }
        Ok(data)
    }

    /// Returns every report ID.
    pub fn report_ids(&self) -> Vec<String> {
        self.reports.keys().cloned().collect()
    }

    /// Finds the cases that the reports affect, one entry per case.
    ///
    /// # Errors
    /// When a report ID is not in the dataset.
    pub fn affected(&self, report_ids: &[String]) -> Result<Vec<Affected>> {
        let mut cases = BTreeMap::<&str, Affected>::new();
        for id in report_ids {
            let (delivery, reported_on) = self
                .reports
                .get(id)
                .with_context(|| format!("unknown report {id}"))?;
            for case in self.cases_of.get(delivery).into_iter().flatten() {
                let entry = cases.entry(case).or_insert_with(|| Affected {
                    case_id: case.clone(),
                    as_of: self.as_of.get(case).cloned().unwrap_or_default(),
                    report_ids: Vec::new(),
                });
                if *reported_on > entry.as_of {
                    entry.as_of.clone_from(reported_on);
                }
                entry.report_ids.push(id.clone());
            }
        }
        Ok(cases.into_values().collect())
    }
}

/// Queues a replan of one case, or adds the reports to its open job.
///
/// The open job keeps the latest `as_of` and all report IDs. A running job runs once more.
///
/// # Returns
/// `true` when a new job was queued.
///
/// # Errors
/// When the database fails.
pub async fn replan(pool: &PgPool, kind: &str, case: &Affected) -> Result<bool> {
    let payload = json!({
        "case_id": case.case_id,
        "as_of": case.as_of,
        "report_ids": case.report_ids,
    });
    loop {
        if enqueue(pool, kind, &case.case_id, &payload).await?.is_some() {
            return Ok(true);
        }
        let merged = sqlx::query(
            "UPDATE ops.jobs SET payload = payload || jsonb_build_object(
                 'as_of', GREATEST(payload->>'as_of', $3),
                 'report_ids', (SELECT jsonb_agg(DISTINCT x ORDER BY x) FROM
                     jsonb_array_elements_text(COALESCE(payload->'report_ids', '[]') || $4) AS x))
                 || CASE WHEN status = 'running' THEN '{\"rerun\": true}'::jsonb
                         ELSE '{}'::jsonb END
             WHERE kind = $1 AND idem_key = $2 AND status IN ('queued', 'running')",
        )
        .bind(kind)
        .bind(&case.case_id)
        .bind(&case.as_of)
        .bind(json!(case.report_ids))
        .execute(pool)
        .await?;
        // No open job left: it finished between the two statements, so queue a new one.
        if merged.rows_affected() > 0 {
            return Ok(false);
        }
    }
}

/// Returns the value that follows a flag.
fn value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == flag)?;
    args.get(at + 1).map(String::as_str)
}

/// Splits a comma list.
fn list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Runs a `campaign-ops queue` command: `ingest`, `work` or `status`.
///
/// # Errors
/// On wrong arguments, a database failure or a dataset that cannot be read.
pub async fn cli(args: Vec<String>) -> anyhow::Result<()> {
    const USAGE: &str = "usage: queue ingest --report-ids <id,...> [--dataset dataset] | \
        work --command <template> [--kinds replan] [--once] [--concurrency N] | status";
    let command = args.first().map(String::as_str).context(USAGE)?;
    let connect = || async {
        let pool = crate::db::connect().await?;
        crate::db::migrate(&pool).await?;
        anyhow::Ok(pool)
    };
    match command {
        "ingest" => {
            let ids = list(value(&args, "--report-ids").context(USAGE)?);
            let dataset = value(&args, "--dataset").unwrap_or("dataset");
            let cases = Reports::load(Path::new(dataset))?.affected(&ids)?;
            let pool = connect().await?;
            let mut new = 0;
            for case in &cases {
                new += usize::from(replan(&pool, "replan", case).await?);
                println!("{} as_of={}", case.case_id, case.as_of);
            }
            println!(
                "reports={} cases={} queued={new} merged={}",
                ids.len(),
                cases.len(),
                cases.len() - new
            );
        }
        "work" => {
            let template = value(&args, "--command").context(USAGE)?;
            let kinds = list(value(&args, "--kinds").unwrap_or("replan"));
            let concurrency = value(&args, "--concurrency").unwrap_or("1").parse()?;
            let once = args.iter().any(|a| a == "--once");
            work(&connect().await?, &kinds, template, once, concurrency).await?;
        }
        "status" => {
            let counts: Vec<(String, String, i64)> =
                sqlx::query_as("SELECT kind, status, count(*) FROM ops.jobs GROUP BY 1, 2 ORDER BY 1, 2")
                    .fetch_all(&connect().await?)
                    .await?;
            for (kind, status, n) in counts {
                println!("{kind} {status} {n}");
            }
        }
        _ => bail!(USAGE),
    }
    Ok(())
}

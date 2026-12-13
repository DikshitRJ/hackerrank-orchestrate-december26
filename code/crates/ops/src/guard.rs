//! Spend policy, approval queue, dry run and kill switch.
//!
//! The guard reads the plans in an output CSV and the budgets in the requests CSV. [`evaluate`]
//! gives each plan a [`Verdict`]. `check` records the verdicts in `ops.approvals`, and a person
//! approves or rejects the pending rows.
//!
//! Imports: `sqlx` (the approvals table), `csv` and `serde_json` (the inputs), [`crate::db`].
//! Exports: `Allocation`, `Scope`, `Plan`, `Policy`, `Verdict`, `evaluate`, `kill_switch`, `cli`.
//! Functions: `evaluate` judges one plan; `kill_switch` reads the environment; `cli` runs a
//! command; `check`, `record`, `list`, `decide`, `read_plans` and `take` serve `cli`.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use sqlx::types::Json;

/// Rounding tolerance for sums of dollar amounts.
const TOLERANCE_USD: f64 = 0.005;

/// The command summary for wrong input.
const USAGE: &str = "usage: guard check --output <csv> --requests <csv> [--policy <json>] \
[--dry-run] | list [--status s] | approve <id> --by <name> | reject <id> --by <name> --reason <text>";

/// The scope of an allocation, as the output contract writes it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scope {
    /// The dataset id of the scope.
    pub scope_id: String,
}

/// The money for one ad in one scope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Allocation {
    /// The dataset id of the ad.
    pub ad_variant_id: String,
    /// Where the ad runs.
    pub scope: Scope,
    /// The amount in US dollars.
    pub allocation_usd: f64,
}

/// The plan of one case.
#[derive(Debug, Clone)]
pub struct Plan {
    /// The case that asked for the plan.
    pub case_id: String,
    /// The allocations of the plan. An empty list spends nothing.
    pub allocations: Vec<Allocation>,
}

impl Plan {
    /// The total spend of the plan in US dollars.
    #[must_use]
    pub fn total_usd(&self) -> f64 {
        self.allocations.iter().map(|a| a.allocation_usd).sum()
    }
}

/// The spend limits. A JSON file can set each field; a missing field keeps its default.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    /// The largest part of the budget that one ad can get, from 0 to 1.
    pub max_share_per_ad: f64,
    /// A plan with a larger total needs the approval of a person.
    pub approval_threshold_usd: f64,
}

impl Default for Policy {
    /// One ad can get the whole budget, and totals above $150 need approval.
    fn default() -> Self {
        Self {
            max_share_per_ad: 1.0,
            approval_threshold_usd: 150.0,
        }
    }
}

/// What the guard decides about a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The plan can be booked.
    Bookable,
    /// A person must approve the plan first. Holds the reason.
    NeedsApproval(String),
    /// The plan must not be booked. Holds the reason.
    Blocked(String),
}

impl Verdict {
    /// The row status and reason that record this verdict.
    fn row(&self) -> (&'static str, Option<&str>) {
        match self {
            Self::Bookable => ("bookable", None),
            Self::NeedsApproval(why) => ("pending", Some(why)),
            Self::Blocked(why) => ("blocked", Some(why)),
        }
    }
}

/// Judges one plan against its budget, the policy and the kill switch.
///
/// Block rules come first: kill switch, an amount that is not a number or is negative, a total
/// above the budget, and one ad above its share of the budget. The share of an ad adds all its
/// scopes. A plan that passes them needs approval when its total is above the threshold.
#[must_use]
pub fn evaluate(plan: &Plan, budget_usd: f64, policy: &Policy, kill_switch: bool) -> Verdict {
    if kill_switch {
        return Verdict::Blocked("kill switch".into());
    }
    let mut per_ad: BTreeMap<&str, f64> = BTreeMap::new();
    for a in &plan.allocations {
        if !a.allocation_usd.is_finite() || a.allocation_usd < 0.0 {
            return Verdict::Blocked(format!("negative or invalid amount for {}", a.ad_variant_id));
        }
        *per_ad.entry(&a.ad_variant_id).or_default() += a.allocation_usd;
    }
    let total = plan.total_usd();
    if !budget_usd.is_finite() || total > budget_usd + TOLERANCE_USD {
        return Verdict::Blocked(format!("total ${total} is above the budget ${budget_usd}"));
    }
    let cap = policy.max_share_per_ad * budget_usd;
    if let Some((ad, usd)) = per_ad.iter().find(|(_, usd)| **usd > cap + TOLERANCE_USD) {
        return Verdict::Blocked(format!("{ad} gets ${usd}, above the per-ad limit ${cap}"));
    }
    let threshold = policy.approval_threshold_usd;
    if total > threshold + TOLERANCE_USD {
        return Verdict::NeedsApproval(format!(
            "total ${total} is above the approval threshold ${threshold}"
        ));
    }
    Verdict::Bookable
}

/// True when `OPS_KILL_SWITCH` is `1` or the file named by `OPS_KILL_SWITCH_FILE` exists.
#[must_use]
pub fn kill_switch() -> bool {
    std::env::var("OPS_KILL_SWITCH").is_ok_and(|v| v == "1")
        || std::env::var_os("OPS_KILL_SWITCH_FILE")
            .is_some_and(|p| !p.is_empty() && std::path::Path::new(&p).exists())
}

/// Removes `name` and its value from `args`.
fn take(args: &mut Vec<String>, name: &str) -> Result<Option<String>> {
    let Some(at) = args.iter().position(|a| a == name) else {
        return Ok(None);
    };
    if at + 1 >= args.len() {
        bail!("{name} needs a value");
    }
    let value = args.remove(at + 1);
    args.remove(at);
    Ok(Some(value))
}

/// Reads each plan of the output CSV with the budget of its case.
fn read_plans(output: &str, requests: &str) -> Result<Vec<(Plan, f64)>> {
    #[derive(Deserialize)]
    struct Request {
        case_id: String,
        budget_usd: f64,
    }
    #[derive(Deserialize)]
    struct Row {
        case_id: String,
        allocations_json: String,
    }
    let mut budgets = HashMap::new();
    let mut reader = csv::Reader::from_path(requests).with_context(|| requests.to_owned())?;
    for request in reader.deserialize() {
        let request: Request = request?;
        budgets.insert(request.case_id, request.budget_usd);
    }
    let mut reader = csv::Reader::from_path(output).with_context(|| output.to_owned())?;
    reader
        .deserialize()
        .map(|row| {
            let row: Row = row?;
            let budget = *budgets
                .get(&row.case_id)
                .with_context(|| format!("{} has no request", row.case_id))?;
            let allocations = serde_json::from_str(&row.allocations_json)
                .with_context(|| format!("{}: bad allocations_json", row.case_id))?;
            let plan = Plan {
                case_id: row.case_id,
                allocations,
            };
            Ok((plan, budget))
        })
        .collect()
}

/// Writes the open row of a case, unless a person already decided on this same plan.
///
/// A blocked verdict is always written, so the kill switch also shows on decided plans. A later
/// check that does not block such a plan removes that open row.
async fn record(pool: &PgPool, plan: &Plan, verdict: &Verdict) -> Result<()> {
    let (status, reason) = verdict.row();
    if status != "blocked" {
        sqlx::query(
            "DELETE FROM ops.approvals \
             WHERE case_id = $1 AND status IN ('pending', 'bookable', 'blocked') AND EXISTS ( \
                 SELECT 1 FROM ops.approvals \
                 WHERE case_id = $1 AND plan = $2 AND status IN ('approved', 'rejected'))",
        )
        .bind(&plan.case_id)
        .bind(Json(&plan.allocations))
        .execute(pool)
        .await?;
    }
    sqlx::query(
        "INSERT INTO ops.approvals (case_id, plan, total_usd, status, reason) \
         SELECT $1, $2, $3, $4, $5 WHERE $4 = 'blocked' OR NOT EXISTS ( \
             SELECT 1 FROM ops.approvals \
             WHERE case_id = $1 AND plan = $2 AND status IN ('approved', 'rejected')) \
         ON CONFLICT (case_id) WHERE status IN ('pending', 'bookable', 'blocked') \
         DO UPDATE SET plan = EXCLUDED.plan, total_usd = EXCLUDED.total_usd, \
             status = EXCLUDED.status, reason = EXCLUDED.reason",
    )
    .bind(&plan.case_id)
    .bind(Json(&plan.allocations))
    .bind(plan.total_usd())
    .bind(status)
    .bind(reason)
    .execute(pool)
    .await?;
    Ok(())
}

/// Judges every plan, records the verdicts unless `--dry-run` is set, and prints a summary.
async fn check(mut args: Vec<String>) -> Result<()> {
    let output = take(&mut args, "--output")?.context(USAGE)?;
    let requests = take(&mut args, "--requests")?.context(USAGE)?;
    let policy = match take(&mut args, "--policy")? {
        Some(path) => serde_json::from_str(&std::fs::read_to_string(&path).with_context(|| path.clone())?)
            .with_context(|| format!("bad policy {path}"))?,
        None => Policy::default(),
    };
    let dry_run = args == ["--dry-run"];
    if !dry_run && !args.is_empty() {
        bail!("{USAGE}");
    }
    let killed = kill_switch();
    let plans = read_plans(&output, &requests)?;
    let judged: Vec<_> = plans
        .iter()
        .map(|(plan, budget)| (plan, *budget, evaluate(plan, *budget, &policy, killed)))
        .collect();

    let (mut bookable, mut pending, mut blocked) = (0_u32, 0_u32, 0_u32);
    let (mut total, mut held, mut budgets) = (0.0, 0.0, 0.0);
    let (mut full, mut part, mut none) = (0_u32, 0_u32, 0_u32);
    let mut reasons: BTreeMap<&str, u32> = BTreeMap::new();
    for (plan, budget, verdict) in &judged {
        let spend = plan.total_usd();
        total += spend;
        budgets += budget;
        if spend <= TOLERANCE_USD {
            none += 1;
        } else if spend + TOLERANCE_USD >= *budget {
            full += 1;
        } else {
            part += 1;
        }
        match verdict {
            Verdict::Bookable => bookable += 1,
            Verdict::NeedsApproval(_) => {
                pending += 1;
                held += spend;
            }
            Verdict::Blocked(why) => {
                blocked += 1;
                *reasons.entry(why).or_default() += 1;
            }
        }
    }
    let mut text = format!(
        "plans {}: bookable {bookable}, needs approval {pending}, blocked {blocked}\n\
         spend ${total:.2} of budgets ${budgets:.2}; held for approval ${held:.2}\n\
         budget use: full {full}, part {part}, none {none}",
        judged.len()
    );
    for (why, n) in reasons {
        write!(text, "\nblocked: {n} x {why}")?;
    }
    if dry_run {
        println!("{text}\ndry run: nothing written");
        return Ok(());
    }
    let pool = crate::db::connect().await?;
    crate::db::migrate(&pool).await?;
    for (plan, _, verdict) in &judged {
        record(&pool, plan, verdict).await?;
    }
    println!("{text}");
    Ok(())
}

/// Prints the rows of `ops.approvals`, all of them or those with one status.
async fn list(mut args: Vec<String>) -> Result<()> {
    let status = take(&mut args, "--status")?;
    if !args.is_empty() {
        bail!("{USAGE}");
    }
    let pool = crate::db::connect().await?;
    crate::db::migrate(&pool).await?;
    let rows: Vec<(i64, String, f64, String, String, String)> = sqlx::query_as(
        "SELECT id, case_id, total_usd, status, COALESCE(reason, ''), COALESCE(decided_by, '') \
         FROM ops.approvals WHERE $1::text IS NULL OR status = $1 ORDER BY id",
    )
    .bind(status)
    .fetch_all(&pool)
    .await?;
    for (id, case, total, status, reason, by) in rows {
        println!("{id}\t{case}\t${total:.2}\t{status}\t{by}\t{reason}");
    }
    Ok(())
}

/// Approves or rejects one pending row. The kill switch refuses approvals.
async fn decide(mut args: Vec<String>, status: &str) -> Result<()> {
    let by = take(&mut args, "--by")?.context(USAGE)?;
    let reason = take(&mut args, "--reason")?;
    if (status == "rejected") != reason.is_some() {
        bail!("{USAGE}");
    }
    let [id] = args.as_slice() else {
        bail!("{USAGE}");
    };
    let id: i64 = id.parse().context("the id is a number")?;
    if status == "approved" && kill_switch() {
        bail!("kill switch is on: no approval");
    }
    let pool = crate::db::connect().await?;
    crate::db::migrate(&pool).await?;
    let done = sqlx::query(
        "UPDATE ops.approvals SET status = $2, decided_by = $3, reason = COALESCE($4, reason), \
         decided_at = now() WHERE id = $1 AND status = 'pending'",
    )
    .bind(id)
    .bind(status)
    .bind(by)
    .bind(reason)
    .execute(&pool)
    .await?;
    if done.rows_affected() != 1 {
        bail!("row {id} is not pending");
    }
    println!("{id} {status}");
    Ok(())
}

/// Runs a `campaign-ops guard` command.
///
/// # Errors
/// On wrong arguments, unreadable inputs, a database failure, or a row that is not pending.
pub async fn cli(mut args: Vec<String>) -> Result<()> {
    if args.is_empty() {
        bail!("{USAGE}");
    }
    match args.remove(0).as_str() {
        "check" => check(args).await,
        "list" => list(args).await,
        "approve" => decide(args, "approved").await,
        "reject" => decide(args, "rejected").await,
        _ => bail!("{USAGE}"),
    }
}

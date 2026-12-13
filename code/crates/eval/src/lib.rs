//! Reviews allocations with raw dataset queries and compares sample output.
//!
//! Imports: output contract types, SQLx, Serde and the standard collections.
//! Exports: Request, Verdict, review, samples, allocations and report.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

use regex::Regex;

use anyhow::Result;
use ca_output::{Comparison, OutputRow, Status};
use serde::Deserialize;
use sqlx::PgPool;

/// Evaluation inputs from the request CSV.
#[derive(Deserialize)]
pub struct Request {
    /// Request identifier.
    pub case_id: String,
    /// Campaign that owns the requested placements.
    pub campaign_id: String,
    /// Request-specific terms and decision facts.
    pub question: String,
    /// Last date on which evidence is visible.
    pub as_of: String,
    /// Funds available for the plan.
    pub budget_usd: f64,
    decision_deadline: String,
    objective: String,
    success_event: String,
    outcome_value_usd: Option<f64>,
    incentive_cost_usd: Option<f64>,
    secondary_metric: String,
    secondary_operator: String,
    secondary_limit_pct: f64,
}

impl Request {
    /// Returns the creative cue explicitly required by the request.
    pub fn creative_requirement(&self) -> Option<&str> {
        let (_, cue) = self
            .question
            .split_once("Placement approval requires the shipped creative to use ")?;
        Some(
            cue.split_once(". ")
                .map_or(cue, |(cue, _)| cue)
                .trim_end_matches('.'),
        )
    }

    /// Classifies a single changed request field or sentence.
    pub fn pair_fact(&self, other: &Self) -> Option<(&'static str, bool)> {
        let fields = [
            (self.as_of != other.as_of, "visibility", true),
            (
                self.decision_deadline != other.decision_deadline,
                "deadline",
                false,
            ),
            (self.budget_usd != other.budget_usd, "budget", true),
            (self.objective != other.objective, "rule", true),
            (self.success_event != other.success_event, "count", true),
            (self.outcome_value_usd != other.outcome_value_usd, "rule", true),
            (self.incentive_cost_usd != other.incentive_cost_usd, "rule", true),
            (self.secondary_metric != other.secondary_metric, "rule", true),
            (self.secondary_operator != other.secondary_operator, "limit", true),
            (
                self.secondary_limit_pct != other.secondary_limit_pct,
                "limit",
                true,
            ),
        ];
        let mut differences = fields.into_iter().filter(|(differs, _, _)| *differs);
        let field = differences.next().map(|(_, class, changes)| (class, changes));
        if differences.next().is_some() {
            return None;
        }
        if self.question == other.question {
            return field;
        }
        if field.is_some() {
            return None;
        }
        static SENTENCE_BREAK: LazyLock<Result<Regex, regex::Error>> =
            LazyLock::new(|| Regex::new(r"[.?!] "));
        let separator = SENTENCE_BREAK.as_ref().ok()?;
        let left: Vec<_> = separator.split(&self.question).collect();
        let right: Vec<_> = separator.split(&other.question).collect();
        if left.len() != right.len() {
            return None;
        }
        let mut changed = left.iter().zip(right).filter(|(a, b)| **a != *b);
        let (a, b) = changed.next()?;
        if changed.next().is_some() {
            return None;
        }
        let fact = question_fact(a)?;
        (question_fact(b) == Some(fact)).then_some(fact)
    }
}

/// Classifies an explicit statement that can be compared between two requests.
fn question_fact(sentence: &str) -> Option<(&'static str, bool)> {
    let text = sentence.to_ascii_lowercase();
    if text.starts_with("use delivery_") && text.contains("as the reference extract") {
        Some(("reference", false))
    } else if text.starts_with("placement approval requires") {
        Some(("creative requirement", true))
    } else if ["at cutoff", "by the cutoff", "after the cutoff", "still pending"]
        .iter()
        .any(|term| text.contains(term))
    {
        Some(("visibility", true))
    } else if [" cap ", " limit ", " floor "]
        .iter()
        .any(|term| text.contains(term))
    {
        Some(("limit", true))
    } else if ["budget", "available to spend"]
        .iter()
        .any(|term| text.contains(term))
    {
        Some(("budget", true))
    } else if text.starts_with("require at least ") && text.contains("confirmed outcomes") {
        Some(("count", true))
    } else {
        None
    }
}

/// Findings grouped by evaluation stage.
#[derive(Default)]
pub struct Verdict {
    /// Invalid or unavailable sources.
    pub evidence: Vec<String>,
    /// Mismatches with recomputed facts.
    pub reasoning: Vec<String>,
    /// Allocation and reconciliation failures.
    pub decision: Vec<String>,
    /// Findings that do not fail the plan.
    pub warnings: Vec<String>,
    /// What each passing group confirmed, keyed by group name, for the report.
    pub confirmed: BTreeMap<&'static str, String>,
}

impl Verdict {
    /// Returns the highest severity of the findings.
    pub fn status(&self) -> &'static str {
        if !(self.evidence.is_empty() && self.reasoning.is_empty() && self.decision.is_empty()) {
            "FAIL"
        } else if self.warnings.is_empty() {
            "PASS"
        } else {
            "WARN"
        }
    }

    /// Returns the check groups with their findings.
    pub fn checks(&self) -> [(&'static str, &[String]); 4] {
        [
            ("Evidence", &self.evidence),
            ("Reasoning", &self.reasoning),
            ("Decision", &self.decision),
            ("Warnings", &self.warnings),
        ]
    }

    /// Renders each check with its outcome.
    pub fn reason(&self) -> String {
        self.checks()
            .iter()
            .map(|(group, findings)| {
                format!(
                    "{group}: {}",
                    if findings.is_empty() {
                        self.confirmed
                            .get(group)
                            .cloned()
                            .unwrap_or_else(|| if *group == "Warnings" { "none" } else { "ok" }.into())
                    } else {
                        findings.join("; ")
                    }
                )
            })
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

/// Writes a count with its noun, adding "s" for any count but one.
fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

/// Returns whether two monetary or metric values are within one cent.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.010_000_001
}

/// Groups placements for order-independent comparisons.
pub fn allocations(plan: &OutputRow) -> BTreeMap<(&str, &str), i64> {
    let mut result = BTreeMap::new();
    for allocation in &plan.allocations {
        *result
            .entry((
                allocation.ad_variant_id.as_str(),
                allocation.scope.scope_id.as_str(),
            ))
            .or_default() += (allocation.allocation_usd * 100.0).round_ties_even() as i64;
    }
    result
}

/// Checks budget arithmetic shared by sample and scored plans.
pub fn budget(request: &Request, plan: &OutputRow, verdict: &mut Verdict) {
    let allocated: f64 = plan.allocations.iter().map(|a| a.allocation_usd).sum();
    if plan.unallocated_budget_usd < 0.0
        || plan.allocations.iter().any(|a| a.allocation_usd <= 0.0)
        || !close(allocated + plan.unallocated_budget_usd, request.budget_usd)
    {
        verdict.decision.push(format!(
            "budget does not reconcile to {:.2} USD",
            request.budget_usd
        ));
    } else {
        verdict.confirmed.insert(
            "Decision",
            if plan.allocations.is_empty() {
                format!(
                    "no allocation; the full {:.2} USD budget is unallocated",
                    request.budget_usd
                )
            } else {
                format!(
                    "{:.2} USD funded in {}, and with {:.2} USD unallocated the plan reconciles to the {:.2} USD budget",
                    allocated,
                    count(plan.allocations.len(), "allocation"),
                    plan.unallocated_budget_usd,
                    request.budget_usd
                )
            },
        );
    }
}

/// Scores the fields in a sample against the published reference row.
pub fn samples(plan: &OutputRow, gold: &OutputRow, verdict: &mut Verdict) {
    if allocations(plan) != allocations(gold) {
        verdict.decision.push("sample allocations differ".into());
    }
    if !close(plan.unallocated_budget_usd, gold.unallocated_budget_usd) {
        verdict.decision.push("sample unallocated budget differs".into());
    }
    let metrics_match = plan.decision_metrics.len() == gold.decision_metrics.len()
        && gold.decision_metrics.iter().all(|reference| {
            plan.decision_metrics.iter().any(|actual| {
                actual.ad_variant_id == reference.ad_variant_id
                    && actual.scope.scope_id == reference.scope.scope_id
                    && actual.primary.name == reference.primary.name
                    && actual.primary.status == reference.primary.status
                    && same_value(actual.primary.value, reference.primary.value)
                    && actual.secondary.name == reference.secondary.name
                    && actual.secondary.status == reference.secondary.status
                    && same_value(actual.secondary.value, reference.secondary.value)
                    && actual.secondary.meets_limit == reference.secondary.meets_limit
                    && actual.secondary.operator == reference.secondary.operator
                    && close(actual.secondary.limit, reference.secondary.limit)
            })
        });
    if !metrics_match {
        verdict.warnings.push("sample metrics differ".into());
    }
    if !same_comparisons(&plan.comparisons, &gold.comparisons) {
        verdict.warnings.push("sample comparisons differ".into());
    }
    let actual: BTreeSet<_> = plan.evidence_refs.iter().map(|r| &r.source_id).collect();
    let expected: BTreeSet<_> = gold.evidence_refs.iter().map(|r| &r.source_id).collect();
    if !expected.is_subset(&actual) {
        verdict.warnings.push(format!(
            "sample citation overlap {}/{}",
            actual.intersection(&expected).count(),
            expected.len()
        ));
    }
}

/// Compares nullable metrics using contract precision.
fn same_value(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => close(a, b),
        _ => a == b,
    }
}

/// Publication date and campaigns for a dataset source.
pub struct Source {
    published: Option<String>,
    campaigns: Vec<String>,
}

/// Looks up known source IDs, availability, and campaign relationships.
pub async fn sources(pool: &PgPool) -> Result<BTreeMap<String, Source>> {
    Ok(
        sqlx::query_as::<_, (String, Option<String>, Vec<String>)>(include_str!("sources.sql"))
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(|(id, published, campaigns)| (id, Source { published, campaigns }))
            .collect(),
    )
}

/// Aggregates independently selected outcome and secondary reports for one pair.
#[derive(Debug)]
struct Metrics {
    spend: Option<f64>,
    outcomes: Option<f64>,
    numerator: Option<f64>,
    denominator: Option<f64>,
    primary_pending: bool,
    secondary_pending: bool,
    future_secondary: Option<String>,
}

/// Selects the latest visible authoritative report per delivery and pools results in SQL.
async fn metrics_for(
    pool: &PgPool,
    request: &Request,
    ad: &str,
    scope: &str,
    metric: &str,
) -> Result<Metrics> {
    type MetricRow = (
        Option<f64>,
        Option<f64>,
        Option<f64>,
        Option<f64>,
        bool,
        bool,
        Option<String>,
    );
    let (spend, outcomes, numerator, denominator, primary_pending, secondary_pending, future_secondary): MetricRow =
        sqlx::query_as(include_str!("metrics.sql"))
            .bind(ad)
            .bind(scope)
            .bind(&request.as_of)
            .bind(&request.success_event)
            .bind(metric)
            .fetch_one(pool)
            .await?;
    Ok(Metrics {
        spend,
        outcomes,
        numerator,
        denominator,
        primary_pending,
        secondary_pending,
        future_secondary,
    })
}

/// Returns the ad limit in force at the request cutoff.
async fn active_limit(
    pool: &PgPool,
    request: &Request,
    ad: &str,
    scope: &str,
) -> Result<Option<(String, Option<f64>, Option<String>)>> {
    Ok(sqlx::query_as(
        "SELECT limit_id, CASE WHEN remaining_capacity = 0 THEN 0 ELSE max_spend_usd END, reason
         FROM dataset.ad_limits
         WHERE ad_id = $1 AND scope_id = $2 AND reported_on <= $3 AND effective_on <= $3
         ORDER BY effective_on DESC, reported_on DESC, limit_id DESC LIMIT 1",
    )
    .bind(ad)
    .bind(scope)
    .bind(&request.as_of)
    .fetch_optional(pool)
    .await?)
}

/// Finds the latest visible signed contribution for the ad.
#[allow(clippy::unwrap_used)] // The compiled-in patterns are exercised by tests.
fn unit_value(request: &Request, ad: &str, limit_note: Option<&str>) -> Option<f64> {
    static SIGNED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"signed contribution terms published and effective on (\d{4}-\d\d-\d\d) are \$([\d.]+) per qualifying unit for (ad_\d+) and \$([\d.]+) for (ad_\d+)"
    ).unwrap()
    });
    static DEFAULT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"Contribution is \$([\d.]+) per qualifying order").unwrap());
    if let Some(amount) = limit_note
        .and_then(|note| DEFAULT.captures(note))
        .and_then(|c| c[1].parse().ok())
    {
        return Some(amount);
    }
    SIGNED
        .captures_iter(&request.question)
        .filter(|c| c[1] <= *request.as_of && (&c[3] == ad || &c[5] == ad))
        .max_by(|a, b| a[1].cmp(&b[1]))
        .and_then(|c| c[if &c[3] == ad { 2 } else { 4 }].parse().ok())
        .or_else(|| {
            DEFAULT
                .captures(&request.question)
                .and_then(|c| c[1].parse().ok())
        })
        .or(request.outcome_value_usd)
}

/// Checks the count requirement and dated shared caps specified in the request.
#[allow(clippy::unwrap_used)] // The compiled-in patterns are exercised by tests.
fn check_request_caps(request: &Request, plan: &OutputRow, verdict: &mut Verdict) {
    if requires_block(request) && plan.allocations.len() > 1 {
        verdict
            .decision
            .push("request permits only one complete block".into());
    }
    static SHARED_ADS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)the shared cap covers (ad_\d+) and (ad_\d+) together").unwrap());
    static SHARED_CAP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)the shared cap published and effective on (\d{4}-\d\d-\d\d) (?:was|is) \$([\d,.]+)")
            .unwrap()
    });
    if let Some(ads) = SHARED_ADS.captures(&request.question)
        && let Some(cap) = SHARED_CAP
            .captures_iter(&request.question)
            .filter(|c| c[1] <= *request.as_of)
            .max_by(|a, b| a[1].cmp(&b[1]))
            .and_then(|c| c[2].replace(',', "").parse::<f64>().ok())
    {
        let total: f64 = plan
            .allocations
            .iter()
            .filter(|a| a.ad_variant_id == ads[1] || a.ad_variant_id == ads[2])
            .map(|a| a.allocation_usd)
            .sum();
        if total > cap && !close(total, cap) {
            verdict
                .decision
                .push(format!("shared ad budget exceeds {cap:.2} USD"));
        }
    }
}

/// Returns whether the request authorizes only a complete signed block.
fn requires_block(request: &Request) -> bool {
    request.question.contains("No partial blocks")
        || request.question.contains("Book at most one complete block")
        || request.question.contains("full-budget alternatives")
}

/// Bounds the pending rate when the request supplies a fixed audit cohort.
#[allow(clippy::unwrap_used)]
fn cohort_bound(request: &Request, data: &Metrics) -> Option<f64> {
    static COHORT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"fixed (\d+)-[a-z]+ cohort: (\d+) have been adjudicated").unwrap());
    static EVENTS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"records (\d+) [a-z]+ among the (\d+) adjudicated").unwrap());
    if !data.secondary_pending {
        return None;
    }
    let cohort = COHORT.captures(&request.question)?;
    let events = EVENTS.captures(&request.question)?;
    let denominator = cohort[1].parse::<f64>().ok()?;
    let adjudicated = cohort[2].parse::<f64>().ok()?;
    let known = events[1].parse::<f64>().ok()?;
    if data.denominator != Some(denominator)
        || denominator <= 0.0
        || adjudicated > denominator
        || known > adjudicated
        || cohort[2] != events[2]
    {
        return None;
    }
    let worst = if request.secondary_operator == "<=" {
        known + denominator - adjudicated
    } else {
        known
    };
    Some(100.0 * worst / denominator)
}

/// Verifies the separate zero-misroute safety check for a funded pair.
async fn check_second_safety(
    pool: &PgPool,
    request: &Request,
    ad: &str,
    scope: &str,
    verdict: &mut Verdict,
) -> Result<()> {
    if request.question.contains("Require zero live-mode misroutes") {
        let second = metrics_for(pool, request, ad, scope, "live_mode_misrouting_rate").await?;
        if second.numerator != Some(0.0) || !second.denominator.is_some_and(|d| d > 0.0) {
            verdict
                .decision
                .push(format!("{ad}/{scope} fails the separate zero-misroute check"));
        }
    }
    Ok(())
}

/// Extracts the minimum confirmed outcome count required for funding.
#[allow(clippy::unwrap_used)]
fn minimum_outcomes(request: &Request) -> Option<f64> {
    static MINIMUM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"Require at least (\d+) confirmed outcomes before funding").unwrap());
    MINIMUM
        .captures(&request.question)
        .and_then(|c| c[1].parse().ok())
}

/// Recomputes metric states and values for each reported placement.
async fn check_metrics(
    pool: &PgPool,
    request: &Request,
    plan: &OutputRow,
    verdict: &mut Verdict,
) -> Result<()> {
    let funded = allocations(plan);
    let minimum = minimum_outcomes(request);
    for metric in &plan.decision_metrics {
        let ad = metric.ad_variant_id.as_str();
        let scope = metric.scope.scope_id.as_str();
        let data = metrics_for(pool, request, ad, scope, &request.secondary_metric).await?;
        let bound = cohort_bound(request, &data);
        let primary = match request.objective.as_str() {
            "max_confirmed_outcomes" => data.outcomes,
            "cost_per_outcome" => data
                .spend
                .zip(data.outcomes)
                .filter(|(_, n)| *n > 0.0)
                .map(|(spend, n)| spend / n),
            "net_value" => {
                let limit = active_limit(pool, request, ad, scope).await?;
                let note = limit.as_ref().and_then(|(_, _, note)| note.as_deref());
                data.spend
                    .zip(data.outcomes)
                    .zip(unit_value(request, ad, note))
                    .map(|((spend, n), value)| {
                        n * (value - request.incentive_cost_usd.unwrap_or_default()) - spend
                    })
            }
            _ => None,
        };
        let rate = data
            .numerator
            .zip(data.denominator)
            .filter(|(_, d)| *d > 0.0)
            .map(|(n, d)| 100.0 * n / d)
            .or(bound);
        let meets_limit = rate.map(|rate| match request.secondary_operator.as_str() {
            "<=" => rate <= request.secondary_limit_pct,
            ">=" => rate >= request.secondary_limit_pct,
            _ => false,
        });
        let is_funded = funded.contains_key(&(ad, scope));
        if is_funded {
            check_second_safety(pool, request, ad, scope, verdict).await?;
        }
        if is_funded
            && (primary.is_none()
                || data.primary_pending
                || meets_limit != Some(true)
                || (data.secondary_pending && bound.is_none())
                || minimum.is_some_and(|n| data.outcomes.is_none_or(|count| count < n)))
        {
            verdict.decision.push(format!(
                "{ad}/{scope} does not qualify with the independently recomputed evidence"
            ));
        }
        if is_funded
            && rate.is_none()
            && let Some(report) = data.future_secondary
        {
            verdict
                .evidence
                .push(format!("{ad}/{scope} secondary report {report} is after cutoff"));
        }
        if !metric_matches(
            metric.primary.status,
            metric.primary.value,
            primary,
            data.primary_pending,
        ) || metric.primary.name != request.objective
            || metric
                .spend_usd
                .is_some_and(|value| !same_value(Some(value), data.spend))
            || metric
                .qualifying_outcomes
                .is_some_and(|value| !same_value(Some(value as f64), data.outcomes))
        {
            verdict
                .reasoning
                .push(format!("{ad}/{scope} primary differs from SQL recompute"));
        }
        let status_matches = if let Some(bound) = bound {
            metric.secondary.status == Status::Pending
                && same_value(metric.secondary.value, Some(ca_core::num::round2(bound)))
        } else {
            metric_matches(
                metric.secondary.status,
                metric.secondary.value,
                rate,
                data.secondary_pending,
            )
        };
        let secondary_matches = status_matches
            && metric.secondary.name == request.secondary_metric
            && metric.secondary.meets_limit == meets_limit
            && metric.secondary.operator == request.secondary_operator
            && close(metric.secondary.limit, request.secondary_limit_pct);
        if !secondary_matches {
            verdict
                .reasoning
                .push(format!("{ad}/{scope} secondary differs from SQL recompute"));
        }
    }
    Ok(())
}

/// Compares a claimed metric with the independently selected result.
fn metric_matches(status: Status, reported: Option<f64>, expected: Option<f64>, pending: bool) -> bool {
    if pending {
        return status == Status::Pending && reported.is_none();
    }
    same_value(reported, expected.map(ca_core::num::round2))
        && status
            == if expected.is_some() {
                Status::Confirmed
            } else {
                Status::Unavailable
            }
}

/// Checks eligibility, case membership, limits, and the evidence required for funding.
async fn check_funding(
    pool: &PgPool,
    request: &Request,
    plan: &OutputRow,
    verdict: &mut Verdict,
) -> Result<()> {
    let mut scope_totals = BTreeMap::<_, f64>::new();
    for allocation in &plan.allocations {
        *scope_totals.entry(&allocation.scope.scope_id).or_default() += allocation.allocation_usd;
    }
    for (scope, amount) in scope_totals {
        let result: Option<(i64, Option<f64>)> = sqlx::query_as(
            "SELECT eligible, max_spend_usd FROM dataset.case_scopes WHERE scope_id = $1 AND case_id = $2",
        )
        .bind(scope)
        .bind(&request.case_id)
        .fetch_optional(pool)
        .await?;
        match result {
            Some((1, cap)) => {
                if cap.is_some_and(|cap| amount - cap > 0.010_000_001) {
                    verdict.decision.push(format!("{scope} exceeds its budget cap"));
                }
            }
            _ => verdict
                .evidence
                .push(format!("{scope} is outside the eligible case scopes")),
        }
    }
    for ((ad, scope), cents) in allocations(plan) {
        let ad_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM dataset.ads WHERE ad_id = $1 AND campaign_id = $2)",
        )
        .bind(ad)
        .bind(&request.campaign_id)
        .fetch_one(pool)
        .await?;
        if !ad_exists {
            verdict.evidence.push(format!("{ad} is outside the campaign"));
        }
        let cap = active_limit(pool, request, ad, scope).await?;
        let amount = cents as f64 / 100.0;
        if let Some((id, Some(cap), _)) = cap {
            if amount > cap && !close(amount, cap) {
                verdict.decision.push(format!("{ad}/{scope} exceeds {id}"));
            }
            if requires_block(request) && !close(amount, cap) {
                verdict
                    .decision
                    .push(format!("{ad}/{scope} differs from full block quote {id}"));
            }
        } else if requires_block(request) {
            verdict
                .decision
                .push(format!("{ad}/{scope} has no visible block quote"));
        }
        if !plan.decision_metrics.iter().any(|m| {
            m.ad_variant_id == ad
                && m.scope.scope_id == scope
                && m.primary.status == Status::Confirmed
                && m.secondary.meets_limit == Some(true)
        }) {
            verdict
                .decision
                .push(format!("{ad}/{scope} lacks qualifying metrics"));
        }
    }
    Ok(())
}

/// Checks recorded comparison arms and the proposed test budget.
async fn check_comparisons(
    pool: &PgPool,
    request: &Request,
    plan: &OutputRow,
    verdict: &mut Verdict,
) -> Result<()> {
    for comparison in &plan.comparisons {
        match comparison {
            Comparison::Analyzed {
                comparison_id,
                design,
                ..
            } => {
                let arms: Vec<String> = sqlx::query_scalar(
                    "SELECT test.arm_id FROM dataset.ab_tests test
                     JOIN dataset.delivery_report delivery USING (delivery_id)
                     JOIN dataset.ads ad ON ad.ad_id = delivery.ad_id
                     WHERE test.comparison_id = $1 AND test.reported_on <= $2
                        AND delivery.delivery_date <= $2 AND ad.campaign_id = $3",
                )
                .bind(comparison_id)
                .bind(&request.as_of)
                .bind(&request.campaign_id)
                .fetch_all(pool)
                .await?;
                if arms.is_empty() || design.arms.iter().any(|arm| !arms.contains(arm)) {
                    verdict
                        .reasoning
                        .push(format!("{comparison_id} has unknown or unavailable arms"));
                }
            }
            Comparison::Proposed { design, .. } => {
                if let Some(cost) = design.estimated_cost_usd
                    && (!same_value(design.available_for_test_usd, Some(plan.unallocated_budget_usd))
                        || design
                            .fits_budget
                            .is_some_and(|fits| fits != (cost <= plan.unallocated_budget_usd)))
                {
                    verdict
                        .reasoning
                        .push("proposed test budget differs from funds left".into());
                }
            }
        }
    }
    Ok(())
}

/// Reviews one scored plan using raw dataset records.
pub async fn review(
    pool: &PgPool,
    request: &Request,
    plan: &OutputRow,
    sources: &BTreeMap<String, Source>,
    verdict: &mut Verdict,
) -> Result<()> {
    for citation in &plan.evidence_refs {
        let id = &citation.source_id;
        if id == &request.case_id || id == &request.campaign_id {
            continue;
        }
        match sources.get(id) {
            None => verdict.evidence.push(format!("unknown evidence source {id}")),
            Some(source)
                if source
                    .published
                    .as_ref()
                    .is_some_and(|date| date > &request.as_of) =>
            {
                verdict.evidence.push(format!("{id} is after cutoff"));
            }
            Some(source)
                if !source.campaigns.is_empty() && !source.campaigns.contains(&request.campaign_id) =>
            {
                verdict
                    .warnings
                    .push(format!("{id} cites evidence from another campaign"));
            }
            _ => {}
        }
    }
    check_request_caps(request, plan, verdict);
    check_funding(pool, request, plan, verdict).await?;
    check_metrics(pool, request, plan, verdict).await?;
    check_comparisons(pool, request, plan, verdict).await?;
    let cited = plan
        .evidence_refs
        .iter()
        .filter(|c| c.source_id != request.case_id && c.source_id != request.campaign_id)
        .count();
    verdict.confirmed.insert(
        "Evidence",
        format!(
            "{} exist, belong to the campaign and are dated on or before {}; every funded ad is in the campaign",
            count(cited, "cited record"),
            request.as_of
        ),
    );
    verdict.confirmed.insert(
        "Reasoning",
        format!(
            "{} recomputed from the dataset by SQL; {}",
            count(plan.decision_metrics.len(), "metric row"),
            if plan.comparisons.is_empty() {
                "no comparison in the plan".to_owned()
            } else {
                format!(
                    "{} checked (analyzed arms against the recorded tests, a proposed test budget against the funds left)",
                    count(plan.comparisons.len(), "comparison")
                )
            }
        ),
    );
    let pairs = allocations(plan).len();
    if pairs > 0
        && let Some(budget) = verdict.confirmed.get_mut("Decision")
    {
        budget.push_str(&format!(
            "; {} in eligible case scopes, within scope and ad caps, and with qualifying metrics",
            count(pairs, "funded pair")
        ));
    }
    Ok(())
}

/// Creates the Markdown summary and one line per expected case.
pub fn report(verdicts: &BTreeMap<String, Verdict>) -> String {
    let mut report = String::from("# Plan evaluation\n\n| Verdict | Cases |\n| --- | ---: |\n");
    for status in ["PASS", "WARN", "FAIL"] {
        let count = verdicts
            .values()
            .filter(|verdict| verdict.status() == status)
            .count();
        report.push_str(&format!("| {status} | {count} |\n"));
    }
    report.push('\n');
    for (case, verdict) in verdicts {
        report.push_str(&format!(
            "- {case} **{}**: {}\n",
            verdict.status(),
            verdict.reason().replace(['\r', '\n'], " ")
        ));
    }
    report
}

/// Compares comparisons by structure: the same analyzed tests with the same arms, the same number
/// of proposed tests, and non-empty text. Free text (findings, decision rules, element labels) is
/// written by the model and is not compared word for word.
fn same_comparisons(plan: &[ca_output::Comparison], gold: &[ca_output::Comparison]) -> bool {
    use ca_output::Comparison;
    let analyzed = |cs: &[Comparison]| -> Vec<(String, Vec<String>)> {
        let mut v: Vec<_> = cs
            .iter()
            .filter_map(|c| match c {
                Comparison::Analyzed {
                    comparison_id,
                    design,
                    ..
                } => Some((comparison_id.clone(), design.arms.clone())),
                Comparison::Proposed { .. } => None,
            })
            .collect();
        v.sort();
        v
    };
    let proposed = |cs: &[Comparison]| {
        cs.iter()
            .filter(|c| matches!(c, Comparison::Proposed { .. }))
            .count()
    };
    let complete = plan.iter().all(|c| match c {
        Comparison::Analyzed { finding, design, .. } => {
            !finding.trim().is_empty() && !design.varied.is_empty()
        }
        Comparison::Proposed {
            decision_rule,
            design,
            ..
        } => !decision_rule.trim().is_empty() && design.arms.len() >= 2 && !design.varied.is_empty(),
    });
    complete && analyzed(plan) == analyzed(gold) && proposed(plan) == proposed(gold)
}

#[cfg(test)]
mod tests {
    use super::{Request, unit_value};

    /// A benchmark extract changes the analysis while leaving rollout inputs alone.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn pairs_reference_changes_without_predicting_different_spend() {
        let requests =
            csv::Reader::from_reader(include_bytes!("../../../../dataset/marketing_requests.csv").as_slice())
                .into_deserialize::<Request>()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
        let lookup = |id| requests.iter().find(|request| request.case_id == id).unwrap();
        assert_eq!(
            lookup("case_140").pair_fact(lookup("case_573")),
            Some(("reference", false))
        );
        assert_eq!(
            lookup("case_132").pair_fact(lookup("case_516")),
            Some(("creative requirement", true))
        );
        assert_eq!(lookup("case_293").pair_fact(lookup("case_442")), None);
    }

    /// A signed active-limit note supplies the unit value when the request leaves it blank.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn uses_signed_contribution_from_limit_note() {
        let mut requests =
            csv::Reader::from_reader(include_bytes!("../../../../dataset/marketing_requests.csv").as_slice());
        let request = requests
            .deserialize::<Request>()
            .map(|row| row.unwrap())
            .find(|request| request.case_id == "case_145")
            .unwrap();
        assert_eq!(unit_value(&request, "ad_92", None), None);
        assert_eq!(
            unit_value(
                &request,
                "ad_92",
                Some("Contribution is $28.00 per qualifying order, before the incentive.")
            ),
            Some(28.0)
        );
    }
}

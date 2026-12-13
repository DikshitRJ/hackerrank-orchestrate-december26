//! Evidence resolution: one [`PairEvidence`] per ad and eligible scope with deliveries.
//!
//! Rules (verified on all 37 samples): only eligible case scopes; for each delivery, the latest
//! visible `outcome` report of the request's event and the latest visible secondary report of the
//! request's metric; reports after the cutoff are ignored; a NULL count is pending. Rows that the
//! data marks as distractors (operational dashboard exports, placeholders, planning-deck credits)
//! never win over a signed or final count. Deliveries of one ad and scope are pooled.

use crate::Status;
use ca_data::bundle::{CaseBundle, Visible};
use ca_data::model::{AdLimit, Objective, OutcomeReport, SecondaryReport};
use ca_spec::CaseSpec;
use serde::Serialize;

/// Metrics of one (ad, scope) pair at the cutoff.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PairEvidence {
    /// Ad ID.
    pub ad_id: String,
    /// Scope ID.
    pub scope_id: String,
    /// Deliveries pooled into this pair.
    pub delivery_ids: Vec<String>,
    /// Pooled spend.
    pub spend_usd: f64,
    /// Pooled qualifying outcomes; `None` when pending or missing.
    pub outcomes: Option<i64>,
    /// Status of the outcome count.
    pub outcome_status: Status,
    /// Outcome reports used.
    pub outcome_report_ids: Vec<String>,
    /// Primary metric value (unrounded).
    pub primary_value: Option<f64>,
    /// Primary metric status.
    pub primary_status: Status,
    /// Secondary rate in percent (unrounded); the worst case when a cohort bound applies.
    pub secondary_value: Option<f64>,
    /// Secondary status.
    pub secondary_status: Status,
    /// Pooled secondary numerator.
    pub numerator: Option<i64>,
    /// Pooled secondary denominator.
    pub denominator: Option<i64>,
    /// Best-case rate when a cohort bound applies.
    pub secondary_best_case: Option<f64>,
    /// Secondary reports used.
    pub secondary_report_ids: Vec<String>,
    /// Whether the secondary passes the limit; `None` when unknown.
    pub meets_limit: Option<bool>,
    /// Ad limit in force for this pair.
    pub ad_limit_usd: Option<f64>,
    /// Limit row in force.
    pub limit_id: Option<String>,
    /// Reason text of the limit in force.
    pub limit_reason: Option<String>,
    /// Value per outcome used for net value.
    pub value_per_outcome: Option<f64>,
}

impl PairEvidence {
    /// Tells whether the pair has settled evidence that passes the secondary limit.
    pub fn qualifies(&self) -> bool {
        self.primary_status == Status::Confirmed
            && self.outcomes.is_some_and(|o| o > 0)
            && self.meets_limit == Some(true)
    }
}

/// Tells whether an outcome row is a distractor that must not set the count.
pub fn is_distractor(o: &OutcomeReport) -> bool {
    let d = o
        .measurement_definition
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    d.starts_with("operational dashboard")
        || d.starts_with("dashboard placeholder")
        || d.contains("planning attribution")
        || d.contains("planning deck")
}

/// Picks the authoritative outcome report of one delivery.
///
/// # Returns
/// The latest visible `outcome` row for the event, skipping distractors when any other row exists.
pub fn authoritative_outcome<'a>(
    rows: &'a [Visible<OutcomeReport>],
    delivery_id: &str,
    event: &str,
) -> Option<&'a OutcomeReport> {
    let mut cands: Vec<&OutcomeReport> = rows
        .iter()
        .filter(|v| {
            v.visible && v.row.delivery_id == delivery_id && v.row.event == event && v.row.stage == "outcome"
        })
        .map(|v| &v.row)
        .collect();
    if cands.iter().any(|o| !is_distractor(o)) {
        cands.retain(|o| !is_distractor(o));
    }
    cands
        .into_iter()
        .max_by(|a, b| (&a.reported_on, &a.report_id).cmp(&(&b.reported_on, &b.report_id)))
}

/// Picks the latest visible secondary report of one delivery.
pub fn latest_secondary<'a>(
    rows: &'a [Visible<SecondaryReport>],
    delivery_id: &str,
    metric: &str,
) -> Option<&'a SecondaryReport> {
    rows.iter()
        .filter(|v| v.visible && v.row.delivery_id == delivery_id && v.row.metric == metric)
        .map(|v| &v.row)
        .max_by(|a, b| (&a.reported_on, &a.report_id).cmp(&(&b.reported_on, &b.report_id)))
}

/// Picks the ad limit in force: latest visible row by effective date, then publication date.
pub fn limit_in_force<'a>(rows: &'a [Visible<AdLimit>], scope_id: &str, ad_id: &str) -> Option<&'a AdLimit> {
    rows.iter()
        .filter(|v| v.visible && v.row.scope_id == scope_id && v.row.ad_id == ad_id)
        .map(|v| &v.row)
        .max_by(|a, b| {
            (&a.effective_on, &a.reported_on, &a.limit_id).cmp(&(
                &b.effective_on,
                &b.reported_on,
                &b.limit_id,
            ))
        })
}

/// Resolves the evidence of every ad and eligible scope with deliveries.
///
/// # Arguments
/// * `b` - the case bundle.
/// * `spec` - request constraints (signed values, incentives, cohort bounds).
///
/// # Returns
/// Pairs in order of their first delivery ID.
pub fn resolve(b: &CaseBundle, spec: &CaseSpec) -> Vec<PairEvidence> {
    let mut order: Vec<(String, String)> = Vec::new();
    let mut deliveries: Vec<&ca_data::model::Delivery> = b
        .deliveries
        .iter()
        .filter(|d| b.scopes.iter().any(|s| s.eligible && s.scope_id == d.scope_id))
        .collect();
    deliveries.sort_by(|a, b| a.delivery_id.cmp(&b.delivery_id));
    for d in &deliveries {
        let key = (d.ad_id.clone(), d.scope_id.clone());
        if !order.contains(&key) {
            order.push(key);
        }
    }
    order
        .into_iter()
        .map(|(ad_id, scope_id)| {
            let ds: Vec<&ca_data::model::Delivery> = deliveries
                .iter()
                .copied()
                .filter(|d| d.ad_id == ad_id && d.scope_id == scope_id)
                .collect();
            pool(b, spec, &ad_id, &scope_id, &ds)
        })
        .collect()
}

/// Pools the given deliveries into one evidence record for an ad and scope.
///
/// # Arguments
/// * `b` - the case bundle (reports, limits, request).
/// * `spec` - signed values, incentives and cohort bounds.
/// * `ad_id`, `scope_id` - labels of the pooled record.
/// * `ds` - the deliveries to pool (one pair, or one A/B arm).
pub fn pool(
    b: &CaseBundle,
    spec: &CaseSpec,
    ad_id: &str,
    scope_id: &str,
    ds: &[&ca_data::model::Delivery],
) -> PairEvidence {
    let req = &b.request;
    let spend: f64 = ds.iter().map(|d| d.spend_usd).sum();
    // Outcomes.
    let mut outcome_ids = Vec::new();
    let mut outcomes: Option<i64> = Some(0);
    let mut outcome_status = Status::Confirmed;
    for d in ds {
        match authoritative_outcome(&b.outcomes, &d.delivery_id, &req.success_event) {
            None => {
                outcomes = None;
                if outcome_status == Status::Confirmed {
                    outcome_status = Status::Unavailable;
                }
            }
            Some(o) => {
                outcome_ids.push(o.report_id.clone());
                match o.count {
                    Some(c) => outcomes = outcomes.map(|t| t + c),
                    None => {
                        outcomes = None;
                        outcome_status = Status::Pending;
                    }
                }
            }
        }
    }
    let value = spec
        .value_per_outcome
        .get(ad_id)
        .copied()
        .or(req.outcome_value_usd);
    let incentive = spec.incentive_per_outcome.unwrap_or(0.0);
    let (primary_value, primary_status) = match (outcome_status, outcomes) {
        (Status::Confirmed, Some(n)) => match req.objective {
            Objective::CostPerOutcome => {
                if n > 0 {
                    (Some(spend / n as f64), Status::Confirmed)
                } else {
                    (None, Status::Unavailable)
                }
            }
            Objective::NetValue => (
                Some(n as f64 * (value.unwrap_or(0.0) - incentive) - spend),
                Status::Confirmed,
            ),
            Objective::MaxConfirmedOutcomes => (Some(n as f64), Status::Confirmed),
        },
        (s, _) => (None, s),
    };
    // Secondary.
    let mut sec_ids = Vec::new();
    let (mut num, mut den) = (Some(0i64), Some(0i64));
    let mut sec_status = Status::Confirmed;
    for d in ds {
        match latest_secondary(&b.secondaries, &d.delivery_id, &req.secondary_metric) {
            None => {
                num = None;
                den = None;
                sec_status = Status::Unavailable;
            }
            Some(s) => {
                sec_ids.push(s.report_id.clone());
                den = match (den, s.denominator) {
                    (Some(a), Some(x)) => Some(a + x),
                    _ => None,
                };
                match s.numerator {
                    Some(x) => num = num.map(|a| a + x),
                    None => {
                        num = None;
                        if sec_status == Status::Confirmed {
                            sec_status = Status::Pending;
                        }
                    }
                }
            }
        }
    }
    let op = req.secondary_operator;
    let limit = req.secondary_limit_pct;
    let mut best_case = None;
    let (secondary_value, meets_limit) = match (sec_status, num, den) {
        (Status::Confirmed, Some(n), Some(d)) if d > 0 => {
            let v = 100.0 * n as f64 / d as f64;
            (Some(v), Some(op.passes(v, limit)))
        }
        (Status::Confirmed, _, _) => {
            sec_status = Status::Unavailable;
            (None, None)
        }
        _ => (None, None),
    };
    let (mut secondary_value, mut meets_limit) = (secondary_value, meets_limit);
    if sec_status == Status::Pending
        && let Some(cb) = spec.cohort_bounds.iter().find(|c| c.ad_id == ad_id)
        && cb.denominator > 0
    {
        let worst = 100.0 * (cb.known_events + cb.unresolved) as f64 / cb.denominator as f64;
        best_case = Some(100.0 * cb.known_events as f64 / cb.denominator as f64);
        secondary_value = Some(worst);
        meets_limit = Some(op.passes(worst, limit));
    }
    let lim = limit_in_force(&b.limits, scope_id, ad_id);
    let ad_limit_usd = lim.map(|l| match l.remaining_capacity {
        Some(0) => 0.0,
        _ => l.max_spend_usd.unwrap_or(f64::INFINITY),
    });
    PairEvidence {
        ad_id: ad_id.to_owned(),
        scope_id: scope_id.to_owned(),
        delivery_ids: ds.iter().map(|d| d.delivery_id.clone()).collect(),
        spend_usd: spend,
        outcomes,
        outcome_status,
        outcome_report_ids: outcome_ids,
        primary_value,
        primary_status,
        secondary_value,
        secondary_status: sec_status,
        numerator: num,
        denominator: den,
        secondary_best_case: best_case,
        secondary_report_ids: sec_ids,
        meets_limit,
        ad_limit_usd: ad_limit_usd.filter(|v| v.is_finite()),
        limit_id: lim.map(|l| l.limit_id.clone()),
        limit_reason: lim.and_then(|l| l.reason.clone()),
        value_per_outcome: value,
    }
}

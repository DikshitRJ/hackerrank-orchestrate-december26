//! A/B analysis: completed comparisons, the cost and timing of a proposed test, and video segment rates.
//!
//! Arms pool their deliveries with the same evidence rules as allocation pairs. The engine states
//! the figures; the narrative layer interprets the prose of `changed_element` and `held_fixed`.

use crate::Status;
use crate::evidence::{PairEvidence, pool};
use ca_data::bundle::CaseBundle;
use ca_data::model::Objective;
use ca_spec::CaseSpec;
use chrono::{Days, NaiveDate};
use serde::Serialize;

/// One arm of a completed comparison.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Arm {
    /// Arm ID.
    pub arm_id: String,
    /// Pooled evidence of the arm's deliveries.
    pub evidence: PairEvidence,
    /// Assignment method text.
    pub assignment: String,
}

/// Figures of one completed comparison visible at the cutoff.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Comparison {
    /// Comparison ID.
    pub comparison_id: String,
    /// Whether every arm was assigned at random.
    pub randomized: bool,
    /// What changed, from the treatment arm.
    pub changed: String,
    /// What was held fixed.
    pub held_fixed: String,
    /// Arms in ID order.
    pub arms: Vec<Arm>,
    /// Whether all arms spent the same amount.
    pub equal_spend: bool,
    /// Arm that wins on the primary metric, if settled.
    pub winner: Option<String>,
    /// Outcome lift of the winner over the other arm, in percent, at equal spend.
    pub outcome_lift_pct: Option<f64>,
    /// Primary-metric improvement of the winner over the other arm, in percent.
    pub primary_improvement_pct: Option<f64>,
    /// Whether the winner also passes the secondary limit.
    pub winner_meets_limit: Option<bool>,
}

/// Builds every completed comparison of the case.
pub fn comparisons(b: &CaseBundle, spec: &CaseSpec) -> Vec<Comparison> {
    let mut ids: Vec<&str> = b
        .ab_tests
        .iter()
        .filter(|v| v.visible)
        .map(|v| v.row.comparison_id.as_str())
        .collect();
    ids.sort();
    ids.dedup();
    ids.into_iter().filter_map(|id| comparison(b, spec, id)).collect()
}

/// Builds one completed comparison from its visible rows, or `None` when it has none.
fn comparison(b: &CaseBundle, spec: &CaseSpec, id: &str) -> Option<Comparison> {
    let rows: Vec<_> = b
        .ab_tests
        .iter()
        .filter(|v| v.visible && v.row.comparison_id == id)
        .map(|v| &v.row)
        .collect();
    let mut arm_ids: Vec<&str> = rows.iter().map(|r| r.arm_id.as_str()).collect();
    arm_ids.sort();
    arm_ids.dedup();
    let mut arms = Vec::new();
    for a in &arm_ids {
        let ds: Vec<_> = rows
            .iter()
            .filter(|r| r.arm_id == *a)
            .filter_map(|r| b.deliveries.iter().find(|d| d.delivery_id == r.delivery_id))
            .collect();
        let first = ds.first()?;
        let evidence = pool(b, spec, &first.ad_id, &first.scope_id, &ds);
        let assignment = rows
            .iter()
            .find(|r| r.arm_id == *a)
            .and_then(|r| r.assignment_method.clone())
            .unwrap_or_default();
        arms.push(Arm {
            arm_id: (*a).to_owned(),
            evidence,
            assignment,
        });
    }
    let randomized = !arms.is_empty()
        && arms
            .iter()
            .all(|a| a.assignment.to_ascii_lowercase().contains("random"));
    let last = rows.iter().max_by_key(|r| &r.arm_id)?;
    let equal_spend = arms
        .windows(2)
        .all(|w| (w[0].evidence.spend_usd - w[1].evidence.spend_usd).abs() < 0.005);
    let settled: Vec<&Arm> = arms
        .iter()
        .filter(|a| a.evidence.primary_status == Status::Confirmed)
        .collect();
    let better = |x: &Arm, y: &Arm| -> bool {
        let (px, py) = (
            x.evidence.primary_value.unwrap_or(f64::NAN),
            y.evidence.primary_value.unwrap_or(f64::NAN),
        );
        match b.request.objective {
            Objective::CostPerOutcome => px < py,
            _ => px > py,
        }
    };
    let (mut winner, mut lift, mut improvement, mut meets) = (None, None, None, None);
    if settled.len() == 2 && arms.len() == 2 {
        let (w, l) = if better(settled[1], settled[0]) {
            (settled[1], settled[0])
        } else {
            (settled[0], settled[1])
        };
        winner = Some(w.arm_id.clone());
        meets = w.evidence.meets_limit;
        if let (Some(ow), Some(ol)) = (w.evidence.outcomes, l.evidence.outcomes)
            && equal_spend
            && ol > 0
        {
            lift = Some(100.0 * (ow - ol) as f64 / ol as f64);
        }
        if let (Some(pw), Some(pl)) = (w.evidence.primary_value, l.evidence.primary_value)
            && pl.abs() > f64::EPSILON
        {
            improvement = Some(100.0 * (pl - pw).abs() / pl.abs());
        }
    }
    Some(Comparison {
        comparison_id: id.to_owned(),
        randomized,
        changed: last.changed_element.clone().unwrap_or_default(),
        held_fixed: last.held_fixed.clone().unwrap_or_default(),
        arms,
        equal_spend,
        winner,
        outcome_lift_pct: lift,
        primary_improvement_pct: improvement,
        winner_meets_limit: meets,
    })
}

/// Cost, budget fit and timing of a proposed test.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TestAssessment {
    /// Arms times media per arm plus the setup fee.
    pub estimated_cost_usd: Option<f64>,
    /// Budget left for the test after the rollout.
    pub available_for_test_usd: f64,
    /// Whether the cost fits the balance.
    pub fits_budget: Option<bool>,
    /// Balance left above the test minimum (negative when short).
    pub room_above_minimum_usd: Option<f64>,
    /// Days to deliver the required recipients per arm.
    pub delivery_days: Option<i64>,
    /// Whether enough recipients are available per arm.
    pub recipients_available: Option<bool>,
    /// Slot date plus delivery and review days.
    pub result_date: Option<String>,
    /// Date the result must be in by.
    pub result_by: Option<String>,
    /// Whether the result date meets that date.
    pub meets_deadline: Option<bool>,
    /// Source of the terms.
    pub source: String,
}

/// Assesses the proposed test of the spec against the balance after the rollout.
///
/// # Arguments
/// * `spec` - the case spec with test pricing.
/// * `available_usd` - budget left after the rollout allocations.
///
/// # Returns
/// `None` when the request prices no test.
pub fn assess_test(spec: &CaseSpec, available_usd: f64) -> Option<TestAssessment> {
    let t = spec.test_pricing.as_ref()?;
    let cost = t.total_cost();
    let delivery_days = match (t.recipients_per_arm, t.per_day) {
        (Some(n), Some(d)) if d > 0 => Some((n + d - 1) / d),
        _ => None,
    };
    let recipients_available = match (t.recipients_per_arm, t.available_per_arm) {
        (Some(n), Some(a)) => Some(n <= a),
        _ => None,
    };
    let result_date = match (&t.slot_date, delivery_days) {
        (Some(s), Some(d)) => add_days(s, d + t.review_days.unwrap_or(0)),
        _ => None,
    };
    let meets_deadline = match (&result_date, &t.result_by) {
        (Some(r), Some(by)) => Some(r <= by),
        _ => None,
    };
    Some(TestAssessment {
        estimated_cost_usd: cost,
        available_for_test_usd: ca_core::num::round2(available_usd),
        fits_budget: cost.map(|c| c <= available_usd + 1e-9),
        room_above_minimum_usd: cost.map(|c| ca_core::num::round2(available_usd - c)),
        delivery_days,
        recipients_available,
        result_date,
        result_by: t.result_by.clone(),
        meets_deadline,
        source: t.source.clone(),
    })
}

/// Adds days to an ISO date, or `None` when the date does not parse.
fn add_days(iso: &str, days: i64) -> Option<String> {
    let d = NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok()?;
    Some(
        d.checked_add_days(Days::new(u64::try_from(days).ok()?))?
            .format("%Y-%m-%d")
            .to_string(),
    )
}

/// Rates of one video segment of a delivery.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SegmentRate {
    /// Segment report ID.
    pub segment_report_id: String,
    /// Delivery ID.
    pub delivery_id: String,
    /// Segment start in ms.
    pub start_ms: i64,
    /// Segment end in ms.
    pub end_ms: i64,
    /// Playbacks at the end over playbacks at the start, in percent.
    pub retention_pct: Option<f64>,
    /// CTA clicks over playbacks at the start, in percent.
    pub cta_rate_pct: Option<f64>,
}

/// Computes the segment rates of every visible video segment report.
pub fn segment_rates(b: &CaseBundle) -> Vec<SegmentRate> {
    let pct = |n: Option<i64>, d: Option<i64>| match (n, d) {
        (Some(n), Some(d)) if d > 0 => Some(100.0 * n as f64 / d as f64),
        _ => None,
    };
    b.segments
        .iter()
        .filter(|v| v.visible)
        .map(|v| SegmentRate {
            segment_report_id: v.row.segment_report_id.clone(),
            delivery_id: v.row.delivery_id.clone(),
            start_ms: v.row.segment_start_ms,
            end_ms: v.row.segment_end_ms,
            retention_pct: pct(v.row.playbacks_at_end, v.row.playbacks_at_start),
            cta_rate_pct: pct(v.row.cta_clicks, v.row.playbacks_at_start),
        })
        .collect()
}

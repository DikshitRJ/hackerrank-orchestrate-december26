//! Solvers: turn qualifying pairs into allocations under every cap.

use crate::evidence::PairEvidence;
use ca_core::num::round2;
use ca_data::bundle::CaseBundle;
use ca_data::model::Objective;
use ca_spec::{CaseSpec, Mode};
use serde::Serialize;
use std::collections::BTreeMap;

/// One funded placement.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Allocation {
    /// Ad ID.
    pub ad_id: String,
    /// Scope ID.
    pub scope_id: String,
    /// Amount in USD, rounded to cents.
    pub amount_usd: f64,
}

/// Why a pair got no (or less) money.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Skip {
    /// Ad ID.
    pub ad_id: String,
    /// Scope ID.
    pub scope_id: String,
    /// Reason.
    pub reason: String,
}

/// Projection of one block or reservation option.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Projection {
    /// Ad ID.
    pub ad_id: String,
    /// Scope ID.
    pub scope_id: String,
    /// Price of the block or reservation.
    pub price_usd: f64,
    /// Whole projected outcomes (rounded down).
    pub projected_outcomes: i64,
    /// Projected net value, for reservations.
    pub projected_net_value: Option<f64>,
}

/// The solver result.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct Plan {
    /// Funded placements, in funding order.
    pub allocations: Vec<Allocation>,
    /// Budget left, rounded to cents.
    pub unallocated_usd: f64,
    /// Pairs not funded or funded below their limit, with reasons.
    pub skips: Vec<Skip>,
    /// Options compared by the block or reservation modes.
    pub projections: Vec<Projection>,
}

/// Efficiency key: lower is better.
fn key(objective: Objective, p: &PairEvidence) -> f64 {
    let spend = p.spend_usd.max(f64::MIN_POSITIVE);
    match objective {
        Objective::CostPerOutcome => p.primary_value.unwrap_or(f64::INFINITY),
        Objective::NetValue => -(p.primary_value.unwrap_or(f64::NEG_INFINITY)) / spend,
        Objective::MaxConfirmedOutcomes => -(p.outcomes.unwrap_or(0) as f64) / spend,
    }
}

fn skip_reason(p: &PairEvidence, spec: &CaseSpec) -> Option<String> {
    if let Some(e) = spec.exclusion(&p.ad_id, &p.scope_id) {
        return Some(format!("excluded: {}", e.reason));
    }
    if p.primary_status != crate::Status::Confirmed {
        return Some(format!("primary metric {}", p.primary_status.as_str()));
    }
    if p.outcomes.is_none_or(|o| o <= 0) {
        return Some("no confirmed outcomes".into());
    }
    match p.meets_limit {
        Some(true) => {}
        Some(false) => return Some("secondary metric misses the limit".into()),
        None => return Some(format!("secondary metric {}", p.secondary_status.as_str())),
    }
    if let (Some(min), Some(o)) = (spec.min_outcomes, p.outcomes)
        && o < min
    {
        return Some(format!("{o} confirmed outcomes, below the required {min}"));
    }
    None
}

/// Builds the plan for one case.
///
/// # Arguments
/// * `b` - the case bundle (budget, scopes, objective).
/// * `spec` - request constraints and solver mode.
/// * `pairs` - resolved evidence.
///
/// # Returns
/// Allocations, the unallocated budget and the reasons behind skipped pairs.
pub fn solve(b: &CaseBundle, spec: &CaseSpec, pairs: &[PairEvidence]) -> Plan {
    let mut plan = Plan::default();
    let mut cands: Vec<&PairEvidence> = Vec::new();
    for p in pairs {
        match skip_reason(p, spec) {
            Some(reason) => plan.skips.push(Skip {
                ad_id: p.ad_id.clone(),
                scope_id: p.scope_id.clone(),
                reason,
            }),
            None => cands.push(p),
        }
    }
    let objective = b.request.objective;
    cands.sort_by(|x, y| {
        key(objective, x)
            .total_cmp(&key(objective, y))
            .then_with(|| x.ad_id.cmp(&y.ad_id))
            .then_with(|| x.scope_id.cmp(&y.scope_id))
    });
    let budget = b.request.budget_usd;
    match spec.mode {
        Mode::Greedy => greedy(b, spec, &cands, budget, &mut plan),
        Mode::OneBlock => one_block(b, &cands, budget, &mut plan),
        Mode::FullBudgetAlternative => alternative(b, spec, &cands, budget, &mut plan),
    }
    plan
}

fn scope_room(b: &CaseBundle) -> BTreeMap<String, f64> {
    b.scopes
        .iter()
        .filter(|s| s.eligible)
        .map(|s| (s.scope_id.clone(), s.max_spend_usd.unwrap_or(f64::INFINITY)))
        .collect()
}

fn greedy(b: &CaseBundle, spec: &CaseSpec, cands: &[&PairEvidence], budget: f64, plan: &mut Plan) {
    let mut room = scope_room(b);
    let as_of = b.request.as_of.as_str();
    // Shared caps in force: for each ad set, the latest cap effective on or before the cutoff.
    let mut caps: Vec<(Vec<String>, f64)> = Vec::new();
    let mut sets: Vec<Vec<String>> = Vec::new();
    for c in &spec.shared_caps {
        let mut ads = c.ads.clone();
        ads.sort();
        if !sets.contains(&ads) {
            sets.push(ads);
        }
    }
    for set in sets {
        let cur = spec
            .shared_caps
            .iter()
            .filter(|c| {
                let mut a = c.ads.clone();
                a.sort();
                a == set && c.effective_on.as_str() <= as_of
            })
            .max_by(|x, y| x.effective_on.cmp(&y.effective_on));
        if let Some(c) = cur {
            caps.push((set, c.amount_usd));
        }
    }
    let mut left = budget;
    for p in cands {
        let mut amount = left.min(*room.get(&p.scope_id).unwrap_or(&0.0));
        if let Some(l) = p.ad_limit_usd {
            amount = amount.min(l);
        }
        for (ads, cap) in &caps {
            if ads.contains(&p.ad_id) {
                amount = amount.min(*cap);
            }
        }
        if amount > 0.0 {
            plan.allocations.push(Allocation {
                ad_id: p.ad_id.clone(),
                scope_id: p.scope_id.clone(),
                amount_usd: round2(amount),
            });
            if let Some(r) = room.get_mut(&p.scope_id) {
                *r -= amount;
            }
            for (ads, cap) in caps.iter_mut() {
                if ads.contains(&p.ad_id) {
                    *cap -= amount;
                }
            }
            left -= amount;
        } else {
            plan.skips.push(Skip {
                ad_id: p.ad_id.clone(),
                scope_id: p.scope_id.clone(),
                reason: "no room left under the caps".into(),
            });
        }
    }
    plan.unallocated_usd = round2(left);
}

fn price(b: &CaseBundle, p: &PairEvidence) -> f64 {
    let cap = b
        .scope(&p.scope_id)
        .and_then(|s| s.max_spend_usd)
        .unwrap_or(f64::INFINITY);
    p.ad_limit_usd.unwrap_or(b.request.budget_usd).min(cap)
}

fn projected(p: &PairEvidence, price_usd: f64) -> i64 {
    let n = p.outcomes.unwrap_or(0) as f64;
    if p.spend_usd <= 0.0 {
        0
    } else {
        (price_usd / p.spend_usd * n + 1e-9).floor() as i64
    }
}

fn one_block(b: &CaseBundle, cands: &[&PairEvidence], budget: f64, plan: &mut Plan) {
    let mut best: Option<(&PairEvidence, f64, i64)> = None;
    for p in cands {
        let pr = price(b, p);
        let proj = projected(p, pr);
        plan.projections.push(Projection {
            ad_id: p.ad_id.clone(),
            scope_id: p.scope_id.clone(),
            price_usd: pr,
            projected_outcomes: proj,
            projected_net_value: None,
        });
        if pr > budget + 1e-9 {
            plan.skips.push(Skip {
                ad_id: p.ad_id.clone(),
                scope_id: p.scope_id.clone(),
                reason: format!("block price ${pr} exceeds the budget"),
            });
            continue;
        }
        let better = match best {
            None => true,
            Some((_, bp, bproj)) => proj > bproj || (proj == bproj && pr < bp),
        };
        if better {
            best = Some((p, pr, proj));
        }
    }
    let mut left = budget;
    if let Some((p, pr, _)) = best {
        plan.allocations.push(Allocation {
            ad_id: p.ad_id.clone(),
            scope_id: p.scope_id.clone(),
            amount_usd: round2(pr),
        });
        left -= pr;
    }
    plan.unallocated_usd = round2(left);
}

fn alternative(b: &CaseBundle, spec: &CaseSpec, cands: &[&PairEvidence], budget: f64, plan: &mut Plan) {
    let incentive = spec.incentive_per_outcome.unwrap_or(0.0);
    let mut best: Option<(&PairEvidence, f64, f64)> = None;
    for p in cands {
        let pr = price(b, p).min(budget);
        let proj = projected(p, pr);
        let unit = p.value_per_outcome.unwrap_or(0.0) - incentive;
        let net = proj as f64 * unit - pr;
        plan.projections.push(Projection {
            ad_id: p.ad_id.clone(),
            scope_id: p.scope_id.clone(),
            price_usd: pr,
            projected_outcomes: proj,
            projected_net_value: Some(round2(net)),
        });
        if net <= 0.0 {
            plan.skips.push(Skip {
                ad_id: p.ad_id.clone(),
                scope_id: p.scope_id.clone(),
                reason: format!("projected net value ${:.2} is not positive", net),
            });
            continue;
        }
        if best.is_none_or(|(_, _, bn)| net > bn) {
            best = Some((p, pr, net));
        }
    }
    let mut left = budget;
    if let Some((p, pr, _)) = best {
        plan.allocations.push(Allocation {
            ad_id: p.ad_id.clone(),
            scope_id: p.scope_id.clone(),
            amount_usd: round2(pr),
        });
        left -= pr;
    }
    plan.unallocated_usd = round2(left);
}

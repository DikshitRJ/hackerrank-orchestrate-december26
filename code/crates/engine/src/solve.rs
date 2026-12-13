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
    /// The booked combination, for the fixed-options mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub booking: Option<BookingChoice>,
}

/// The combination of fixed booking options the plan books, with its combined projections.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct BookingChoice {
    /// Names of the booked options.
    pub options: Vec<String>,
    /// Total price.
    pub cost_usd: f64,
    /// Total projected qualifying outcomes.
    pub projected_outcomes: i64,
    /// Combined projected secondary events (for example uninstalls).
    pub projected_events: i64,
    /// Combined projected installs.
    pub projected_installs: i64,
    /// Combined secondary rate in percent, rounded to cents.
    pub combined_rate_pct: f64,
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

/// Says why a pair cannot be funded (excluded, unconfirmed metric, no outcomes, secondary limit, too few outcomes), or `None` when it can.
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
        Mode::FixedOptions => fixed_options(b, spec, pairs, budget, &mut plan),
    }
    plan
}

/// Spend room per eligible scope: its cap, or unlimited.
fn scope_room(b: &CaseBundle) -> BTreeMap<String, f64> {
    b.scopes
        .iter()
        .filter(|s| s.eligible)
        .map(|s| (s.scope_id.clone(), s.max_spend_usd.unwrap_or(f64::INFINITY)))
        .collect()
}

/// Funds pairs in order of the objective, up to the budget and every scope, ad and shared cap.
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

/// Price of a pair's indivisible block: its ad limit (or the budget) held to the scope cap.
fn price(b: &CaseBundle, p: &PairEvidence) -> f64 {
    let cap = b
        .scope(&p.scope_id)
        .and_then(|s| s.max_spend_usd)
        .unwrap_or(f64::INFINITY);
    p.ad_limit_usd.unwrap_or(b.request.budget_usd).min(cap)
}

/// Whole outcomes a price buys at the pair's observed rate.
fn projected(p: &PairEvidence, price_usd: f64) -> i64 {
    let n = p.outcomes.unwrap_or(0) as f64;
    if p.spend_usd <= 0.0 {
        0
    } else {
        (price_usd / p.spend_usd * n + 1e-9).floor() as i64
    }
}

/// Books the single affordable block with the most projected outcomes.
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

/// Books the reservation with the highest positive net value, or nothing when none is positive.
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

/// Books the legal combination of fixed booking options with the most projected outcomes.
///
/// Each option is bought whole, at most once, and a bundle never joins a standalone buy.
/// A combination must fit the budget, every scope cap and every current ad cap. Its combined
/// projected secondary rate must meet the request limit, and each funded market must meet
/// the per-market cap when the request sets one. Ties go to the cheaper combination. The
/// historical evidence does not gate the options: the signed projections replace it.
///
/// # Arguments
/// * `b` - the case bundle, for scopes, budget and the secondary limit.
/// * `spec` - the parsed booking options and the per-market cap.
/// * `pairs` - all resolved pairs, for the current ad caps.
/// * `budget` - the request budget.
/// * `plan` - receives the allocations, one projection per leg and a skip per rejected option.
fn fixed_options(b: &CaseBundle, spec: &CaseSpec, pairs: &[PairEvidence], budget: f64, plan: &mut Plan) {
    let opts = &spec.booking_options;
    let scope_of = |region: &str| {
        b.scopes
            .iter()
            .find(|s| s.eligible && s.region.as_deref() == Some(region))
            .map(|s| s.scope_id.clone())
    };
    let limit = b.request.secondary_limit_pct;
    let ok_rate = |events: i64, installs: i64, cap: f64| {
        installs > 0 && events as f64 * 100.0 <= cap * installs as f64 + 1e-9
    };
    // Checks one combination; returns its outcomes and cost, or why it fails.
    let check = |pick: &[usize]| -> Result<(i64, f64), String> {
        if pick.iter().any(|i| opts[*i].bundle) && pick.len() > 1 {
            return Err("the bundle overlaps the standalone buys".into());
        }
        let mut spend: BTreeMap<String, f64> = BTreeMap::new();
        let mut ad_spend: BTreeMap<(String, String), f64> = BTreeMap::new();
        let (mut events, mut installs, mut outcomes, mut cost) = (0i64, 0i64, 0i64, 0.0);
        for leg in pick.iter().flat_map(|i| &opts[*i].legs) {
            let scope = scope_of(&leg.region).ok_or(format!("{} has no eligible scope", leg.region))?;
            *spend.entry(scope.clone()).or_default() += leg.amount_usd;
            *ad_spend.entry((leg.ad_id.clone(), scope)).or_default() += leg.amount_usd;
            let (e, n) = (leg.events.unwrap_or(0), leg.installs.unwrap_or(0));
            if let Some(cap) = spec.market_limit_pct
                && !ok_rate(e, n, cap)
            {
                return Err(format!(
                    "{} projects {e} of {n} installs, above the {cap}% market cap",
                    leg.region
                ));
            }
            events += e;
            installs += n;
            outcomes += leg.outcomes;
            cost += leg.amount_usd;
        }
        if cost > budget + 1e-9 {
            return Err(format!("costs ${cost}, above the ${budget} budget"));
        }
        for (scope, v) in &spend {
            if let Some(cap) = b.scope(scope).and_then(|s| s.max_spend_usd)
                && *v > cap + 1e-9
            {
                return Err(format!("${v} in {scope} exceeds its ${cap} cap"));
            }
        }
        for ((ad, scope), v) in &ad_spend {
            if let Some(cap) = pairs
                .iter()
                .find(|p| p.ad_id == *ad && p.scope_id == *scope)
                .and_then(|p| p.ad_limit_usd)
                && *v > cap + 1e-9
            {
                return Err(format!("${v} on {ad} exceeds its ${cap} ad cap"));
            }
        }
        if !ok_rate(events, installs, limit) {
            return Err(format!(
                "combined {events} of {installs} installs misses the {limit}% limit"
            ));
        }
        Ok((outcomes, cost))
    };
    let mut best: Option<(Vec<usize>, i64, f64)> = None;
    for mask in 1u32..(1 << opts.len()) {
        let pick: Vec<usize> = (0..opts.len()).filter(|i| mask & (1 << i) != 0).collect();
        match check(&pick) {
            Ok((n, cost)) => {
                if best
                    .as_ref()
                    .is_none_or(|(_, bn, bc)| n > *bn || (n == *bn && cost < *bc))
                {
                    best = Some((pick, n, cost));
                }
            }
            Err(why) if pick.len() == 1 => plan.skips.push(Skip {
                ad_id: opts[pick[0]]
                    .legs
                    .first()
                    .map(|l| l.ad_id.clone())
                    .unwrap_or_default(),
                scope_id: opts[pick[0]]
                    .legs
                    .first()
                    .and_then(|l| scope_of(&l.region))
                    .unwrap_or_default(),
                reason: format!("option {}: {why}", opts[pick[0]].name),
            }),
            Err(_) => {}
        }
    }
    let mut left = budget;
    if let Some((pick, n, cost)) = best {
        let legs = || pick.iter().flat_map(|i| &opts[*i].legs);
        let events: i64 = legs().filter_map(|l| l.events).sum();
        let installs: i64 = legs().filter_map(|l| l.installs).sum();
        plan.booking = Some(BookingChoice {
            options: pick.iter().map(|i| opts[*i].name.clone()).collect(),
            cost_usd: round2(cost),
            projected_outcomes: n,
            projected_events: events,
            projected_installs: installs,
            combined_rate_pct: if installs > 0 {
                round2(events as f64 * 100.0 / installs as f64)
            } else {
                0.0
            },
        });
        for leg in pick.iter().flat_map(|i| &opts[*i].legs) {
            let scope_id = scope_of(&leg.region).unwrap_or_default();
            plan.projections.push(Projection {
                ad_id: leg.ad_id.clone(),
                scope_id: scope_id.clone(),
                price_usd: leg.amount_usd,
                projected_outcomes: leg.outcomes,
                projected_net_value: None,
            });
            match plan
                .allocations
                .iter_mut()
                .find(|a| a.ad_id == leg.ad_id && a.scope_id == scope_id)
            {
                Some(a) => a.amount_usd = round2(a.amount_usd + leg.amount_usd),
                None => plan.allocations.push(Allocation {
                    ad_id: leg.ad_id.clone(),
                    scope_id,
                    amount_usd: round2(leg.amount_usd),
                }),
            }
            left -= leg.amount_usd;
        }
    }
    plan.unallocated_usd = round2(left);
}

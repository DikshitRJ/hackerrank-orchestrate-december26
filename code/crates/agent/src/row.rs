//! Deterministic parts of the output row and the template narrative.
//!
//! Allocations, metrics and evidence references come only from the engine. The template text is
//! the fallback when the LLM is off or its draft fails validation.

use crate::facts::{CaseFacts, objective_name};
use ca_core::num::round2;
use ca_data::model::Objective;
use ca_engine::Status;
use ca_output::{
    Allocation, Comparison, ComparisonDesign, DecisionMetric, EvidenceRef, PrimaryMetric, Scope,
    SecondaryMetric, Status as OutStatus,
};
use serde_json::Map;
use serde_json::Value;

/// Builds the output scope object for a scope ID.
fn scope(id: &str) -> Scope {
    Scope {
        scope_id: id.to_owned(),
        extra: Map::new(),
    }
}

/// Maps an engine evidence status to the output status.
fn status(s: Status) -> OutStatus {
    match s {
        Status::Confirmed => OutStatus::Confirmed,
        Status::Pending => OutStatus::Pending,
        Status::Unavailable => OutStatus::Unavailable,
        Status::PartialWindow => OutStatus::PartialWindow,
        Status::Projected => OutStatus::Projected,
    }
}

/// Builds one evidence reference.
pub fn eref(source_id: &str, detail: String) -> EvidenceRef {
    EvidenceRef {
        source_id: source_id.to_owned(),
        detail,
        extra: Map::new(),
    }
}

/// Formats a dollar amount without trailing zeros: `$6`, `$2.5`, `$4.75`.
pub fn usd(x: f64) -> String {
    let v = round2(x);
    if (v - v.round()).abs() < 1e-9 {
        format!("${:.0}", v)
    } else {
        format!("${}", format!("{v:.2}").trim_end_matches('0'))
    }
}

/// Formats a number without trailing zeros.
pub fn num(x: f64) -> String {
    let v = round2(x);
    if (v - v.round()).abs() < 1e-9 {
        format!("{:.0}", v)
    } else {
        format!("{v:.2}").trim_end_matches('0').to_owned()
    }
}

/// Builds the allocation records.
pub fn allocations(f: &CaseFacts) -> Vec<Allocation> {
    f.plan
        .allocations
        .iter()
        .map(|a| Allocation {
            ad_variant_id: a.ad_id.clone(),
            scope: scope(&a.scope_id),
            allocation_usd: a.amount_usd,
            extra: Map::new(),
        })
        .collect()
}

/// Builds one metric record per resolved pair.
pub fn metrics(f: &CaseFacts) -> Vec<DecisionMetric> {
    let q = &f.bundle.request;
    let unit = if q.objective == Objective::MaxConfirmedOutcomes {
        "count"
    } else {
        "USD"
    };
    f.pairs
        .iter()
        .map(|p| DecisionMetric {
            ad_variant_id: p.ad_id.clone(),
            scope: scope(&p.scope_id),
            primary: PrimaryMetric {
                name: objective_name(q.objective).to_owned(),
                value: p.primary_value.map(round2),
                unit: unit.to_owned(),
                status: status(p.primary_status),
                extra: Map::new(),
            },
            secondary: SecondaryMetric {
                name: q.secondary_metric.clone(),
                value: p.secondary_value.map(round2),
                unit: "percent".to_owned(),
                status: status(p.secondary_status),
                operator: q.secondary_operator.as_str().to_owned(),
                limit: q.secondary_limit_pct,
                meets_limit: p.meets_limit,
                numerator: None,
                denominator: None,
                extra: Map::new(),
            },
            spend_usd: Some(round2(p.spend_usd)),
            qualifying_outcomes: p.outcomes.and_then(|o| u64::try_from(o).ok()),
            extra: Map::new(),
        })
        .collect()
}

/// Turns a snake_case metric name into a capitalized phrase, for example `refund_rate` into "Refund rate".
fn human(metric: &str) -> String {
    let s = metric.replace('_', " ");
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// Builds the evidence references: request, scopes, reports per pair, limits, comparisons, deliveries, ads.
pub fn evidence_refs(f: &CaseFacts) -> Vec<EvidenceRef> {
    let b = &f.bundle;
    let q = &b.request;
    let mut out = vec![eref(
        &q.case_id,
        format!(
            "{} for {}. Budget {}, secondary limit {} {}%, evidence cutoff {}.",
            objective_name(q.objective),
            q.success_event.replace('_', " "),
            usd(q.budget_usd),
            q.secondary_operator.as_str(),
            num(q.secondary_limit_pct),
            q.as_of
        ),
    )];
    let mut seen: Vec<String> = vec![q.case_id.clone()];
    let mut push = |out: &mut Vec<EvidenceRef>, id: &str, d: String| {
        if !seen.iter().any(|s| s == id) {
            seen.push(id.to_owned());
            out.push(eref(id, d));
        }
    };
    if let Some(br) = &b.brief
        && let Some(cid) = &br.campaign_id
    {
        push(&mut out, cid, format!("Campaign brief {}.", br.file));
    }
    for s in b
        .scopes
        .iter()
        .filter(|s| s.eligible && f.pairs.iter().any(|p| p.scope_id == s.scope_id))
    {
        let cap = s
            .max_spend_usd
            .map(|c| format!(" Spend cap {}.", usd(c)))
            .unwrap_or_default();
        push(
            &mut out,
            &s.scope_id,
            format!("Eligible placement in {}.{cap}", f.region(&s.scope_id)),
        );
    }
    for p in &f.pairs {
        let region = f.region(&p.scope_id);
        for id in &p.outcome_report_ids {
            let d = match p.outcomes {
                Some(n) => format!(
                    "{region} {} for {}: {n} qualifying outcomes on {} spend.",
                    q.success_event.replace('_', " "),
                    p.ad_id,
                    usd(p.spend_usd)
                ),
                None => format!(
                    "{region} qualifying outcome count for {} is {}.",
                    p.ad_id,
                    p.outcome_status.as_str()
                ),
            };
            push(&mut out, id, d);
        }
        for id in &p.secondary_report_ids {
            let row = b
                .secondaries
                .iter()
                .find(|v| &v.row.report_id == id)
                .map(|v| &v.row);
            let d = match row {
                Some(s) => match (s.numerator, s.denominator) {
                    (Some(n), Some(dn)) => format!(
                        "{} for {} in {region} was {n} of {dn}{}.",
                        human(&q.secondary_metric),
                        p.ad_id,
                        s.window_days
                            .map(|w| format!(" over {w} days"))
                            .unwrap_or_default()
                    ),
                    _ => format!(
                        "{} for {} in {region} is pending{}.",
                        human(&q.secondary_metric),
                        p.ad_id,
                        s.settles_on
                            .as_deref()
                            .map(|d| format!(" until {d}"))
                            .unwrap_or_default()
                    ),
                },
                None => format!("{} report for {}.", human(&q.secondary_metric), p.ad_id),
            };
            push(&mut out, id, d);
        }
        if let (Some(l), Some(id)) = (p.ad_limit_usd, &p.limit_id) {
            push(
                &mut out,
                id,
                format!("{} in {region} is limited to {} at the cutoff.", p.ad_id, usd(l)),
            );
        }
    }
    for c in &f.comparisons {
        let arms: Vec<&str> = c.arms.iter().map(|a| a.arm_id.as_str()).collect();
        push(
            &mut out,
            &c.comparison_id,
            format!(
                "{} comparison of {}.",
                if c.randomized {
                    "Randomized"
                } else {
                    "Non-randomized"
                },
                arms.join(" and ")
            ),
        );
    }
    for d in b.deliveries.iter().filter(|d| {
        f.pairs.iter().any(|p| p.delivery_ids.contains(&d.delivery_id))
            || b.referenced_deliveries.contains(&d.delivery_id)
    }) {
        push(
            &mut out,
            &d.delivery_id,
            format!(
                "{} ran in {}{} and spent {}.",
                d.ad_id,
                f.region(&d.scope_id),
                d.delivery_date
                    .as_deref()
                    .map(|x| format!(" on {x}"))
                    .unwrap_or_default(),
                usd(d.spend_usd)
            ),
        );
    }
    for s in &f.segments {
        push(
            &mut out,
            &s.segment_report_id,
            format!(
                "Segment {}-{} ms of {}: retention {}%, CTA rate {}%.",
                s.start_ms,
                s.end_ms,
                s.delivery_id,
                s.retention_pct.map(num).unwrap_or_else(|| "n/a".into()),
                s.cta_rate_pct.map(num).unwrap_or_else(|| "n/a".into())
            ),
        );
    }
    for a in b
        .ads
        .iter()
        .filter(|a| f.pairs.iter().any(|p| p.ad_id == a.ad_id))
    {
        let media = a
            .media_path
            .as_deref()
            .and_then(|m| b.media.iter().find(|x| x.media_path == m));
        let d = media
            .and_then(|m| m.summary.clone())
            .or_else(|| a.ad_copy.clone())
            .unwrap_or_else(|| format!("{} creative", a.ad_id));
        push(&mut out, &a.ad_id, d.chars().take(200).collect());
    }
    out
}

/// Splits "Both arms shared audience, placement, and total arm spend." into items.
pub fn held_items(text: &str) -> Vec<String> {
    let first = text.split(". ").next().unwrap_or(text);
    let body = first
        .trim_start_matches("Both arms shared ")
        .trim_end_matches('.')
        .replace(", and ", ", ")
        .replace(" and ", ", ");
    body.split(", ")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Takes the sentence that states the change, from the treatment arm's text.
pub fn change_item(text: &str) -> String {
    text.split(". ")
        .map(|s| s.trim_end_matches('.'))
        .filter(|s| {
            !s.starts_with("This is")
                && !s.starts_with("The caption")
                && !s.starts_with("The button")
                && !s.starts_with("Arm B")
                && !s.starts_with("The ad has")
        })
        .last()
        .unwrap_or(text)
        .to_owned()
}

/// Template finding of a completed comparison.
pub fn template_finding(f: &CaseFacts, c: &ca_engine::ab::Comparison) -> String {
    let q = &f.bundle.request;
    let parts: Vec<String> = c
        .arms
        .iter()
        .map(|a| {
            let e = &a.evidence;
            let prim = match (e.primary_value, q.objective) {
                (Some(v), Objective::CostPerOutcome) => format!("{} per outcome", usd(v)),
                (Some(v), Objective::NetValue) => format!("{} net value", usd(v)),
                (Some(v), Objective::MaxConfirmedOutcomes) => format!("{} outcomes", num(v)),
                (None, _) => format!("primary {}", e.primary_status.as_str()),
            };
            let sec = e
                .secondary_value
                .map_or(format!("secondary {}", e.secondary_status.as_str()), |v| {
                    format!("{}% {}", num(v), q.secondary_metric.replace('_', " "))
                });
            let pass = match e.meets_limit {
                Some(true) => "within the limit",
                Some(false) => "over the limit",
                None => "limit check open",
            };
            format!(
                "{} ({}) spent {} for {} outcomes: {prim}, {sec}, {pass}.",
                a.arm_id,
                e.ad_id,
                usd(e.spend_usd),
                e.outcomes.map_or("pending".into(), |o| o.to_string())
            )
        })
        .collect();
    let mut s = parts.join(" ");
    if let (Some(w), Some(l)) = (&c.winner, c.outcome_lift_pct) {
        s.push_str(&format!(" {w} had {}% more outcomes at equal spend.", num(l)));
    }
    s
}

/// Template comparisons: completed ones and, when a test is priced or asked for, one proposal.
pub fn template_comparisons(f: &CaseFacts, propose: bool) -> Vec<Comparison> {
    let q = &f.bundle.request;
    let mut out: Vec<Comparison> = f
        .comparisons
        .iter()
        .map(|c| Comparison::Analyzed {
            comparison_id: c.comparison_id.clone(),
            finding: template_finding(f, c),
            design: ComparisonDesign {
                arms: c.arms.iter().map(|a| a.arm_id.clone()).collect(),
                varied: vec![change_item(&c.changed)],
                held_fixed: held_items(&c.held_fixed),
                estimated_cost_usd: None,
                available_for_test_usd: None,
                fits_budget: None,
                fits_deadline: None,
                sample_sizes: None,
                extra: Map::new(),
            },
        })
        .collect();
    if propose {
        let base = f
            .plan
            .allocations
            .first()
            .map(|a| a.ad_id.clone())
            .or_else(|| f.pairs.first().map(|p| p.ad_id.clone()))
            .unwrap_or_else(|| "current ad".into());
        out.push(Comparison::Proposed {
            comparison_id: (),
            decision_rule: format!(
                "Switch if the edit improves {} and {} stays {} {}% after both arms settle. Otherwise keep the current version.",
                objective_name(q.objective).replace('_', " "),
                q.secondary_metric.replace('_', " "),
                if q.secondary_operator.as_str() == "<=" { "at or below" } else { "at or above" },
                num(q.secondary_limit_pct)
            ),
            design: proposed_design(f, vec![format!("current {base}"), format!("edited {base}")], vec!["the element named in the request".into()], vec!["audience".into(), "placement".into(), "offer".into(), "spend per arm".into()]),
        });
    }
    out
}

/// A proposed design with the engine's cost and timing fields.
pub fn proposed_design(
    f: &CaseFacts,
    arms: Vec<String>,
    varied: Vec<String>,
    held_fixed: Vec<String>,
) -> ComparisonDesign {
    let t = f.test.as_ref();
    let sample_sizes = t.and_then(|t| {
        t.delivery_days.map(|d| {
            serde_json::json!({"recipients_per_arm": f.spec.test_pricing.as_ref().and_then(|p| p.recipients_per_arm),
                "delivery_days": d, "result_date": t.result_date, "recipients_available": t.recipients_available})
        })
    });
    ComparisonDesign {
        arms,
        varied,
        held_fixed,
        estimated_cost_usd: t.and_then(|t| t.estimated_cost_usd),
        available_for_test_usd: t.map(|t| t.available_for_test_usd),
        fits_budget: t.and_then(|t| t.fits_budget),
        fits_deadline: t.and_then(|t| t.meets_deadline),
        sample_sizes,
        extra: Map::new(),
    }
}

/// Template rationale from the plan.
pub fn template_rationale(f: &CaseFacts) -> String {
    let q = &f.bundle.request;
    if let Some(b) = &f.plan.booking {
        return format!(
            "Book {} for {}: {} projected qualifying outcomes, with {} of {} projected installs ({}%) against the {}% limit. Leave {} unallocated.",
            b.options.join(" and "),
            usd(b.cost_usd),
            b.projected_outcomes,
            b.projected_events,
            b.projected_installs,
            num(b.combined_rate_pct),
            num(q.secondary_limit_pct),
            usd(f.plan.unallocated_usd)
        );
    }
    let mut s = Vec::new();
    for a in &f.plan.allocations {
        let p = f
            .pairs
            .iter()
            .find(|p| p.ad_id == a.ad_id && p.scope_id == a.scope_id);
        let metric = p.and_then(|p| p.primary_value).map(|v| match q.objective {
            Objective::CostPerOutcome => format!(" at {} per outcome", usd(v)),
            Objective::NetValue => format!(" with {} net value", usd(v)),
            Objective::MaxConfirmedOutcomes => format!(" with {} confirmed outcomes", num(v)),
        });
        let sec = p
            .and_then(|p| p.secondary_value)
            .map(|v| format!(" and {}% {}", num(v), q.secondary_metric.replace('_', " ")));
        s.push(format!(
            "Fund {} in {} with {}{}{}.",
            a.ad_id,
            f.region(&a.scope_id),
            usd(a.amount_usd),
            metric.unwrap_or_default(),
            sec.unwrap_or_default()
        ));
    }
    for k in f.plan.skips.iter().take(3) {
        s.push(format!(
            "{} in {} gets no budget: {}.",
            k.ad_id,
            f.region(&k.scope_id),
            k.reason
        ));
    }
    if f.plan.unallocated_usd > 0.0 {
        s.push(format!("Leave {} unallocated.", usd(f.plan.unallocated_usd)));
    }
    if s.is_empty() {
        s.push(
            "No eligible ad has settled evidence that meets the limit, so the budget stays unallocated."
                .into(),
        );
    }
    s.join(" ")
}

/// Cites the unfunded records a reader would ask about, so the plan shows why they lost.
///
/// A reference delivery is cited when its outcomes beat every fundable pair: the strongest
/// overall and the strongest in each case region. Peer records count only when the request
/// names the peer brand; then a peer delivery that ran in a case scope's region and audience
/// is cited with its peer ad. Each detail states why it is not funded.
///
/// # Arguments
/// * `f` - the case facts.
///
/// # Returns
/// The references, in rank order, without duplicates.
pub fn standout_refs(f: &CaseFacts) -> Vec<EvidenceRef> {
    let best_pair = f.pairs.iter().filter_map(|p| p.outcomes).max().unwrap_or(0);
    let regions: Vec<String> = f.pairs.iter().map(|p| f.region(&p.scope_id)).collect();
    let mut out: Vec<EvidenceRef> = Vec::new();
    let push = |out: &mut Vec<EvidenceRef>, id: &str, d: String| {
        if !out.iter().any(|r| r.source_id == id) {
            out.push(eref(id, d));
        }
    };
    for v in f.other_deliveries() {
        let id = v["delivery_id"].as_str().unwrap_or_default();
        let ad = v["ad_id"].as_str().unwrap_or_default();
        let region = v["region"].as_str().unwrap_or("another market");
        let n = v["outcomes"].as_i64();
        let peer = v["ad_source"] == "peer";
        // A peer brand's results matter only when the request names that brand.
        let named = f
            .bundle
            .ad(ad)
            .and_then(|a| a.brand.as_deref())
            .is_some_and(|b| !b.is_empty() && f.bundle.request.question.contains(b));
        if peer && !named {
            continue;
        }
        let why = if peer {
            "it is a peer brand's ad from another flight and offer, so it is not a fair benchmark"
        } else if v["eligible"] == Value::Bool(false) {
            "its audience or placement is not eligible for this booking"
        } else {
            "it ran outside the scopes this request can book"
        };
        let strong = n.is_some_and(|n| n > best_pair)
            && (v["outcome_rank_overall"] == 1
                || (v["outcome_rank_in_region"] == 1 && regions.iter().any(|r| r == region)));
        if strong {
            push(
                &mut out,
                id,
                format!(
                    "{region} delivery of {ad}: {} qualifying outcomes on {} spend, more than any fundable pair, but {why}.",
                    n.unwrap_or(0),
                    usd(v["spend_usd"].as_f64().unwrap_or(0.0))
                ),
            );
        } else if peer && v["matches_case_scope"] == Value::Bool(true) {
            push(&mut out, ad, format!("Peer creative {ad}; {why}."));
            push(
                &mut out,
                id,
                format!(
                    "Peer delivery of {ad} in {region}, the same region and audience as this case; {why}."
                ),
            );
        }
    }
    out
}

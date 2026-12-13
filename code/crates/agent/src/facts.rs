//! Deterministic case analysis and the fact pack the narrative writer reads.
//!
//! [`analyze`] runs the engine on one bundle. [`CaseFacts::pack`] turns the result into a compact
//! JSON document; every number the writer may state comes from that document.

use ca_core::num::round2;
use ca_data::bundle::CaseBundle;
use ca_data::model::Objective;
use ca_engine::ab::{Comparison, SegmentRate, TestAssessment, assess_test, comparisons, segment_rates};
use ca_engine::evidence::{PairEvidence, resolve};
use ca_engine::solve::{Plan, solve};
use ca_spec::CaseSpec;
use serde_json::{Value, json};

/// Everything the engine decided for one case.
#[derive(Debug, Clone)]
pub struct CaseFacts {
    /// Records visible for the case.
    pub bundle: CaseBundle,
    /// Constraints in force.
    pub spec: CaseSpec,
    /// Evidence per ad and eligible scope.
    pub pairs: Vec<PairEvidence>,
    /// The allocation plan.
    pub plan: Plan,
    /// Completed comparisons.
    pub comparisons: Vec<Comparison>,
    /// Proposed-test assessment, when the request prices a test.
    pub test: Option<TestAssessment>,
    /// Video segment rates.
    pub segments: Vec<SegmentRate>,
}

/// Runs evidence resolution, the solver and the A/B analysis.
pub fn analyze(bundle: CaseBundle, spec: CaseSpec) -> CaseFacts {
    let pairs = resolve(&bundle, &spec);
    let plan = solve(&bundle, &spec, &pairs);
    let comparisons = comparisons(&bundle, &spec);
    let test = assess_test(&spec, plan.unallocated_usd);
    let segments = segment_rates(&bundle);
    CaseFacts {
        bundle,
        spec,
        pairs,
        plan,
        comparisons,
        test,
        segments,
    }
}

/// Returns the contract name of an objective.
pub fn objective_name(o: Objective) -> &'static str {
    match o {
        Objective::CostPerOutcome => "cost_per_outcome",
        Objective::NetValue => "net_value",
        Objective::MaxConfirmedOutcomes => "max_confirmed_outcomes",
    }
}

/// Rounds an optional number to cents for the fact pack; `None` becomes JSON null.
fn r(x: Option<f64>) -> Value {
    x.map_or(Value::Null, |v| json!(round2(v)))
}

/// The on-screen text of one video frame, as `"text" (position)` items without repeats.
///
/// The media index stores it in the frame facts. Wording requirements turn on this text, which a
/// frame's one-line summary often leaves out.
///
/// # Arguments
/// * `frame` - one described video frame.
///
/// # Returns
/// The text items in reading order, empty when the frame shows no text.
pub fn frame_text(frame: &ca_data::model::MediaFrame) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let items = frame
        .facts
        .as_ref()
        .and_then(|f| f["on_screen_text"].as_array().cloned())
        .unwrap_or_default();
    for item in items {
        let Some(text) = item["text"].as_str().map(str::trim).filter(|t| !t.is_empty()) else {
            continue;
        };
        let entry = match item["position"].as_str().filter(|p| !p.is_empty()) {
            Some(position) => format!("\"{text}\" ({position})"),
            None => format!("\"{text}\""),
        };
        if !out.contains(&entry) {
            out.push(entry);
        }
    }
    out
}

impl CaseFacts {
    /// Region label of a scope, for readable text.
    pub fn region(&self, scope_id: &str) -> String {
        self.bundle
            .scope(scope_id)
            .and_then(|s| s.region.clone().or_else(|| s.country.clone()))
            .unwrap_or_else(|| scope_id.to_owned())
    }

    /// Builds the fact pack: request, brief, scopes, pairs, plan, comparisons, test and creatives.
    pub fn pack(&self) -> Value {
        let b = &self.bundle;
        let q = &b.request;
        let scopes: Vec<Value> = b
            .scopes
            .iter()
            .map(|s| {
                json!({"scope_id": s.scope_id, "eligible": s.eligible, "region": s.region, "country": s.country,
                    "audience": s.audience, "platform": s.platform, "channel": s.channel, "os": s.os,
                    "language": s.language, "spend_cap_usd": s.max_spend_usd})
            })
            .collect();
        let pairs: Vec<Value> = self
            .pairs
            .iter()
            .map(|p| {
                json!({"ad_id": p.ad_id, "scope_id": p.scope_id, "region": self.region(&p.scope_id),
                    "deliveries": p.delivery_ids, "spend_usd": round2(p.spend_usd), "qualifying_outcomes": p.outcomes,
                    "outcome_status": p.outcome_status.as_str(), "outcome_reports": p.outcome_report_ids,
                    "primary_value": r(p.primary_value), "primary_status": p.primary_status.as_str(),
                    "secondary_pct": r(p.secondary_value), "secondary_status": p.secondary_status.as_str(),
                    "secondary_counts": [p.numerator, p.denominator], "secondary_best_case_pct": r(p.secondary_best_case),
                    "secondary_reports": p.secondary_report_ids, "meets_limit": p.meets_limit,
                    "ad_limit_usd": p.ad_limit_usd, "limit_id": p.limit_id, "limit_note": p.limit_reason})
            })
            .collect();
        let ads: Vec<Value> = b
            .ads
            .iter()
            .map(|a| {
                let media = a.media_path.as_deref().and_then(|m| b.media.iter().find(|x| x.media_path == m));
                let frames: Vec<Value> = a
                    .media_path
                    .as_deref()
                    .map(|m| {
                        b.frames
                            .iter()
                            .filter(|f| f.media_path == m)
                            .map(|f| {
                                let text = frame_text(f);
                                if text.is_empty() {
                                    json!({"t_ms": f.t_ms, "summary": f.summary})
                                } else {
                                    json!({"t_ms": f.t_ms, "summary": f.summary, "on_screen_text": text})
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                json!({"ad_id": a.ad_id, "source": a.ad_source, "copy": a.ad_copy, "cta": a.cta, "media_path": a.media_path,
                    "media_summary": media.and_then(|m| m.summary.clone()), "media_facts": media.and_then(|m| m.facts.clone()),
                    "frames": frames})
            })
            .collect();
        let comparisons: Vec<Value> = self
            .comparisons
            .iter()
            .map(|c| {
                let arms: Vec<Value> = c
                    .arms
                    .iter()
                    .map(|a| {
                        json!({"arm_id": a.arm_id, "ad_id": a.evidence.ad_id, "region": self.region(&a.evidence.scope_id),
                            "deliveries": a.evidence.delivery_ids, "spend_usd": round2(a.evidence.spend_usd),
                            "qualifying_outcomes": a.evidence.outcomes, "primary_value": r(a.evidence.primary_value),
                            "primary_status": a.evidence.primary_status.as_str(), "secondary_pct": r(a.evidence.secondary_value),
                            "secondary_status": a.evidence.secondary_status.as_str(), "meets_limit": a.evidence.meets_limit,
                            "assignment": a.assignment})
                    })
                    .collect();
                json!({"comparison_id": c.comparison_id, "randomized": c.randomized, "changed": c.changed,
                    "held_fixed": c.held_fixed, "equal_spend": c.equal_spend, "winner_arm": c.winner,
                    "outcome_lift_pct": r(c.outcome_lift_pct), "primary_improvement_pct": r(c.primary_improvement_pct),
                    "winner_meets_limit": c.winner_meets_limit, "arms": arms})
            })
            .collect();
        let segments: Vec<Value> = self
            .segments
            .iter()
            .map(|s| {
                json!({"segment_report_id": s.segment_report_id, "delivery_id": s.delivery_id, "start_ms": s.start_ms,
                    "end_ms": s.end_ms, "retention_pct": r(s.retention_pct), "cta_rate_pct": r(s.cta_rate_pct)})
            })
            .collect();
        let other_deliveries = self.other_deliveries();
        let mut pack = json!({
            "request": {"case_id": q.case_id, "question": q.question, "as_of": q.as_of, "decision_deadline": q.decision_deadline,
                "budget_usd": q.budget_usd, "objective": objective_name(q.objective), "success_event": q.success_event,
                "outcome_value_usd": q.outcome_value_usd, "incentive_cost_usd": q.incentive_cost_usd,
                "secondary_metric": q.secondary_metric, "secondary_operator": q.secondary_operator.as_str(),
                "secondary_limit_pct": q.secondary_limit_pct},
            "brief": b.brief.as_ref().map(|x| x.content.chars().take(1500).collect::<String>()),
            "scopes": scopes,
            "pairs": pairs,
            "plan": {"allocations": self.plan.allocations, "unallocated_usd": self.plan.unallocated_usd,
                "not_funded": self.plan.skips, "options": self.plan.projections},
            "constraints": {"mode": self.spec.mode, "min_outcomes": self.spec.min_outcomes, "shared_caps": self.spec.shared_caps,
                "exclusions": self.spec.exclusions, "requirements": self.spec.requirements,
                "cohort_bounds": self.spec.cohort_bounds},
            "completed_comparisons": comparisons,
            "proposed_test_terms": self.test,
            "video_segments": segments,
            "ads": ads,
            "other_deliveries": other_deliveries,
        });
        // Only fixed-options plans carry a booking; other packs (and their recordings) stay as they were.
        if let Some(booking) = &self.plan.booking {
            pack["plan"]["booked_combination"] = json!(booking);
        }
        pack
    }

    /// Visible deliveries that no fundable pair uses: ineligible case scopes and peer ads.
    ///
    /// The writer may cite one when the request points at it (for example "the 30 Chicago
    /// requests" or "the peer creative"). At most eight, most outcomes first.
    pub(crate) fn other_deliveries(&self) -> Vec<Value> {
        let b = &self.bundle;
        let used: Vec<&String> = self.pairs.iter().flat_map(|p| p.delivery_ids.iter()).collect();
        let mut rows: Vec<(i64, Value)> = b
            .deliveries
            .iter()
            .filter(|d| !used.contains(&&d.delivery_id))
            .filter(|d| d.delivery_date.as_deref().is_none_or(|x| x <= b.request.as_of.as_str()))
            .map(|d| {
                let scope = b.scopes.iter().chain(b.reference_scopes.iter()).find(|s| s.scope_id == d.scope_id);
                let report = b
                    .outcomes
                    .iter()
                    .filter(|o| o.visible && o.row.delivery_id == d.delivery_id && o.row.stage == "outcome")
                    .filter(|o| o.row.event == b.request.success_event)
                    .max_by(|x, y| x.row.reported_on.cmp(&y.row.reported_on));
                let count = report.and_then(|o| o.row.count);
                let source = b.ad(&d.ad_id).map(|a| a.ad_source.clone());
                // A reference delivery is comparable when it ran in a case scope's region and audience.
                let matches_case_scope = scope.is_some_and(|s| {
                    b.scopes
                        .iter()
                        .any(|c| c.region == s.region && c.audience == s.audience)
                });
                (
                    count.unwrap_or(-1),
                    json!({"delivery_id": d.delivery_id, "ad_id": d.ad_id, "ad_source": source,
                        "scope_id": d.scope_id, "eligible": scope.map(|s| s.eligible),
                        "region": scope.and_then(|s| s.region.clone()), "audience": scope.and_then(|s| s.audience.clone()),
                        "date": d.delivery_date, "spend_usd": round2(d.spend_usd), "impressions": d.impressions,
                        "clicks": d.clicks, "outcomes": count, "outcome_report": report.map(|o| o.row.report_id.clone()),
                        "matches_case_scope": matches_case_scope}),
                )
            })
            .collect();
        rows.sort_by_key(|x| std::cmp::Reverse(x.0));
        // Rank by outcomes overall and within each region, so "the stronger" or "the highest"
        // record the request names can be read off directly.
        let ranked: Vec<Value> = rows
            .iter()
            .enumerate()
            .map(|(i, (n, v))| {
                let region = v["region"].clone();
                let in_region = rows
                    .iter()
                    .filter(|(m, w)| w["region"] == region && m > n)
                    .count()
                    + 1;
                let mut v = v.clone();
                v["outcome_rank_overall"] = json!(i + 1);
                v["outcome_rank_in_region"] = json!(in_region);
                v
            })
            .collect();
        // Keep the eight strongest, plus every peer delivery (they often have no outcome count).
        ranked
            .into_iter()
            .enumerate()
            .filter(|(i, v)| *i < 8 || v["ad_source"] == "peer")
            .map(|(_, v)| v)
            .collect()
    }
}

//! The per-campaign loop: rules, cascade, engine, narrative, and the output row with its trace.

use crate::constraints::{self, CascadeLog};
use crate::facts::{CaseFacts, analyze};
use crate::llm::{Llm, ModelCall};
use crate::narrative::{self, Narrative};
use crate::recordings::FileDecisionCache;
use crate::row;
use ca_data::bundle::CaseBundle;
use ca_data::load::Dataset;
use ca_data::model::Request;
use ca_decide::DecisionClient;
use ca_output::OutputRow;
use serde_json::{Value, json};

/// Model clients of a run; `None` turns a tier off.
#[derive(Clone, Default)]
pub struct Models {
    /// LLM for the cascade and the narrative.
    pub llm: Option<Llm>,
    /// Decision model for requirement checks.
    pub laya: Option<DecisionClient<FileDecisionCache>>,
}

/// The result of one case.
#[derive(Debug, Clone)]
pub struct CaseResult {
    /// Output row.
    pub row: OutputRow,
    /// Trace: inputs used, constraints, evidence, plan, model calls and validation.
    pub trace: Value,
    /// Model calls made.
    pub calls: Vec<ModelCall>,
}

/// Plans one case.
///
/// # Arguments
/// * `ds` - the loaded dataset.
/// * `req` - the request to answer.
/// * `models` - model clients; with none, the plan uses rules and templates only.
pub async fn plan_case(ds: &Dataset, req: &Request, models: &Models) -> CaseResult {
    let bundle = CaseBundle::build(ds, req);
    let mut spec = ca_spec::parse::parse(&bundle);
    let first = analyze(bundle.clone(), spec.clone());
    // Leftover sentences first: the cascade then sees any extracted cap or count.
    let (extract_calls, extracted) = match &models.llm {
        Some(llm) => crate::extract::extract(&first, &mut spec, llm).await,
        None => (Vec::new(), Vec::new()),
    };
    let (mut calls, mut cascade) = if models.llm.is_some() || models.laya.is_some() {
        constraints::resolve(&first, &mut spec, models.laya.as_ref(), models.llm.as_ref()).await
    } else {
        (Vec::new(), CascadeLog::default())
    };
    calls.splice(0..0, extract_calls);
    cascade.decisions.splice(0..0, extracted);
    let facts: CaseFacts = if spec == first.spec {
        first
    } else {
        analyze(bundle, spec)
    };
    let narrative: Narrative = match &models.llm {
        Some(llm) => {
            let (n, c) = narrative::write(&facts, llm).await;
            calls.extend(c);
            n
        }
        None => narrative::template(&facts),
    };
    let row = OutputRow {
        case_id: req.case_id.clone(),
        allocations: row::allocations(&facts),
        unallocated_budget_usd: facts.plan.unallocated_usd,
        decision_metrics: row::metrics(&facts),
        creative_recommendations: narrative.recommendations.clone(),
        comparisons: narrative.comparisons.clone(),
        evidence_refs: {
            let mut refs = row::evidence_refs(&facts);
            for r in row::standout_refs(&facts).iter().chain(&narrative.extra_refs) {
                if !refs.iter().any(|x| x.source_id == r.source_id) {
                    refs.push(r.clone());
                }
            }
            refs
        },
        rationale: narrative.rationale.clone(),
    };
    let trace = json!({
        "case_id": req.case_id,
        "retrieved": {
            "brief": facts.bundle.brief.as_ref().map(|b| b.file.clone()),
            "scopes": facts.bundle.scopes.iter().map(|s| json!({"scope_id": s.scope_id, "eligible": s.eligible})).collect::<Vec<_>>(),
            "deliveries": facts.bundle.deliveries.iter().map(|d| d.delivery_id.clone()).collect::<Vec<_>>(),
            "outcome_reports_visible": facts.bundle.outcomes.iter().filter(|v| v.visible).count(),
            "outcome_reports_hidden_after_cutoff": facts.bundle.outcomes.iter().filter(|v| !v.visible).count(),
            "limits_visible": facts.bundle.limits.iter().filter(|v| v.visible).count(),
            "media": facts.bundle.media.iter().map(|m| m.media_path.clone()).collect::<Vec<_>>(),
        },
        "spec": facts.spec,
        "cascade": cascade,
        "evidence": facts.pairs,
        "plan": facts.plan,
        "comparisons": facts.comparisons,
        "test": facts.test,
        "narrative": {"source": narrative.source, "rejected_drafts": narrative.rejected},
        "model_calls": calls,
    });
    CaseResult { row, trace, calls }
}

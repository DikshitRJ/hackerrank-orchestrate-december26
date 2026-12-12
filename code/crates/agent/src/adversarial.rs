//! Adversarial review: an LLM solves sampled scored cases from raw records, and code diffs its
//! allocation against the engine plan.
//!
//! The review is a diagnostic. A disagreement marks a case for a person to read; it changes no
//! output.
//!
//! Imports: `ca_data` (case bundle), `ca_spec` (mode), [`crate::facts`] (engine plan),
//! [`crate::llm`] (model calls).
//!
//! Exports: [`Sample`], [`Review`], [`group`], [`sample`], [`params`], [`system`], [`prompt`],
//! [`engine_plan`], [`review`], [`report`].
//!
//! Functions: `template` names the request template; `diff` compares two allocations.

use crate::facts::analyze;
use crate::llm::{Llm, ModelCall, json_object};
use ca_data::bundle::CaseBundle;
use ca_data::load::Dataset;
use ca_data::model::Request;
use ca_engine::solve::Plan;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Request templates of the scored set, each with a phrase that identifies it. First match wins.
const TEMPLATES: &[(&str, &str)] = &[
    ("unproven_option", "before funding an unproven option"),
    ("shared_cap", "shared cap covers"),
    ("one_block", "complete block"),
    ("full_budget", "full-budget alternatives"),
    ("contribution_block", "maximize the contribution from retained"),
    ("booking_options", "fixed booking options"),
    ("conditional_test", "settled count of zero"),
    ("placement_review", "placement review"),
    ("performance_deck", "latest performance deck"),
    ("single_edit", "account team credits"),
    ("past_report", "A past campaign report"),
    ("breakdown", "Explain which breakdown"),
    ("ab_review", "Review the A/B report"),
    ("disappointing_launch", "disappointing launch"),
    ("result_disagrees", "final result disagree"),
    ("engagement_target", "engagement target"),
    ("next_spend", "Which additional spend"),
    ("earns_next", "Which creative earns"),
    ("audited_rate", "audited rate must be"),
    ("market_split", "two approved markets"),
    ("go_live", "Decide what can go live today"),
    ("placement_approval", "placement approval"),
];

/// Returns the template name of a question, or `other`.
fn template(question: &str) -> &'static str {
    TEMPLATES
        .iter()
        .find(|(_, phrase)| question.contains(phrase))
        .map_or("other", |(name, _)| name)
}

/// One sampled case.
#[derive(Debug, Clone)]
pub struct Sample {
    /// Solver mode and request template.
    pub group: String,
    /// The scored request.
    pub request: Request,
}

/// Returns the group of a request: the solver mode the rules choose, then the template.
pub fn group(ds: &Dataset, request: &Request) -> String {
    let spec = ca_spec::parse::parse(&CaseBundle::build(ds, request));
    let mode = serde_json::to_value(spec.mode).unwrap_or_default();
    format!(
        "{}/{}",
        mode.as_str().unwrap_or("unknown"),
        template(&request.question)
    )
}

/// Picks the first `per_group` scored requests of every group.
///
/// # Returns
/// Samples ordered by group, then by dataset order.
pub fn sample(ds: &Dataset, per_group: usize) -> Vec<Sample> {
    let mut groups: BTreeMap<String, Vec<Request>> = BTreeMap::new();
    for r in &ds.requests {
        let picked = groups.entry(group(ds, r)).or_default();
        if picked.len() < per_group {
            picked.push(r.clone());
        }
    }
    groups
        .into_iter()
        .flat_map(|(group, requests)| {
            requests.into_iter().map(move |request| Sample {
                group: group.clone(),
                request,
            })
        })
        .collect()
}

/// Extra request fields of every review call.
pub fn params() -> Value {
    json!({"seed": 7})
}

/// Builds the system prompt from the published rules (`problem_statement.md`).
pub fn system(rules: &str) -> String {
    format!(
        "You plan one campaign budget from raw database records. Follow the published rules below. \
         Use only records with \"visible\": true or with no visibility flag. Fund only eligible scopes. \
         Reply with one JSON object and nothing else: \
         {{\"allocations\": [{{\"ad_id\": \"...\", \"scope_id\": \"...\", \"amount_usd\": 0}}], \
         \"unallocated_budget_usd\": 0}}\n\n{rules}"
    )
}

/// Builds the user prompt: the raw case bundle as JSON.
pub fn prompt(ds: &Dataset, request: &Request) -> String {
    serde_json::to_string(&CaseBundle::build(ds, request)).unwrap_or_default()
}

/// Returns the plan of the engine with the rule parsers only.
pub fn engine_plan(ds: &Dataset, request: &Request) -> Plan {
    let bundle = CaseBundle::build(ds, request);
    let spec = ca_spec::parse::parse(&bundle);
    analyze(bundle, spec).plan
}

#[derive(Deserialize)]
struct Answer {
    allocations: Vec<Line>,
    unallocated_budget_usd: f64,
}

#[derive(Deserialize)]
struct Line {
    ad_id: String,
    scope_id: String,
    amount_usd: f64,
}

/// The review of one case.
#[derive(Debug, Clone)]
pub struct Review {
    /// The case.
    pub sample: Sample,
    /// Differences from the engine plan, or why the LLM gave no usable answer.
    pub outcome: Result<Vec<String>, String>,
    /// The model call, when a reply arrived.
    pub call: Option<ModelCall>,
}

/// Lists the amounts that differ between the engine plan and the LLM answer by a cent or more.
fn diff(plan: &Plan, answer: &Answer) -> Vec<String> {
    let mut amounts: BTreeMap<(&str, &str), (f64, f64)> = BTreeMap::new();
    for a in &plan.allocations {
        amounts.entry((&a.ad_id, &a.scope_id)).or_default().0 += a.amount_usd;
    }
    for a in &answer.allocations {
        amounts.entry((&a.ad_id, &a.scope_id)).or_default().1 += a.amount_usd;
    }
    let differs = |engine: f64, llm: f64| (engine - llm).abs() >= 0.005;
    let mut out: Vec<String> = amounts
        .into_iter()
        .filter(|(_, (engine, llm))| differs(*engine, *llm))
        .map(|((ad, scope), (engine, llm))| format!("{ad} in {scope}: engine ${engine:.2}, LLM ${llm:.2}"))
        .collect();
    let (engine, llm) = (plan.unallocated_usd, answer.unallocated_budget_usd);
    if differs(engine, llm) {
        out.push(format!("unallocated: engine ${engine:.2}, LLM ${llm:.2}"));
    }
    out
}

/// Asks the LLM to solve one case and diffs its answer. A failed call is part of the result.
///
/// # Arguments
/// * `ds` - the loaded dataset.
/// * `sample` - the case to review.
/// * `llm` - the model client.
/// * `system` - the prompt from [`system`].
pub async fn review(ds: &Dataset, sample: Sample, llm: &Llm, system: &str) -> Review {
    let reply = llm
        .complete("adversarial_review", system, &prompt(ds, &sample.request))
        .await;
    let (outcome, call) = match reply {
        Ok((text, call)) => {
            let outcome = json_object(&text)
                .ok_or_else(|| "reply has no JSON object".to_owned())
                .and_then(|j| serde_json::from_str::<Answer>(j).map_err(|e| e.to_string()))
                .map(|answer| diff(&engine_plan(ds, &sample.request), &answer));
            (outcome, Some(call))
        }
        Err(e) => (Err(e.to_string()), None),
    };
    Review {
        sample,
        outcome,
        call,
    }
}

/// Renders the Markdown diff report.
pub fn report(reviews: &[Review], model: &str) -> String {
    let status = |r: &Review| match &r.outcome {
        Ok(d) if d.is_empty() => "agree",
        Ok(_) => "disagree",
        Err(_) => "no answer",
    };
    let count = |s: &str| reviews.iter().filter(|r| status(r) == s).count();
    let tokens = reviews
        .iter()
        .filter_map(|r| r.call.as_ref())
        .fold((0, 0), |(i, o), c| (i + c.input_tokens, o + c.output_tokens));
    let mut out = format!(
        "# Adversarial review\n\nModel `{model}` solved {} sampled cases from raw records. \
         The engine plan uses the rule parsers only.\n\n\
         {} agree, {} disagree, {} no answer. Tokens: {} input, {} output.\n\n\
         | Case | Group | Result |\n|---|---|---|\n",
        reviews.len(),
        count("agree"),
        count("disagree"),
        count("no answer"),
        tokens.0,
        tokens.1,
    );
    for r in reviews {
        let _ = writeln!(
            out,
            "| {} | {} | {} |",
            r.sample.request.case_id,
            r.sample.group,
            status(r)
        );
    }
    out.push_str("\n## Differences\n");
    for r in reviews {
        let lines = match &r.outcome {
            Ok(d) => d.clone(),
            Err(e) => vec![format!("no answer: {e}")],
        };
        if lines.is_empty() {
            continue;
        }
        let _ = writeln!(out, "\n### {}\n", r.sample.request.case_id);
        for line in lines {
            let _ = writeln!(out, "- {line}");
        }
    }
    out
}

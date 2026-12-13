//! The narrative writer: the LLM drafts the text fields from the fact pack, the validators check
//! them, and the template fills anything that fails twice.

use crate::facts::CaseFacts;
use crate::llm::{Llm, ModelCall, json_object};
use crate::row;
use crate::validate::Allowed;
use ca_output::{Comparison, ComparisonDesign, CreativeRecommendation};
use serde::Deserialize;
use serde_json::{Map, Value};

/// System prompt of the writer.
pub const SYSTEM: &str = include_str!("../prompts/narrative.md");

#[derive(Debug, Deserialize)]
struct Draft {
    rationale: String,
    #[serde(default)]
    creative_recommendations: Vec<DraftRec>,
    #[serde(default)]
    analyzed: Vec<DraftAnalyzed>,
    #[serde(default)]
    proposed: Vec<DraftProposed>,
    #[serde(default)]
    extra_citations: Vec<DraftCitation>,
}

#[derive(Debug, Deserialize)]
struct DraftCitation {
    source_id: String,
    detail: String,
}

#[derive(Debug, Deserialize)]
struct DraftRec {
    ad_variant_id: Option<String>,
    element: String,
    proposed_change: String,
    #[serde(default)]
    reference: Option<String>,
    #[serde(default)]
    source_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DraftAnalyzed {
    comparison_id: String,
    #[serde(default)]
    varied: Vec<String>,
    #[serde(default)]
    held_fixed: Vec<String>,
    finding: String,
}

#[derive(Debug, Deserialize)]
struct DraftProposed {
    arms: Vec<String>,
    varied: Vec<String>,
    held_fixed: Vec<String>,
    decision_rule: String,
}

/// The text fields of one output row.
#[derive(Debug, Clone)]
pub struct Narrative {
    /// Rationale cell.
    pub rationale: String,
    /// Creative recommendations.
    pub recommendations: Vec<CreativeRecommendation>,
    /// Completed and proposed comparisons.
    pub comparisons: Vec<Comparison>,
    /// Extra evidence records the request points at (validated IDs from the fact pack).
    pub extra_refs: Vec<ca_output::EvidenceRef>,
    /// `llm` or `template`.
    pub source: String,
    /// Validation problems of rejected drafts.
    pub rejected: Vec<String>,
}

/// Tells whether the request asks for a test or prices one.
pub fn wants_test(f: &CaseFacts) -> bool {
    if f.test.is_some() {
        return true;
    }
    let q = f.bundle.request.question.to_ascii_lowercase();
    [
        "propose a test",
        "design a test",
        "a/b test",
        "follow-up test",
        "follow-up that",
        "controlled test",
        "design a comparison",
        "controlled next test",
        "next test",
        "specify a follow-up",
        "what should a follow-up",
        "propose one way",
        "rerun",
        "experiment",
    ]
    .iter()
    .any(|k| q.contains(k))
        || PROPOSAL
            .iter()
            .any(|p| regex::Regex::new(p).is_ok_and(|re| q.split('.').any(|sentence| re.is_match(sentence))))
}

/// Sentence patterns that ask for a new test without the fixed phrases above,
/// for example "propose a single opening-shot test" or "a testable sentence".
const PROPOSAL: &[&str] = &[
    r"propose.*\btest",
    r"future test",
    r"testable",
    r"recommend.*\btest",
];

/// Builds the template narrative.
pub fn template(f: &CaseFacts) -> Narrative {
    Narrative {
        rationale: row::template_rationale(f),
        recommendations: Vec::new(),
        comparisons: row::template_comparisons(f, wants_test(f)),
        extra_refs: Vec::new(),
        source: "template".into(),
        rejected: Vec::new(),
    }
}

/// Collects the numbers a draft may state: every number in the pack plus derived totals, gaps and ratios.
fn allowed(f: &CaseFacts, pack: &str) -> Allowed {
    let mut a = Allowed::from_text(pack);
    let q = &f.bundle.request;
    a.add(q.budget_usd - f.plan.unallocated_usd);
    for p in &f.pairs {
        if let Some(v) = p.primary_value {
            a.add(v);
            if p.spend_usd > 0.0 {
                a.add(v / p.spend_usd);
            }
        }
        if let Some(v) = p.secondary_value {
            a.add(v);
            a.add((v - q.secondary_limit_pct).abs());
        }
        if let Some(l) = p.ad_limit_usd {
            a.add(l);
        }
    }
    for c in &f.comparisons {
        if let [x, y] = c.arms.as_slice() {
            if let (Some(a1), Some(a2)) = (x.evidence.outcomes, y.evidence.outcomes) {
                a.add((a1 - a2).abs() as f64);
            }
            if let (Some(p1), Some(p2)) = (x.evidence.primary_value, y.evidence.primary_value) {
                a.add((p1 - p2).abs());
            }
        }
    }
    a
}

/// Checks a draft against the facts and returns one message per problem, for the retry prompt.
fn check(f: &CaseFacts, a: &Allowed, d: &Draft, need_test: bool) -> Vec<String> {
    let mut e = a.check("rationale", &d.rationale);
    if d.rationale.trim().is_empty() {
        e.push("rationale is empty".into());
    }
    // A fixed-options plan: the rationale must name the booked options and their outcome total.
    if let Some(b) = &f.plan.booking {
        let text = d.rationale.to_lowercase();
        for name in &b.options {
            if !text.contains(&name.to_lowercase()) {
                e.push(format!(
                    "rationale: name the booked option \"{name}\" (plan.booked_combination)"
                ));
            }
        }
        let total = states_count(&text, b.projected_outcomes);
        if !total {
            e.push(format!(
                "rationale: state the booked combination's {} projected outcomes",
                b.projected_outcomes
            ));
        }
    }
    for (i, r) in d.creative_recommendations.iter().enumerate() {
        if let Some(id) = &r.ad_variant_id
            && !a.knows(id)
        {
            e.push(format!("creative_recommendations[{i}]: unknown ad {id}"));
        }
        e.extend(a.check(
            &format!("creative_recommendations[{i}].proposed_change"),
            &r.proposed_change,
        ));
        if let Some(x) = &r.reference {
            e.extend(a.check(&format!("creative_recommendations[{i}].reference"), x));
        }
    }
    for x in &d.analyzed {
        if !f.comparisons.iter().any(|c| c.comparison_id == x.comparison_id) {
            e.push(format!(
                "analyzed: {} is not a completed comparison",
                x.comparison_id
            ));
        }
        e.extend(a.check(&format!("analyzed {} finding", x.comparison_id), &x.finding));
    }
    for (i, p) in d.proposed.iter().enumerate() {
        e.extend(a.check(&format!("proposed[{i}].decision_rule"), &p.decision_rule));
        if p.arms.len() < 2 {
            e.push(format!("proposed[{i}]: needs two arms"));
        }
    }
    for (i, c) in d.extra_citations.iter().enumerate() {
        if !a.knows(&c.source_id) {
            e.push(format!("extra_citations[{i}]: unknown record {}", c.source_id));
        }
        e.extend(a.check(&format!("extra_citations[{i}].detail"), &c.detail));
    }
    if need_test && d.proposed.is_empty() {
        e.push("the request asks for a test: add one proposed comparison".into());
    }
    e
}

/// Turns a checked draft into the narrative, filling each comparison from the template where the draft skipped it.
fn assemble(f: &CaseFacts, d: Draft) -> Narrative {
    let mut comparisons = Vec::new();
    for c in &f.comparisons {
        let drafted = d.analyzed.iter().find(|x| x.comparison_id == c.comparison_id);
        let t = row::template_comparisons(f, false).into_iter().find(
            |x| matches!(x, Comparison::Analyzed { comparison_id, .. } if *comparison_id == c.comparison_id),
        );
        match (drafted, t) {
            (Some(x), _) => comparisons.push(Comparison::Analyzed {
                comparison_id: c.comparison_id.clone(),
                finding: x.finding.clone(),
                design: ComparisonDesign {
                    arms: c.arms.iter().map(|a| a.arm_id.clone()).collect(),
                    varied: if x.varied.is_empty() {
                        vec![row::change_item(&c.changed)]
                    } else {
                        x.varied.clone()
                    },
                    held_fixed: if x.held_fixed.is_empty() {
                        row::held_items(&c.held_fixed)
                    } else {
                        x.held_fixed.clone()
                    },
                    estimated_cost_usd: None,
                    available_for_test_usd: None,
                    fits_budget: None,
                    fits_deadline: None,
                    sample_sizes: None,
                    extra: Map::new(),
                },
            }),
            (None, Some(t)) => comparisons.push(t),
            (None, None) => {}
        }
    }
    for p in d.proposed.into_iter().take(1) {
        comparisons.push(Comparison::Proposed {
            comparison_id: (),
            decision_rule: p.decision_rule,
            design: row::proposed_design(f, p.arms, p.varied, p.held_fixed),
        });
    }
    let recommendations = d
        .creative_recommendations
        .into_iter()
        .take(2)
        .map(|r| {
            let mut extra = Map::new();
            if let Some(s) = r.source_id {
                extra.insert("source_id".into(), Value::String(s));
            }
            CreativeRecommendation {
                ad_variant_id: r.ad_variant_id,
                element: r.element,
                proposed_change: r.proposed_change,
                reference: r.reference,
                extra,
            }
        })
        .collect();
    let extra_refs = d
        .extra_citations
        .into_iter()
        .take(3)
        .map(|c| row::eref(&c.source_id, c.detail))
        .collect();
    Narrative {
        rationale: d.rationale,
        recommendations,
        comparisons,
        extra_refs,
        source: "llm".into(),
        rejected: Vec::new(),
    }
}

/// The first user message for a case: the fact pack and whether a test is asked for.
pub fn first_prompt(f: &CaseFacts) -> String {
    let pack_text = serde_json::to_string(&f.pack()).unwrap_or_default();
    format!(
        "FACTS:\n{pack_text}\n\nThe request {} a proposed test.\nReturn the JSON object now.",
        if wants_test(f) {
            "asks for"
        } else {
            "does not ask for"
        }
    )
}

/// Drafts the narrative with the LLM, retrying once with the validation errors.
///
/// # Returns
/// The narrative (LLM or template) and the model calls made.
pub async fn write(f: &CaseFacts, llm: &Llm) -> (Narrative, Vec<ModelCall>) {
    let pack = f.pack();
    let pack_text = serde_json::to_string(&pack).unwrap_or_default();
    let a = allowed(f, &pack_text);
    let need_test = wants_test(f);
    let mut calls = Vec::new();
    let mut rejected = Vec::new();
    let mut user = first_prompt(f);
    for _ in 0..2 {
        let reply = match llm.complete("narrative", SYSTEM, &user).await {
            Ok((text, call)) => {
                calls.push(call);
                text
            }
            Err(e) => {
                rejected.push(e.to_string());
                break;
            }
        };
        let draft = json_object(&reply).and_then(|j| serde_json::from_str::<Draft>(j).ok());
        let Some(d) = draft else {
            rejected.push("reply is not the JSON object".into());
            user.push_str(
                "\n\nYour last reply was not valid JSON with the required keys. Return only the JSON object.",
            );
            continue;
        };
        let errs = check(f, &a, &d, need_test);
        if errs.is_empty() {
            let mut n = assemble(f, d);
            n.rejected = rejected;
            return (n, calls);
        }
        user.push_str(&format!(
            "\n\nYour last draft had these problems. Fix them and use only numbers and IDs from FACTS:\n- {}",
            errs.join("\n- ")
        ));
        rejected.extend(errs);
    }
    let mut n = template(f);
    n.rejected = rejected;
    (n, calls)
}

/// Tells whether a text states a count as a whole number (so 20 does not match "$120" or "20.5").
///
/// # Arguments
/// * `text` - the text to search.
/// * `n` - the count.
///
/// # Returns
/// True when the count appears on its own.
fn states_count(text: &str, n: i64) -> bool {
    regex::Regex::new(&format!(r"(?:^|[^\d.$]){n}(?:[^\d.]|\.(?:\D|$)|$)")).is_ok_and(|re| re.is_match(text))
}

#[cfg(test)]
mod count_tests {
    use super::states_count;

    #[test]
    fn a_count_must_stand_alone() {
        assert!(states_count("the plan projects 20 orders.", 20));
        assert!(states_count("orders: 20.", 20));
        assert!(!states_count("the $120 budget", 20));
        assert!(!states_count("a 20.5% rate", 20));
    }
}

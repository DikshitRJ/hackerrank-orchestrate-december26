//! Constraint extraction for the request sentences that no rule parser read.
//!
//! One LLM call per case with leftovers classifies each sentence. Code applies only the typed
//! constraints the engine already supports (a minimum outcome count and a shared spend cap), and
//! only when the quote, its number and its ads check out and the rules have not set the field.
//! Any other constraint is logged as "not applied" in the trace, so a reviewer sees it instead
//! of the plan ignoring it silently. It stays out of the fact pack and the client text.
//!
//! Imports: `crate::facts::CaseFacts` (pairs and request), `crate::llm` (the call),
//! `ca_spec` (the spec it changes).
//! Exports: `SYSTEM`, `extract`.

use crate::facts::CaseFacts;
use crate::llm::{Llm, ModelCall, json_object};
use ca_spec::{CaseSpec, Fact, SharedCap};
use serde::Deserialize;

/// System prompt of the extraction step.
pub const SYSTEM: &str = include_str!("../prompts/extract.md");

/// One classified sentence, as the model returns it.
#[derive(Debug, Deserialize)]
struct Item {
    index: usize,
    kind: String,
    #[serde(default)]
    quote: String,
    #[serde(default)]
    ads: Vec<String>,
    #[serde(default)]
    amount_usd: Option<f64>,
    #[serde(default)]
    count: Option<i64>,
    #[serde(default)]
    summary: String,
}

/// The model's reply.
#[derive(Debug, Deserialize)]
struct Reply {
    #[serde(default)]
    sentences: Vec<Item>,
}

/// Classifies the leftover sentences and applies the constraints that check out.
///
/// # Arguments
/// * `f` - the case facts before the cascade (pairs, request, parsed spec).
/// * `spec` - the spec to extend.
/// * `llm` - the LLM client.
///
/// # Returns
/// The model calls and one log line per applied, flagged or rejected item.
pub async fn extract(f: &CaseFacts, spec: &mut CaseSpec, llm: &Llm) -> (Vec<ModelCall>, Vec<String>) {
    let sentences = spec.leftovers.clone();
    if sentences.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let q = &f.bundle.request;
    let fields = format!(
        "budget_usd: {}\nobjective: {:?}\nsuccess_event: {}\nsecondary: {} {} {}%",
        q.budget_usd,
        q.objective,
        q.success_event,
        q.secondary_metric,
        q.secondary_operator.as_str(),
        q.secondary_limit_pct
    );
    let parsed = serde_json::json!({
        "mode": spec.mode, "min_outcomes": spec.min_outcomes, "shared_caps": spec.shared_caps,
        "market_limit_pct": spec.market_limit_pct, "booking_options": spec.booking_options.len(),
        "exclusions": spec.exclusions.iter().map(|e| (&e.ad_id, &e.scope_id)).collect::<Vec<_>>(),
        "requirements": spec.requirements.iter().map(|r| &r.text).collect::<Vec<_>>(),
        "test_pricing": spec.test_pricing.is_some(), "cohort_bounds": spec.cohort_bounds.len(),
    });
    let ads: Vec<String> = f
        .pairs
        .iter()
        .map(|p| format!("{} in {} ({})", p.ad_id, p.scope_id, f.region(&p.scope_id)))
        .collect();
    let numbered: Vec<String> = sentences
        .iter()
        .enumerate()
        .map(|(i, s)| format!("[{i}] {s}"))
        .collect();
    let user = format!(
        "QUESTION:\n{}\n\nREQUEST FIELDS:\n{fields}\n\nPARSED CONSTRAINTS:\n{parsed}\n\nADS:\n{}\n\nSENTENCES:\n{}\n\nReturn the JSON object now.",
        q.question,
        ads.join("\n"),
        numbered.join("\n")
    );
    let mut log = Vec::new();
    let (text, call) = match llm.complete("extract", SYSTEM, &user).await {
        Ok(x) => x,
        Err(e) => return (Vec::new(), vec![format!("extraction failed: {e}")]),
    };
    let Some(reply) = json_object(&text).and_then(|j| serde_json::from_str::<Reply>(j).ok()) else {
        return (vec![call], vec!["extraction reply unreadable".into()]);
    };
    for it in reply.sentences {
        let Some(sentence) = sentences.get(it.index) else {
            continue;
        };
        let quoted = !it.quote.trim().is_empty() && sentence.contains(it.quote.trim());
        match it.kind.as_str() {
            "min_outcomes" => match it.count.filter(|n| *n > 0) {
                Some(n) if quoted && states(&it.quote, n as f64) && spec.min_outcomes.is_none() => {
                    spec.min_outcomes = Some(n);
                    spec.facts.push(fact("min_outcomes", sentence));
                    log.push(format!("llm extraction: at least {n} outcomes ({})", it.quote));
                }
                _ => log.push(format!("extraction of min_outcomes rejected: {}", it.quote)),
            },
            "spend_cap" => {
                let known =
                    !it.ads.is_empty() && it.ads.iter().all(|a| f.pairs.iter().any(|p| p.ad_id == *a));
                match it.amount_usd.filter(|v| *v > 0.0) {
                    Some(v) if quoted && known && states(&it.quote, v) => {
                        let mut ads = it.ads.clone();
                        ads.sort();
                        ads.dedup();
                        if spec.shared_caps.iter().any(|c| c.ads == ads) {
                            log.push(format!("extraction of spend cap covered: {}", it.quote));
                        } else {
                            log.push(format!(
                                "llm extraction: {} capped at ${v} ({})",
                                ads.join(", "),
                                it.quote
                            ));
                            spec.shared_caps.push(SharedCap {
                                ads,
                                amount_usd: v,
                                effective_on: q.as_of.clone(),
                            });
                            spec.facts.push(fact("shared_cap", sentence));
                        }
                    }
                    _ => log.push(format!("extraction of spend cap rejected: {}", it.quote)),
                }
            }
            "other_constraint" if quoted => {
                let summary = it.summary.trim();
                log.push(format!(
                    "llm extraction: not applied: {summary} ({})",
                    it.quote.trim()
                ));
            }
            _ => {}
        }
    }
    (vec![call], log)
}

/// Builds an LLM-tier fact.
fn fact(kind: &str, text: &str) -> Fact {
    Fact {
        kind: kind.to_owned(),
        text: text.to_owned(),
        tier: "llm".to_owned(),
    }
}

/// Tells whether a quote states a number, written with or without thousands separators.
///
/// # Arguments
/// * `quote` - the quoted words.
/// * `v` - the number.
///
/// # Returns
/// True when the digits (or, for one to ten, the word) appear in the quote.
fn states(quote: &str, v: f64) -> bool {
    let plain = quote.replace(',', "");
    let digits = if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    };
    let words = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    let word = (v.fract() == 0.0 && (1.0..=10.0).contains(&v)).then(|| words[v as usize - 1]);
    regex::Regex::new(&format!(
        r"(?:^|[^\d.]){}(?:[^\d.]|\.\D|\.$|$)",
        regex::escape(&digits)
    ))
    .is_ok_and(|re| re.is_match(&plain))
        || word.is_some_and(|w| {
            plain
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .any(|t| t == w)
        })
}

#[cfg(test)]
mod tests {
    use super::states;

    #[test]
    fn a_number_must_be_stated_in_the_quote() {
        assert!(states("Keep the two Boston ads under $1,200 together.", 1200.0));
        assert!(states("Buy at least five demos.", 5.0));
        assert!(states("Buy at least 12 demos.", 12.0));
        assert!(!states("Buy at least 120 demos.", 12.0));
        assert!(!states("The rate is 12.5%.", 12.0));
    }
}

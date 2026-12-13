//! The constraint cascade: rules first, then the decision model, then the LLM.
//!
//! Creative requirements (from the question or a signed limit note) are checked against the media
//! facts of each ad. The decision model (Laya) answers a two-sided choice per ad; an answer below
//! the confidence threshold goes to the LLM. The LLM may also propose exclusions for sentences
//! the rules left over, but each proposal must quote the request or a limit note word for word
//! and name a known ad.

use crate::facts::CaseFacts;
use crate::llm::{Llm, ModelCall, json_object};
use crate::recordings::FileDecisionCache;
use ca_decide::{Answer, DecisionClient, Question};
use ca_spec::{CaseSpec, Exclusion, Fact};
use serde::Deserialize;
use std::collections::BTreeMap;

/// Laya answers below this confidence go to the LLM.
pub const THRESHOLD: f64 = 0.85;

/// System prompt of the constraint reviewer.
pub const SYSTEM: &str = include_str!("../prompts/constraints.md");

/// Media and copy facts of one ad, as plain text for a classifier.
pub fn ad_text(f: &CaseFacts, ad_id: &str) -> String {
    let b = &f.bundle;
    let Some(a) = b.ad(ad_id) else {
        return String::new();
    };
    let media = a
        .media_path
        .as_deref()
        .and_then(|m| b.media.iter().find(|x| x.media_path == m));
    let mut s = format!(
        "Ad {ad_id}. Copy: {}. CTA: {}.",
        a.ad_copy.as_deref().unwrap_or("none"),
        a.cta.as_deref().unwrap_or("none")
    );
    if let Some(m) = media {
        s.push_str(&format!(
            " Media {} ({}): {}",
            m.media_path,
            m.kind,
            m.summary.as_deref().unwrap_or("")
        ));
        if let Some(fx) = &m.facts {
            let t = fx.to_string();
            s.push_str(&format!(" Facts: {}", t.chars().take(1500).collect::<String>()));
        }
    }
    let frames: Vec<String> = a
        .media_path
        .as_deref()
        .map(|m| {
            b.frames
                .iter()
                .filter(|x| x.media_path == m)
                .filter_map(|x| x.summary.as_ref().map(|s| format!("[{} ms] {s}", x.t_ms)))
                .collect()
        })
        .unwrap_or_default();
    if !frames.is_empty() {
        s.push_str(&format!(" Frames: {}", frames.join(" ")));
    }
    for v in b.segments.iter().filter(|v| v.visible) {
        if let Some(d) = b
            .deliveries
            .iter()
            .find(|d| d.delivery_id == v.row.delivery_id && d.ad_id == ad_id)
        {
            s.push_str(&format!(
                " Delivery {} played {}-{} ms.",
                d.delivery_id, v.row.segment_start_ms, v.row.segment_end_ms
            ));
        }
    }
    s
}

#[derive(Debug, Deserialize)]
struct Review {
    #[serde(default)]
    checks: Vec<CheckReply>,
    #[serde(default)]
    exclusions: Vec<Proposal>,
}

#[derive(Debug, Deserialize)]
struct CheckReply {
    ad_id: String,
    requirement: usize,
    meets: Option<bool>,
    #[serde(default)]
    evidence: String,
}

#[derive(Debug, Deserialize)]
struct Proposal {
    ad_id: String,
    #[serde(default)]
    scope_id: Option<String>,
    /// Must be `true`: the quoted words forbid funding this pair. Other entries are ignored.
    #[serde(default)]
    forbids: bool,
    quote: String,
    reason: String,
}

/// What the cascade decided, for the trace.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct CascadeLog {
    /// One line per decision: tier, ad, requirement, verdict.
    pub decisions: Vec<String>,
    /// Proposals rejected by validation.
    pub rejected: Vec<String>,
}

/// Runs the cascade and adds exclusions to the spec.
///
/// # Returns
/// The model calls made and the decision log.
pub async fn resolve(
    f: &CaseFacts,
    spec: &mut CaseSpec,
    laya: Option<&DecisionClient<FileDecisionCache>>,
    llm: Option<&Llm>,
) -> (Vec<ModelCall>, CascadeLog) {
    let mut calls = Vec::new();
    let mut log = CascadeLog::default();
    // Candidate ads: those with a pair that could be funded.
    let ads: Vec<String> = {
        let mut v: Vec<String> = f.pairs.iter().map(|p| p.ad_id.clone()).collect();
        v.dedup();
        v
    };
    let mut open: Vec<(String, usize)> = Vec::new();
    for (ri, r) in spec.requirements.iter().enumerate() {
        for ad in ads.iter().filter(|a| r.ads.is_empty() || r.ads.contains(a)) {
            open.push((ad.clone(), ri));
        }
    }
    let mut verdicts: BTreeMap<(String, usize), (bool, String, String)> = BTreeMap::new();
    if let Some(client) = laya
        && !open.is_empty()
    {
        for (ad, ri) in &open {
            let r = &spec.requirements[*ri];
            let state = format!("Requirement: {}\n\n{}", r.text, ad_text(f, ad));
            let mut qs = BTreeMap::new();
            let criteria: BTreeMap<String, String> = [
                (
                    "meets".to_owned(),
                    "The ad as described satisfies the requirement.".to_owned(),
                ),
                (
                    "fails".to_owned(),
                    "The ad as described breaks or lacks what the requirement asks for.".to_owned(),
                ),
            ]
            .into();
            qs.insert(
                "req".to_owned(),
                Question::Choice {
                    instructions: "Does this ad meet the placement requirement?".into(),
                    criteria,
                },
            );
            match client.decide(&state, &qs).await {
                Ok(resp) => {
                    calls.push(ModelCall {
                        provider: client.provider().into(),
                        model: client.model().into(),
                        purpose: "requirement_check".into(),
                        request_hash: String::new(),
                        input_tokens: resp.usage.as_ref().map_or(0, |u| u.input_tokens),
                        output_tokens: 0,
                        cached: false,
                        ms: 0,
                    });
                    if let Some(a @ Answer::Choice { choice, .. }) = resp.answers.get("req")
                        && a.confidence() >= THRESHOLD
                    {
                        verdicts.insert(
                            (ad.clone(), *ri),
                            (
                                choice == "meets",
                                "decision_model".into(),
                                format!("confidence {:.2}", a.confidence()),
                            ),
                        );
                    }
                }
                Err(e) => log.rejected.push(format!("decision model: {e}")),
            }
        }
    }
    let unresolved: Vec<&(String, usize)> = open.iter().filter(|k| !verdicts.contains_key(k)).collect();
    let leftovers: Vec<&String> = spec
        .leftovers
        .iter()
        .filter(|s| {
            let l = s.to_ascii_lowercase();
            [
                "must",
                "only",
                "require",
                "exclude",
                "cannot",
                "can't",
                "not ",
                "at least",
                "at most",
                "cap",
                "limit",
                "no longer",
                "paused",
                "removed",
            ]
            .iter()
            .any(|k| l.contains(k))
        })
        .collect();
    if let Some(llm) = llm
        && (!unresolved.is_empty() || !leftovers.is_empty())
    {
        let reqs: Vec<String> = spec
            .requirements
            .iter()
            .enumerate()
            .map(|(i, r)| format!("[{i}] ({}) {}", r.source, r.text))
            .collect();
        let ad_facts: Vec<String> = ads.iter().map(|a| ad_text(f, a)).collect();
        let pairs: Vec<String> = f
            .pairs
            .iter()
            .map(|p| format!("{} in {} ({})", p.ad_id, p.scope_id, f.region(&p.scope_id)))
            .collect();
        let checks: Vec<String> = unresolved
            .iter()
            .map(|(a, i)| format!("{a} against requirement [{i}]"))
            .collect();
        let user = format!(
            "QUESTION:\n{}\n\nREQUIREMENTS:\n{}\n\nCHECKS TO MAKE:\n{}\n\nUNBOUND SENTENCES:\n{}\n\nPAIRS:\n{}\n\nADS:\n{}\n\nReturn the JSON object now.",
            f.bundle.request.question,
            reqs.join("\n"),
            checks.join("\n"),
            leftovers
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            pairs.join("\n"),
            ad_facts.join("\n\n")
        );
        match llm.complete("constraints", SYSTEM, &user).await {
            Ok((text, call)) => {
                calls.push(call);
                match json_object(&text).and_then(|j| serde_json::from_str::<Review>(j).ok()) {
                    Some(rv) => {
                        for c in rv.checks {
                            if unresolved
                                .iter()
                                .any(|(a, i)| *a == c.ad_id && *i == c.requirement)
                                && let Some(m) = c.meets
                            {
                                verdicts.insert((c.ad_id, c.requirement), (m, "llm".into(), c.evidence));
                            }
                        }
                        let sources: Vec<String> = std::iter::once(f.bundle.request.question.clone())
                            .chain(
                                f.bundle
                                    .limits
                                    .iter()
                                    .filter(|v| v.visible)
                                    .filter_map(|v| v.row.reason.clone()),
                            )
                            .collect();
                        for p in rv.exclusions.into_iter().filter(|p| p.forbids) {
                            let quoted =
                                p.quote.len() >= 12 && sources.iter().any(|s| s.contains(p.quote.trim()));
                            let known = f.pairs.iter().any(|x| {
                                x.ad_id == p.ad_id && p.scope_id.as_ref().is_none_or(|s| *s == x.scope_id)
                            });
                            if quoted && known {
                                log.decisions.push(format!(
                                    "llm exclusion {} {:?}: {}",
                                    p.ad_id, p.scope_id, p.reason
                                ));
                                spec.exclusions.push(Exclusion {
                                    ad_id: p.ad_id,
                                    scope_id: p.scope_id,
                                    reason: p.reason,
                                    source: p.quote.clone(),
                                });
                                spec.facts.push(Fact {
                                    kind: "exclusion".into(),
                                    text: p.quote,
                                    tier: "llm".into(),
                                });
                            } else {
                                log.rejected.push(format!(
                                    "exclusion of {} rejected (quote found: {quoted}, pair known: {known})",
                                    p.ad_id
                                ));
                            }
                        }
                    }
                    None => log
                        .rejected
                        .push("constraint reply is not the JSON object".into()),
                }
            }
            Err(e) => log.rejected.push(e.to_string()),
        }
    }
    for ((ad, ri), (meets, tier, why)) in verdicts {
        let r = &spec.requirements[ri];
        log.decisions.push(format!(
            "{tier}: {ad} {} requirement [{ri}] ({why})",
            if meets { "meets" } else { "fails" }
        ));
        if !meets {
            let reason = format!(
                "does not meet the creative requirement: {}",
                r.text.chars().take(160).collect::<String>()
            );
            spec.exclusions.push(Exclusion {
                ad_id: ad.clone(),
                scope_id: r.scope_id.clone(),
                reason,
                source: r.source.clone(),
            });
            spec.facts.push(Fact {
                kind: "requirement_fail".into(),
                text: format!("{ad}: {why}"),
                tier,
            });
        }
    }
    (calls, log)
}

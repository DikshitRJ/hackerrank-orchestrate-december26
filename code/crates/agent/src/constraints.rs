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

/// A word that restricts what may be funded: a negation, "only", "except" and the like, or a count of one.
static RESTRICTS: std::sync::LazyLock<Option<regex::Regex>> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"(?i)\b(?:not|no|never|only|except|excluding|without|instead|rather|avoid|exclude|don't|cannot|can't|one)\b").ok()
});

/// Tells whether a quoted sentence restricts funding, so that it can ground an exclusion.
///
/// The LLM reviewer has marked plain instructions and thresholds as exclusions: "First book the
/// current Copilot ad ...", "The audited rate must be at least 82%." and "Stripe must commit
/// today's budget ...". A sentence with no restricting word cannot forbid a pair.
///
/// # Arguments
/// * `quote` - the sentence an exclusion quotes.
///
/// # Returns
/// True when the sentence has a restricting word.
fn restricts(quote: &str) -> bool {
    RESTRICTS.as_ref().is_some_and(|r| r.is_match(quote)) && !count_rule(quote)
}

/// A count of one with no negation: "can reserve only one", "must reserve one workspace
/// creative". The sentence limits how many pairs get money, not which, and the engine's modes
/// hold that limit.
static COUNT_ONE: std::sync::LazyLock<Option<regex::Regex>> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)\b(?:one|a single)\b").ok());
/// Words that make a sentence forbid something whatever its counts.
static NEGATES: std::sync::LazyLock<Option<regex::Regex>> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"(?i)\b(?:not|no|never|except|excluding|without|avoid|exclude|don't|cannot|can't)\b")
        .ok()
});

/// Tells whether a quote only limits a count to one, so that it forbids no particular pair.
///
/// The LLM reviewer read "Seattle has two fixed Starbucks pickup bookings and can reserve only
/// one." as excluding both bookings, and case_477 then funded nothing.
///
/// # Arguments
/// * `quote` - the sentence an exclusion quotes.
///
/// # Returns
/// True when the quote names a count of one and has no negating word.
fn count_rule(quote: &str) -> bool {
    COUNT_ONE.as_ref().is_some_and(|r| r.is_match(quote))
        && !NEGATES.as_ref().is_some_and(|r| r.is_match(quote))
}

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
                .filter_map(|x| {
                    let text = crate::facts::frame_text(x);
                    let shown = if text.is_empty() {
                        String::new()
                    } else {
                        format!(" On screen: {}.", text.join("; "))
                    };
                    x.summary.as_ref().map(|s| format!("[{} ms] {s}{shown}", x.t_ms))
                })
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
                        cached: resp.cached,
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
                            let restricting = restricts(p.quote.trim());
                            if quoted && known && restricting {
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
                                    "exclusion of {} rejected (quote found: {quoted}, pair known: {known}, restricting word: {restricting})",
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
    if let Some(client) = laya {
        closest_ad(f, spec, client, &open, &mut verdicts, &mut calls, &mut log).await;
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

/// Settles each requirement so that only ads shown to meet it stay fundable.
///
/// The request asks which existing ad passes the placement review. When one ad meets the
/// requirement, every ad left unresolved fails it, because the review approves only shown
/// matches. When no ad meets it, one comparative choice question names each ad and a "none"
/// option. An ad that tops "none" and holds the threshold share of the ad probability meets
/// the requirement, and the unresolved ads fail it. With fewer than two candidates nothing
/// changes. The verdict loop in `resolve` logs every verdict this adds.
///
/// # Arguments
/// * `f` - the case facts, for the ad descriptions.
/// * `spec` - the case spec, for the requirement texts.
/// * `client` - the decision client.
/// * `open` - the (ad, requirement) checks of the case.
/// * `verdicts` - the verdicts so far; this adds the winner and the unresolved fails.
/// * `calls` - receives the model call.
/// * `log` - receives a comparison that settles nothing, or the error.
async fn closest_ad(
    f: &CaseFacts,
    spec: &CaseSpec,
    client: &DecisionClient<FileDecisionCache>,
    open: &[(String, usize)],
    verdicts: &mut BTreeMap<(String, usize), (bool, String, String)>,
    calls: &mut Vec<ModelCall>,
    log: &mut CascadeLog,
) {
    for (ri, r) in spec.requirements.iter().enumerate() {
        let ads: Vec<&String> = open
            .iter()
            .filter(|(_, i)| *i == ri)
            .map(|(a, _)| a)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        if ads.len() < 2 {
            continue;
        }
        let fail_unresolved = |v: &mut BTreeMap<(String, usize), (bool, String, String)>| {
            for a in &ads {
                v.entry(((*a).clone(), ri)).or_insert((
                    false,
                    "rule".into(),
                    "not shown to meet it while another ad does".into(),
                ));
            }
        };
        if ads
            .iter()
            .any(|a| verdicts.get(&((*a).clone(), ri)).is_some_and(|v| v.0))
        {
            fail_unresolved(verdicts);
            continue;
        }
        let texts: BTreeMap<String, String> = ads.iter().map(|a| ((*a).clone(), ad_text(f, a))).collect();
        let mut picks: Vec<(String, Option<f64>)> = Vec::new();
        for (k, (instructions, none, state)) in PHRASINGS.iter().enumerate() {
            // A clear first answer settles it; a close call asks the other phrasings too.
            if k == 1
                && picks
                    .first()
                    .is_none_or(|(_, s)| s.is_some_and(|v| v >= THRESHOLD))
            {
                break;
            }
            let mut criteria = texts.clone();
            criteria.insert("none".into(), (*none).into());
            let mut qs = BTreeMap::new();
            qs.insert(
                "closest".to_owned(),
                Question::Choice {
                    instructions: (*instructions).into(),
                    criteria,
                },
            );
            match client.decide(&format!("{state}{}", r.text), &qs).await {
                Ok(resp) => {
                    calls.push(ModelCall {
                        provider: client.provider().into(),
                        model: client.model().into(),
                        purpose: "requirement_compare".into(),
                        request_hash: String::new(),
                        input_tokens: resp.usage.as_ref().map_or(0, |u| u.input_tokens),
                        output_tokens: 0,
                        cached: resp.cached,
                        ms: 0,
                    });
                    if let Some(Answer::Choice {
                        choice,
                        probabilities,
                        ..
                    }) = resp.answers.get("closest")
                    {
                        picks.push((choice.clone(), winner_share(choice, probabilities, &ads)));
                    }
                }
                Err(e) => {
                    log.rejected.push(format!("decision model: {e}"));
                    break;
                }
            }
        }
        let Some((first, first_share)) = picks.first().cloned() else {
            continue;
        };
        // The winner must top "none" and hold the threshold share of the probability given to
        // ads, or win every phrasing of a close call with more than half of it.
        let settled = match first_share.filter(|v| *v >= THRESHOLD) {
            Some(share) => Some((
                first.clone(),
                format!("closest match of {} ads, share {share:.2}", ads.len()),
            )),
            None => consensus(&picks).map(|(ad, mean)| {
                (
                    ad,
                    format!(
                        "closest match of {} ads in all {} phrasings, mean share {mean:.2}",
                        ads.len(),
                        picks.len()
                    ),
                )
            }),
        };
        match settled {
            Some((ad, why)) => {
                verdicts.insert((ad, ri), (true, "decision_model".into(), why));
                fail_unresolved(verdicts);
            }
            None => log.decisions.push(format!(
                "decision_model: closest to requirement [{ri}] is {first} (share {:.2}; phrasings {}); verdicts kept",
                first_share.unwrap_or(0.0),
                picks
                    .iter()
                    .map(|(c, s)| format!("{c} {:.2}", s.unwrap_or(0.0)))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }
}

/// Phrasings of the comparison question: instructions, the "none" option and the state prefix.
/// The first is the original question, so its recorded answers stay valid.
const PHRASINGS: [(&str, &str, &str); 3] = [
    (
        "Which ad's copy and creative match the placement requirement best?",
        "No ad carries the required wording or theme at all.",
        "Requirement: ",
    ),
    (
        "Which ad's copy and creative does this placement requirement describe most closely?",
        "The requirement describes none of these ads.",
        "Placement requirement: ",
    ),
    (
        "A placement reviewer must approve exactly the ad that this requirement asks for. Which ad is it?",
        "The reviewer would approve none of these ads.",
        "The shipped creative must use: ",
    ),
];

/// Settles a close comparison by self-consistency: every phrasing names the same ad, and each
/// gives it more than half of the ad probability.
///
/// # Arguments
/// * `picks` - per phrasing, the chosen option and its share of the ad probability (`None` when
///   "none" won).
///
/// # Returns
/// The ad and its mean share, or `None` without at least three agreeing picks.
fn consensus(picks: &[(String, Option<f64>)]) -> Option<(String, f64)> {
    let (first, _) = picks.first()?;
    if picks.len() < PHRASINGS.len()
        || picks
            .iter()
            .any(|(c, s)| c != first || s.is_none_or(|v| v <= 0.5))
    {
        return None;
    }
    let mean = picks.iter().filter_map(|(_, s)| *s).sum::<f64>() / picks.len() as f64;
    Some((first.clone(), mean))
}
/// The share of the ad probability that the chosen ad holds, or `None` when "none" won.
///
/// # Arguments
/// * `choice` - the chosen option.
/// * `probabilities` - probability per option, "none" included.
/// * `ads` - the candidate ads.
///
/// # Returns
/// The chosen ad's probability divided by the summed probability of all candidate ads.
fn winner_share(choice: &str, probabilities: &BTreeMap<String, f64>, ads: &[&String]) -> Option<f64> {
    if choice == "none" {
        return None;
    }
    let mass: f64 = ads.iter().filter_map(|a| probabilities.get(*a)).sum();
    Some(probabilities.get(choice).copied().unwrap_or(0.0) / mass.max(f64::EPSILON))
}

#[cfg(test)]
mod closest_tests {
    use super::{consensus, winner_share};

    #[test]
    fn a_close_call_settles_only_when_every_phrasing_agrees() {
        let pick = |c: &str, s: f64| (c.to_owned(), Some(s));
        let agree = [pick("ad_131", 0.65), pick("ad_131", 0.7), pick("ad_131", 0.8)];
        assert_eq!(consensus(&agree).map(|(a, _)| a), Some("ad_131".to_owned()));
        assert!(consensus(&[pick("ad_131", 0.65), pick("ad_132", 0.7), pick("ad_131", 0.8)]).is_none());
        assert!(consensus(&[pick("ad_131", 0.65), pick("ad_131", 0.5), pick("ad_131", 0.8)]).is_none());
        assert!(
            consensus(&[
                pick("ad_131", 0.65),
                ("none".to_owned(), None),
                pick("ad_131", 0.8)
            ])
            .is_none()
        );
        assert!(consensus(&agree[..2]).is_none());
    }
    use std::collections::BTreeMap;

    fn probs(p: &[(&str, f64)]) -> BTreeMap<String, f64> {
        p.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
    }

    #[test]
    fn a_clear_ad_wins_even_when_none_takes_weight() {
        let (a, b) = ("ad_71".to_owned(), "ad_72".to_owned());
        let p = probs(&[("ad_71", 0.68), ("ad_72", 0.02), ("none", 0.30)]);
        let share = winner_share("ad_71", &p, &[&a, &b]).unwrap_or(0.0);
        assert!(share >= super::THRESHOLD, "{share}");
    }

    #[test]
    fn a_close_call_and_none_settle_nothing() {
        let (a, b) = ("ad_131".to_owned(), "ad_132".to_owned());
        let p = probs(&[("ad_131", 0.57), ("ad_132", 0.31), ("none", 0.12)]);
        assert!(winner_share("ad_131", &p, &[&a, &b]).unwrap_or(1.0) < super::THRESHOLD);
        assert_eq!(winner_share("none", &p, &[&a, &b]), None);
    }
}

#[cfg(test)]
mod restriction_tests {
    use super::restricts;

    #[test]
    fn only_a_restricting_sentence_grounds_an_exclusion() {
        assert!(!restricts(
            "First book the current Copilot ad with mature results up to the Northeast rollout cap."
        ));
        assert!(!restricts("The audited rate must be at least 82%."));
        assert!(!restricts(
            "Stripe must commit today’s budget for the US Eastern Payment Link rollout."
        ));
        assert!(restricts("Do not book the video ad in Boston."));
        assert!(!restricts(
            "The Northeast Lovable account must reserve one workspace creative."
        ));
        assert!(!restricts(
            "Seattle has two fixed Starbucks pickup bookings and can reserve only one."
        ));
        assert!(restricts("Only the London ad may run this week."));
        assert!(restricts("Do not book more than one Boston ad."));
    }
}

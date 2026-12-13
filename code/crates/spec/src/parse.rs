//! Rule parsers: turn request sentences and limit notes into [`CaseSpec`] fields.
//!
//! Each rule matches one recurring phrasing of the scored requests. A sentence that no rule and no
//! known instruction phrasing consumes goes to [`CaseSpec::leftovers`] for the decision model or
//! the LLM.

use crate::{
    BookingLeg, BookingOption, CaseSpec, CohortBound, Fact, Mode, Requirement, SharedCap, TestPricing,
};
use ca_data::bundle::CaseBundle;
use regex::Regex;
use std::sync::LazyLock;

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new($pat).unwrap_or_else(|_| Regex::new("$^").unwrap_or_else(|_| unreachable!()))
        });
    };
}

re!(
    MIN_OUTCOMES,
    r"Require at least (\d+) confirmed outcomes before funding"
);
re!(
    SHARED_ADS,
    r"[Tt]he shared cap covers (ad_\d+) and (ad_\d+) together"
);
re!(
    SHARED_CAP,
    r"[Tt]he shared cap published and effective on (\d{4}-\d\d-\d\d) (?:was|is) \$([\d,.]+)"
);
re!(ONE_BLOCK, r"Book at most one complete block|No partial blocks");
re!(ALTERNATIVE, r"full-budget alternatives");
re!(
    OPTION_SOLO,
    r"^([^:]+): spend \$([\d.]+) on (ad_\d+) in (.+?) for (\d+) qualifying \w+ from (\d+) installs with (\d+) expected \w+?s?\.$"
);
re!(
    OPTION_BUNDLE,
    r"^([^:]+): spend \$([\d.]+) on (.+?) (ad_\d+) for (\d+) qualifying \w+ and \$([\d.]+) on (.+?) (ad_\d+) for (\d+)\.$"
);
re!(
    BUNDLE_PROJECTS,
    r"^The bundle projects (\d+) \w+? from (\d+) (.+?) installs and (\d+) from (\d+) (.+?) installs\.$"
);
re!(
    OPTION_RULES,
    r"fixed booking options|Buy each option at most once|The bundle overlaps both standalone buys|cannot be prorated|combined projected \w+ and install counts|account-wide \d+% rate for rollout approval|State the planned counts and which option|Use the SQLite scope and current ad caps|rollout to maximize expected"
);
re!(
    MARKET_LIMIT,
    r"There is also a ([\d.]+)% \w+ cap in every funded market"
);
re!(
    SIGNED_UNIT,
    r"signed contribution terms published and effective on (\d{4}-\d\d-\d\d) are \$([\d.]+) per qualifying unit for (ad_\d+) and \$([\d.]+) for (ad_\d+)"
);
re!(CONTRIBUTION, r"Contribution is \$([\d.]+) per qualifying order");
re!(
    PER_ARM,
    r"\$([\d.]+) of media (?:per|for each) arm(?: plus a one-time \$([\d.]+) setup fee)?"
);
re!(
    FLOOR_ARM,
    r"media floor is \$([\d.]+) for each arm(?: and the [a-z ]+ setup is \$([\d.]+) once)?"
);
re!(SLOT_DATE, r"test slot is ([A-Z][a-z]+ \d{1,2})");
re!(
    RECIPIENTS,
    r"Each arm must book (\d+) distinct eligible \w+, with (\d+) available per arm in total and (\d+) assigned per arm per day"
);
re!(REVIEW_DAYS, r"Allow (\w+) days? after delivery");
re!(
    RESULT_BY,
    r"(?:report by|the) ([A-Z][a-z]+ \d{1,2})(?: result deadline)?"
);
re!(
    COHORT,
    r"fixed (\d+)-[a-z]+ cohort: (\d+) have been adjudicated and (\w+) (?:is|are) unresolved"
);
re!(KNOWN_EVENTS, r"records (\w+) [a-z]+ among the (\d+) adjudicated");
re!(
    REQUIRES_CREATIVE,
    r"Placement approval requires the shipped creative to use (.+?)\.?$"
);
re!(
    ONLY_IF_ZERO,
    r"follow-up creative test for (ad_\d+) only if the current cohort has a settled count of zero"
);
re!(LIMIT_REQUIREMENT, r"(?:requires|must) ");

/// Sentence openings and phrasings that ask for narrative only; they need no constraint.
const NARRATIVE: &[&str] = &[
    "Which ",
    "Where ",
    "How ",
    "What ",
    "Why ",
    "Can ",
    "Should ",
    "Does ",
    "Do ",
    "Is ",
    "Would ",
    "Will ",
    "Explain",
    "Say ",
    "Report ",
    "Propose",
    "Give ",
    "Recommend",
    "Suggest",
    "Decide",
    "Specify",
    "State ",
    "Summarize",
    "Describe",
    "Compare",
    "Reconcile",
    "Check ",
    "Cite",
    "Keep the currently approved",
    "Count ",
    "Credit ",
    "Use the first paid",
    "A gift claim counts",
    "A workspace counts",
    "A first app order counts",
    "An Air Monarch IV order counts",
    "Account note: Use the available room",
    "Use the settled historical secondary",
    "Round the projected count down",
    "For each block",
    "For each, project",
    "Use the signed contribution per qualifying order",
    "Use at most one and leave",
    "The draft creative question",
    "The test is awaiting approval",
    "Use delivery_",
    "A past campaign report",
    "The latest performance deck",
    "The account team credits",
    "The client asks",
    "The client has $",
    "The client needs",
    "Calculate value using",
    "These amounts already reflect",
    "This request is to maximize",
    "Use the mature evidence",
    "Assess a separate test slot",
];

/// Reads a count written as a digit or a word from zero to ten.
fn word_num(s: &str) -> Option<i64> {
    let w = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    s.parse()
        .ok()
        .or_else(|| w.iter().position(|x| x.eq_ignore_ascii_case(s)).map(|i| i as i64))
}

/// A bundle market's projected secondary counts: (market, events, installs).
type MarketCounts = (String, Option<i64>, Option<i64>);

/// Reads an amount such as "1,200" or "1200.50", ignoring a sentence-ending period.
fn money(s: &str) -> Option<f64> {
    s.replace(',', "").trim_end_matches('.').parse().ok()
}

/// Converts "January 31" to an ISO date in the year of `as_of`.
pub fn month_day(text: &str, as_of: &str) -> Option<String> {
    let months = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let mut it = text.split_whitespace();
    let m = months
        .iter()
        .position(|x| it.next().is_some_and(|w| w.eq_ignore_ascii_case(x)))?
        + 1;
    let d: u32 = it.next()?.parse().ok()?;
    let year = as_of.get(0..4)?;
    Some(format!("{year}-{m:02}-{d:02}"))
}

/// Splits text into sentences at `.`, `?` or `!` followed by a space.
pub fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        cur.push(*c);
        let end = matches!(c, '.' | '?' | '!') && chars.get(i + 1).is_none_or(|n| n.is_whitespace());
        if end {
            let s = cur.trim().to_owned();
            if !s.is_empty() {
                out.push(s);
            }
            cur.clear();
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_owned());
    }
    out
}

/// Records one parsed fact on the spec, from the rules tier.
fn fact(spec: &mut CaseSpec, kind: &str, text: &str) {
    spec.facts.push(Fact {
        kind: kind.to_owned(),
        text: text.to_owned(),
        tier: "rules".to_owned(),
    });
}

/// Builds the rule-based [`CaseSpec`] of one case.
///
/// # Arguments
/// * `b` - the case bundle (question, limits in force, secondary reports).
///
/// # Returns
/// The spec with every fact the rules found and the sentences they left over.
pub fn parse(b: &CaseBundle) -> CaseSpec {
    let req = &b.request;
    let mut spec = CaseSpec::default();
    let mut shared_ads: Option<Vec<String>> = None;
    let mut caps: Vec<(String, f64)> = Vec::new();
    let mut pricing = TestPricing {
        source: "question".into(),
        ..TestPricing::default()
    };
    let mut priced = false;
    let mut cohort: Option<(i64, i64, i64)> = None;
    let mut known: Option<i64> = None;
    let mut bundle_counts: Option<[MarketCounts; 2]> = None;
    for s in sentences(&req.question) {
        let mut used = false;
        if let Some(c) = MIN_OUTCOMES.captures(&s) {
            spec.min_outcomes = c[1].parse().ok();
            fact(&mut spec, "min_outcomes", &s);
            used = true;
        }
        if let Some(c) = SHARED_ADS.captures(&s) {
            shared_ads = Some(vec![c[1].to_owned(), c[2].to_owned()]);
            fact(&mut spec, "shared_cap_ads", &s);
            used = true;
        }
        if let Some(c) = SHARED_CAP.captures(&s) {
            if let Some(a) = money(&c[2]) {
                caps.push((c[1].to_owned(), a));
            }
            fact(&mut spec, "shared_cap", &s);
            used = true;
        }
        if ONE_BLOCK.is_match(&s) {
            spec.mode = Mode::OneBlock;
            fact(&mut spec, "one_block", &s);
            used = true;
        }
        if let Some(c) = OPTION_SOLO.captures(&s) {
            spec.booking_options.push(BookingOption {
                name: c[1].trim().to_owned(),
                legs: vec![BookingLeg {
                    ad_id: c[3].to_owned(),
                    region: c[4].to_owned(),
                    amount_usd: money(&c[2]).unwrap_or(0.0),
                    outcomes: c[5].parse().unwrap_or(0),
                    installs: c[6].parse().ok(),
                    events: c[7].parse().ok(),
                }],
                bundle: false,
            });
            fact(&mut spec, "booking_option", &s);
            used = true;
        }
        if let Some(c) = OPTION_BUNDLE.captures(&s) {
            let leg = |usd: &str, region: &str, ad: &str, n: &str| BookingLeg {
                ad_id: ad.to_owned(),
                region: region.to_owned(),
                amount_usd: money(usd).unwrap_or(0.0),
                outcomes: n.parse().unwrap_or(0),
                installs: None,
                events: None,
            };
            spec.booking_options.push(BookingOption {
                name: c[1].trim().to_owned(),
                legs: vec![leg(&c[2], &c[3], &c[4], &c[5]), leg(&c[6], &c[7], &c[8], &c[9])],
                bundle: true,
            });
            fact(&mut spec, "booking_option", &s);
            used = true;
        }
        if let Some(c) = BUNDLE_PROJECTS.captures(&s) {
            bundle_counts = Some([
                (c[3].to_owned(), c[1].parse().ok(), c[2].parse().ok()),
                (c[6].to_owned(), c[4].parse().ok(), c[5].parse().ok()),
            ]);
            fact(&mut spec, "booking_option", &s);
            used = true;
        }
        if let Some(c) = MARKET_LIMIT.captures(&s) {
            spec.market_limit_pct = c[1].parse().ok();
            fact(&mut spec, "market_limit", &s);
            used = true;
        }
        if OPTION_RULES.is_match(&s) {
            fact(&mut spec, "booking_option_rule", &s);
            used = true;
        }
        if ALTERNATIVE.is_match(&s) {
            spec.mode = Mode::FullBudgetAlternative;
            spec.incentive_per_outcome = req.incentive_cost_usd;
            fact(&mut spec, "full_budget_alternative", &s);
            used = true;
        }
        if let Some(c) = SIGNED_UNIT.captures(&s) {
            if &c[1] <= req.as_of.as_str() {
                for (v, ad) in [(&c[2], &c[3]), (&c[4], &c[5])] {
                    if let Some(x) = money(v) {
                        spec.value_per_outcome.insert(ad.to_owned(), x);
                    }
                }
            }
            fact(&mut spec, "signed_unit_value", &s);
            used = true;
        }
        if let Some(c) = PER_ARM.captures(&s) {
            pricing.per_arm_usd = money(&c[1]);
            pricing.setup_fee_usd = c.get(2).and_then(|m| money(m.as_str()));
            priced = true;
            fact(&mut spec, "test_pricing", &s);
            used = true;
        }
        if s.contains("result deadline") || s.contains("report by") {
            if let Some(c) = RESULT_BY.captures(&s) {
                pricing.result_by = month_day(&c[1], &req.as_of);
            }
            fact(&mut spec, "test_deadline", &s);
        }
        if let Some(c) = COHORT.captures(&s) {
            if let (Some(d), Some(u)) = (c[1].parse().ok(), word_num(&c[3])) {
                cohort = Some((d, c[2].parse().unwrap_or(0), u));
            }
            fact(&mut spec, "cohort", &s);
            used = true;
        }
        if let Some(c) = KNOWN_EVENTS.captures(&s) {
            known = word_num(&c[1]);
            fact(&mut spec, "cohort_known_events", &s);
            used = true;
        }
        if let Some(c) = REQUIRES_CREATIVE.captures(&s) {
            spec.requirements.push(Requirement {
                ads: vec![],
                scope_id: None,
                text: c[1].to_owned(),
                source: "question".into(),
            });
            fact(&mut spec, "creative_requirement", &s);
            used = true;
        }
        if let Some(c) = ONLY_IF_ZERO.captures(&s) {
            spec.test_only_if_zero = Some(c[1].to_owned());
            fact(&mut spec, "test_only_if_zero", &s);
            used = true;
        }
        if !used && !NARRATIVE.iter().any(|p| s.starts_with(p)) {
            spec.leftovers.push(s);
        }
    }
    if let Some(ads) = shared_ads {
        for (effective_on, amount_usd) in caps {
            spec.shared_caps.push(SharedCap {
                ads: ads.clone(),
                amount_usd,
                effective_on,
            });
        }
    }
    // Cohort bound: applies to the pair whose secondary is pending with that denominator.
    if let Some((den, _, unresolved)) = cohort {
        let pending = b.secondaries.iter().find(|v| {
            v.visible
                && v.row.metric == req.secondary_metric
                && v.row.numerator.is_none()
                && v.row.denominator == Some(den)
        });
        if let Some(p) = pending
            && let Some(d) = b.deliveries.iter().find(|d| d.delivery_id == p.row.delivery_id)
        {
            spec.cohort_bounds.push(CohortBound {
                ad_id: d.ad_id.clone(),
                known_events: known.unwrap_or(0),
                unresolved,
                denominator: den,
            });
        }
    }
    // Limit notes in force.
    for v in b.limits.iter().filter(|v| v.visible) {
        let Some(reason) = v.row.reason.as_deref() else {
            continue;
        };
        let in_force =
            crate_limit_in_force(b, &v.row.scope_id, &v.row.ad_id).is_some_and(|l| l == v.row.limit_id);
        if !in_force {
            continue;
        }
        if let Some(c) = CONTRIBUTION.captures(reason)
            && let Some(x) = money(&c[1])
        {
            spec.value_per_outcome.insert(v.row.ad_id.clone(), x);
            fact(&mut spec, "signed_contribution", reason);
        }
        if let Some(c) = FLOOR_ARM.captures(reason) {
            pricing.per_arm_usd = money(&c[1]);
            pricing.setup_fee_usd = c.get(2).and_then(|m| money(m.as_str()));
            pricing.source = v.row.limit_id.clone();
            priced = true;
            if let Some(d) = SLOT_DATE.captures(reason) {
                pricing.slot_date = month_day(&d[1], &req.as_of);
            }
            if let Some(r) = RECIPIENTS.captures(reason) {
                pricing.recipients_per_arm = r[1].parse().ok();
                pricing.available_per_arm = r[2].parse().ok();
                pricing.per_day = r[3].parse().ok();
            }
            if let Some(r) = REVIEW_DAYS.captures(reason) {
                pricing.review_days = word_num(&r[1]);
            }
            fact(&mut spec, "test_pricing", reason);
        }
        if LIMIT_REQUIREMENT.is_match(reason) && !reason.starts_with("Next booking proposal") {
            spec.requirements.push(Requirement {
                ads: vec![v.row.ad_id.clone()],
                scope_id: Some(v.row.scope_id.clone()),
                text: reason.to_owned(),
                source: v.row.limit_id.clone(),
            });
            fact(&mut spec, "limit_requirement", reason);
        }
    }
    if priced {
        if pricing.result_by.is_none() && req.question.contains("result deadline") {
            pricing.result_by = RESULT_BY
                .captures(&req.question)
                .and_then(|c| month_day(&c[1], &req.as_of));
        }
        spec.test_pricing = Some(pricing);
    }
    // The bundle's projected secondary counts come in their own sentence; attach them by market.
    if let Some(counts) = bundle_counts {
        for o in spec.booking_options.iter_mut().filter(|o| o.bundle) {
            for leg in &mut o.legs {
                if let Some((_, events, installs)) = counts.iter().find(|(r, _, _)| *r == leg.region) {
                    leg.events = *events;
                    leg.installs = *installs;
                }
            }
        }
    }
    if spec.booking_options.len() >= 2 {
        spec.mode = Mode::FixedOptions;
    }
    spec
}

/// Limit ID in force for an (ad, scope) pair: latest visible by effective date, then publication.
fn crate_limit_in_force(b: &CaseBundle, scope_id: &str, ad_id: &str) -> Option<String> {
    b.limits
        .iter()
        .filter(|v| v.visible && v.row.scope_id == scope_id && v.row.ad_id == ad_id)
        .max_by(|x, y| {
            (&x.row.effective_on, &x.row.reported_on, &x.row.limit_id).cmp(&(
                &y.row.effective_on,
                &y.row.reported_on,
                &y.row.limit_id,
            ))
        })
        .map(|v| v.row.limit_id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_sentences_and_dates() {
        assert_eq!(sentences("Use $1.50 now. Then wait? Yes!").len(), 3);
        assert_eq!(
            month_day("January 31", "2026-01-27").as_deref(),
            Some("2026-01-31")
        );
        assert_eq!(word_num("two"), Some(2));
    }
}

//! Checks the Thompson-sampling budget recommendation.
//!
//! Imports: `ca_ops::bandit`. Functions: `trace`, `a_recommendation_stays_inside_the_budget`,
//! `a_much_better_ad_is_almost_surely_best`, `a_planned_test_is_left_unchanged`.

use ca_ops::bandit::{Options, recommend};
use serde_json::{Value, json};

/// A trace with three eligible pairs and one over its limit; the plan funds `ad_1`.
fn trace() -> Value {
    let pair = |ad: &str, outcomes: u32, meets: bool| {
        json!({"ad_id": ad, "scope_id": "scope_1", "spend_usd": 500.0, "outcomes": outcomes,
               "meets_limit": meets, "outcome_status": "confirmed"})
    };
    json!({
        "case_id": "case_1",
        "evidence": [pair("ad_1", 50, true), pair("ad_2", 45, true), pair("ad_3", 40, true),
                     pair("ad_4", 400, false)],
        "plan": {"allocations": [{"ad_id": "ad_1", "scope_id": "scope_1", "amount_usd": 101.0}]},
        "spec": {}, "test": null
    })
}

/// Spec scenario: the amounts add up to at most the budget, and a seed fixes the result.
#[test]
fn a_recommendation_stays_inside_the_budget() -> anyhow::Result<()> {
    let options = Options::default();
    let first = recommend(&trace(), 101.0, &options)?;
    let total: u64 = first.split.iter().map(|s| s.usd).sum();
    assert_eq!(total, 101);
    assert_eq!(first.arms.len(), 3, "a pair over its limit is not eligible");
    assert!(first.split.iter().all(|s| s.ad_id != "ad_4"));
    assert!(first.split.len() > 1, "part of the budget explores");
    assert_eq!(first, recommend(&trace(), 101.0, &options)?);
    let small: u64 = recommend(&trace(), 60.0, &options)?
        .split
        .iter()
        .map(|s| s.usd)
        .sum();
    assert!(small <= 60);
    Ok(())
}

/// An ad with far more outcomes per dollar gets P(best) near 1.
#[test]
fn a_much_better_ad_is_almost_surely_best() -> anyhow::Result<()> {
    let mut t = trace();
    t["evidence"][1]["outcomes"] = json!(500);
    let r = recommend(&t, 100.0, &Options::default())?;
    assert!(r.arms[1].p_best > 0.999, "{:?}", r.arms);
    Ok(())
}

/// A test has a fixed price, so the bandit does not cut it.
#[test]
fn a_planned_test_is_left_unchanged() -> anyhow::Result<()> {
    let mut t = trace();
    t["test"] = json!({"cost_usd": 101});
    let r = recommend(&t, 101.0, &Options::default())?;
    assert_eq!(r.split.len(), 1);
    assert_eq!(r.split[0].usd, 101);
    Ok(())
}

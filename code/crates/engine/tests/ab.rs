//! A/B analysis and rollout-then-test on sample and scored cases, with the rule-parsed spec.

#![allow(clippy::expect_used)] // Test fixtures: a missing case is a test failure.

use ca_data::bundle::CaseBundle;
use ca_data::load::{Dataset, load_files};
use ca_engine::ab::{assess_test, comparisons};
use ca_engine::evidence::resolve;
use ca_engine::solve::solve;
use ca_spec::parse::parse;
use std::path::PathBuf;

fn dataset() -> Dataset {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    load_files(&root.join("dataset"), &root.join("no-media-index")).expect("dataset loads")
}

fn bundle(ds: &Dataset, case: &str) -> CaseBundle {
    let r = ds
        .request(case)
        .or_else(|| ds.sample_requests.iter().find(|r| r.case_id == case))
        .expect("case");
    CaseBundle::build(ds, r)
}

#[test]
fn completed_comparison_reports_arm_figures_and_lift() {
    let ds = dataset();
    let b = bundle(&ds, "case_32");
    let spec = parse(&b);
    let c = comparisons(&b, &spec);
    let t = c
        .iter()
        .find(|c| c.comparison_id == "ab-test_32")
        .expect("comparison");
    assert!(t.randomized && t.equal_spend);
    let w = t
        .arms
        .iter()
        .find(|a| Some(&a.arm_id) == t.winner.as_ref())
        .expect("winner");
    assert_eq!(
        (w.evidence.ad_id.as_str(), w.evidence.outcomes),
        ("ad_102", Some(18))
    );
    assert_eq!(t.outcome_lift_pct, Some(50.0));
    assert!(t.changed.contains("cup composition and featured flavor"));
}

#[test]
fn rollout_then_test_reports_the_room_above_the_minimum() {
    let ds = dataset();
    let b = bundle(&ds, "case_636");
    let spec = parse(&b);
    let plan = solve(&b, &spec, &resolve(&b, &spec));
    assert_eq!(plan.unallocated_usd, 60.0);
    let a = assess_test(&spec, plan.unallocated_usd).expect("test priced");
    assert_eq!(
        (a.estimated_cost_usd, a.fits_budget, a.room_above_minimum_usd),
        (Some(50.0), Some(true), Some(10.0))
    );
}

#[test]
fn signed_slot_terms_give_cost_and_result_date() {
    let ds = dataset();
    let b = bundle(&ds, "case_50");
    let spec = parse(&b);
    let plan = solve(&b, &spec, &resolve(&b, &spec));
    let a = assess_test(&spec, plan.unallocated_usd).expect("test priced");
    assert_eq!(a.estimated_cost_usd, Some(50.0));
    assert_eq!((a.delivery_days, a.recipients_available), (Some(1), Some(true)));
    assert_eq!(a.result_date.as_deref(), Some("2026-01-31"));
}

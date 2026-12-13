//! Solver modes and evidence rules on scored cases, with hand-written specs (parsers come later).

#![allow(clippy::expect_used)] // Test fixtures: a missing case is a test failure.
use ca_data::bundle::CaseBundle;
use ca_data::load::{Dataset, load_files};
use ca_engine::evidence::resolve;
use ca_engine::solve::{Plan, solve};
use ca_spec::{CaseSpec, CohortBound, Mode, SharedCap};
use std::path::PathBuf;

fn dataset() -> Dataset {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    load_files(&root.join("dataset"), &root.join("no-media-index")).expect("dataset loads")
}

fn plan(ds: &Dataset, case: &str, spec: &CaseSpec) -> Plan {
    let b = CaseBundle::build(ds, ds.request(case).expect("case exists"));
    solve(&b, spec, &resolve(&b, spec))
}

fn allocs(p: &Plan) -> Vec<(&str, f64)> {
    p.allocations
        .iter()
        .map(|a| (a.ad_id.as_str(), a.amount_usd))
        .collect()
}

#[test]
fn shared_cap_in_force_limits_both_ads() {
    let ds = dataset();
    let cap = |amount_usd: f64, effective_on: &str| SharedCap {
        ads: vec!["ad_135".into(), "ad_136".into()],
        amount_usd,
        effective_on: effective_on.into(),
    };
    let spec = CaseSpec {
        shared_caps: vec![cap(133.0, "2026-09-29"), cap(110.0, "2026-10-05")],
        ..CaseSpec::default()
    };
    let p = plan(&ds, "case_82", &spec);
    assert_eq!(allocs(&p), vec![("ad_135", 72.0), ("ad_136", 38.0)]);
    assert_eq!(p.unallocated_usd, 15.0);
}

#[test]
fn one_block_books_the_most_projected_outcomes() {
    let ds = dataset();
    let spec = CaseSpec {
        mode: Mode::OneBlock,
        ..CaseSpec::default()
    };
    let p = plan(&ds, "case_54", &spec);
    assert_eq!(allocs(&p), vec![("ad_41", 150.0)]);
    assert_eq!(p.unallocated_usd, 10.0);
    assert!(
        p.projections
            .iter()
            .any(|x| x.ad_id == "ad_41" && x.projected_outcomes == 11)
    );
}

#[test]
fn full_budget_alternative_picks_the_best_positive_net_value() {
    let ds = dataset();
    let spec = CaseSpec {
        mode: Mode::FullBudgetAlternative,
        value_per_outcome: [("ad_101".to_owned(), 9.20), ("ad_102".to_owned(), 6.30)].into(),
        incentive_per_outcome: Some(0.55),
        ..CaseSpec::default()
    };
    let p = plan(&ds, "case_59", &spec);
    assert_eq!(allocs(&p), vec![("ad_101", 135.0)]);
    let best = p
        .projections
        .iter()
        .find(|x| x.ad_id == "ad_101")
        .expect("projection");
    assert_eq!(
        (best.projected_outcomes, best.projected_net_value),
        (21, Some(46.65))
    );
}

#[test]
fn signed_count_beats_an_operational_dashboard_export() {
    let ds = dataset();
    let p = plan(&ds, "case_164", &CaseSpec::default());
    assert_eq!(allocs(&p), vec![("ad_01", 120.0)]);
}

#[test]
fn worst_case_cohort_bound_at_the_limit_passes() {
    let ds = dataset();
    let spec = CaseSpec {
        cohort_bounds: vec![CohortBound {
            ad_id: "ad_191".into(),
            known_events: 0,
            unresolved: 2,
            denominator: 100,
        }],
        ..CaseSpec::default()
    };
    let b = CaseBundle::build(&ds, ds.request("case_642").expect("case"));
    let pairs = resolve(&b, &spec);
    let es = pairs.iter().find(|p| p.ad_id == "ad_191").expect("pair");
    assert_eq!(
        (es.secondary_value, es.secondary_best_case, es.meets_limit),
        (Some(2.0), Some(0.0), Some(true))
    );
    let p = solve(&b, &spec, &pairs);
    assert_eq!(p.allocations[0].ad_id, "ad_191");
}

#[test]
fn fixed_options_book_the_best_legal_combination() {
    let ds = dataset();
    let parsed = |case: &str| {
        let b = CaseBundle::build(&ds, ds.request(case).expect("case exists"));
        let spec = ca_spec::parse::parse(&b);
        solve(&b, &spec, &resolve(&b, &spec))
    };
    // Both standalone buys: 20 orders, combined 4 uninstalls in 40 installs meets 10%.
    let p = parsed("case_293");
    assert_eq!(allocs(&p), vec![("ad_13", 60.0), ("ad_12", 60.0)]);
    assert_eq!(p.unallocated_usd, 0.0);
    let booked = p.booking.as_ref().expect("booking");
    assert_eq!(
        (
            booked.projected_outcomes,
            booked.projected_events,
            booked.projected_installs,
            booked.combined_rate_pct
        ),
        (20, 4, 40, 10.0)
    );
    // The 12% market cap rules out Seattle alone (3 of 20), so the bundle wins with 17 orders.
    let p = parsed("case_442");
    assert_eq!(allocs(&p), vec![("ad_13", 42.0), ("ad_12", 58.0)]);
    assert_eq!(p.unallocated_usd, 20.0);
    assert!(
        p.skips.iter().any(|s| s.reason.contains("market cap")),
        "{:?}",
        p.skips
    );
}

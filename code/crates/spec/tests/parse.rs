//! Rule parsers on scored cases, and the share of requests whose sentences are all consumed.

#![allow(clippy::expect_used)] // Test fixtures: a missing case is a test failure.

use ca_data::bundle::CaseBundle;
use ca_data::load::{Dataset, load_files};
use ca_spec::Mode;
use ca_spec::parse::parse;
use std::path::PathBuf;

fn dataset() -> Dataset {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    load_files(&root.join("dataset"), &root.join("no-media-index")).expect("dataset loads")
}

fn spec(ds: &Dataset, case: &str) -> ca_spec::CaseSpec {
    parse(&CaseBundle::build(ds, ds.request(case).expect("case")))
}

#[test]
fn parses_the_main_templates() {
    let ds = dataset();
    assert_eq!(spec(&ds, "case_43").min_outcomes, Some(9));
    let s = spec(&ds, "case_82");
    assert_eq!(s.shared_caps.len(), 2);
    assert!(
        s.shared_caps
            .iter()
            .any(|c| c.amount_usd == 110.0 && c.effective_on == "2026-10-05")
    );
    assert_eq!(spec(&ds, "case_54").mode, Mode::OneBlock);
    let s = spec(&ds, "case_59");
    assert_eq!(s.mode, Mode::FullBudgetAlternative);
    assert_eq!(
        s.value_per_outcome.get("ad_101"),
        Some(&9.20),
        "next-cycle revision is not in force"
    );
    assert_eq!(s.incentive_per_outcome, Some(0.55));
    let s = spec(&ds, "case_36");
    assert_eq!(
        (s.value_per_outcome.get("ad_09"), s.value_per_outcome.get("ad_11")),
        (Some(&22.0), Some(&25.0))
    );
    let s = spec(&ds, "case_642");
    assert_eq!(s.cohort_bounds.len(), 1);
    assert_eq!(
        (
            s.cohort_bounds[0].ad_id.as_str(),
            s.cohort_bounds[0].unresolved,
            s.cohort_bounds[0].denominator
        ),
        ("ad_191", 2, 100)
    );
    let t = spec(&ds, "case_121").test_pricing.expect("pricing");
    assert_eq!(
        (t.per_arm_usd, t.setup_fee_usd, t.total_cost()),
        (Some(27.0), Some(6.0), Some(60.0))
    );
    let t = spec(&ds, "case_50")
        .test_pricing
        .expect("pricing from the signed note");
    assert_eq!(
        (t.per_arm_usd, t.setup_fee_usd, t.slot_date.as_deref()),
        (Some(22.0), Some(6.0), Some("2026-01-28"))
    );
    assert_eq!(
        (t.recipients_per_arm, t.per_day, t.review_days),
        (Some(15), Some(18), Some(2))
    );
    assert!(!spec(&ds, "case_61").requirements.is_empty());
    assert!(
        spec(&ds, "case_249")
            .requirements
            .iter()
            .any(|r| r.text.contains("4-second"))
    );
}

#[test]
fn reports_unconsumed_sentences() {
    let ds = dataset();
    let mut all = 0;
    let mut clean = 0;
    let mut left: Vec<String> = Vec::new();
    for r in &ds.requests {
        let s = parse(&CaseBundle::build(&ds, r));
        all += 1;
        if s.leftovers.is_empty() {
            clean += 1;
        }
        left.extend(s.leftovers.iter().map(|x| format!("{}: {x}", r.case_id)));
    }
    eprintln!(
        "{clean}/{all} scored requests have every sentence bound; {} leftovers",
        left.len()
    );
    for l in left.iter().take(40) {
        eprintln!("  {l}");
    }
    assert!(clean * 2 > all, "most requests are fully bound by rules");
}

#[test]
fn reads_fixed_booking_options_with_bundle_counts() {
    let ds = dataset();
    let s = spec(&ds, "case_293");
    assert_eq!(s.mode, Mode::FixedOptions);
    assert_eq!(s.booking_options.len(), 3);
    let bundle = s.booking_options.iter().find(|o| o.bundle).expect("bundle");
    let legs: Vec<_> = bundle
        .legs
        .iter()
        .map(|l| (l.ad_id.as_str(), l.amount_usd, l.outcomes, l.events, l.installs))
        .collect();
    assert_eq!(
        legs,
        vec![
            ("ad_13", 42.0, 10, Some(1), Some(12)),
            ("ad_12", 58.0, 7, Some(1), Some(18))
        ]
    );
    assert_eq!(s.market_limit_pct, None);
    assert_eq!(spec(&ds, "case_442").market_limit_pct, Some(12.0));
    assert!(s.leftovers.is_empty(), "{:?}", s.leftovers);
}

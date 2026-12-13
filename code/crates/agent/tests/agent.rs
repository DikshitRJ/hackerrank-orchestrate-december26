//! Agent runs without live models: rules and templates, and recorded LLM replies in replay mode.

#![allow(clippy::expect_used)] // Test fixtures: a missing case is a test failure.

use ca_agent::facts::analyze;
use ca_agent::llm::Llm;
use ca_agent::narrative::{self, SYSTEM};
use ca_agent::run::{Models, plan_case};
use ca_core::config::{Endpoint, ModelMode};
use ca_data::bundle::CaseBundle;
use ca_data::load::{Dataset, load_files};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn dataset() -> Dataset {
    load_files(&root().join("dataset"), &root().join("no-media-index")).expect("dataset loads")
}

async fn sample_csv(ds: &Dataset) -> Vec<u8> {
    let mut rows = Vec::new();
    for r in &ds.sample_requests {
        rows.push(plan_case(ds, r, &Models::default()).await.row);
    }
    let mut out = Vec::new();
    ca_output::write_csv(&mut out, &rows).expect("csv writes");
    out
}

#[tokio::test]
async fn sample_run_is_contract_valid_and_repeatable() {
    let ds = dataset();
    let a = sample_csv(&ds).await;
    let requests = std::fs::read(root().join("dataset/sample_marketing_requests.csv")).expect("requests");
    let problems = ca_output::check_generated_contract(a.as_slice(), requests.as_slice());
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(a, sample_csv(&ds).await, "two runs give the same bytes");
}

fn llm(dir: &std::path::Path) -> Llm {
    let e = Endpoint {
        base_url: "http://127.0.0.1:9/v1".into(),
        model: "recorded".into(),
        api_key: "unused".into(),
    };
    Llm::new(&e, ModelMode::Replay, dir.to_path_buf(), serde_json::json!({}))
}

fn facts(ds: &Dataset, case: &str) -> ca_agent::facts::CaseFacts {
    let r = ds
        .sample_requests
        .iter()
        .find(|r| r.case_id == case)
        .expect("case");
    let b = CaseBundle::build(ds, r);
    let spec = ca_spec::parse::parse(&b);
    analyze(b, spec)
}

#[tokio::test]
async fn recorded_draft_is_used_when_valid() {
    let ds = dataset();
    let f = facts(&ds, "case_32");
    let dir = tempfile::tempdir().expect("tempdir");
    let m = llm(dir.path());
    let draft = r#"{"rationale": "Fund ad_102 in Los Angeles at $2 per fulfilled pickup with 2% cancellations.",
        "creative_recommendations": [],
        "analyzed": [{"comparison_id": "ab-test_32", "varied": ["flavor", "cup count"], "held_fixed": ["audience", "caption"], "finding": "Oolong had 18 pickups at $2 each; matcha had 12 at $3."}],
        "proposed": [{"arms": ["one cup", "two cups"], "varied": ["cup count"], "held_fixed": ["flavor", "audience"], "decision_rule": "Switch if cost per pickup falls and cancellations stay at or below 8%."}]}"#;
    m.record(SYSTEM, &narrative::first_prompt(&f), draft)
        .expect("record");
    let (n, calls) = narrative::write(&f, &m).await;
    assert_eq!(n.source, "llm", "{:?}", n.rejected);
    assert_eq!(calls.len(), 1);
    assert!(calls[0].cached);
    assert!(n.rationale.contains("ad_102"));
}

#[tokio::test]
async fn invented_number_falls_back_to_the_template() {
    let ds = dataset();
    let f = facts(&ds, "case_32");
    let dir = tempfile::tempdir().expect("tempdir");
    let m = llm(dir.path());
    let draft = r#"{"rationale": "Fund ad_102; it cuts cost by 73%.", "proposed": [{"arms": ["a", "b"], "varied": ["x"], "held_fixed": ["y"], "decision_rule": "Switch if it wins."}]}"#;
    m.record(SYSTEM, &narrative::first_prompt(&f), draft)
        .expect("record");
    let (n, _) = narrative::write(&f, &m).await;
    assert_eq!(n.source, "template");
    assert!(n.rejected.iter().any(|e| e.contains("73")), "{:?}", n.rejected);
    assert!(
        n.rejected.iter().any(|e| e.contains("replay cache miss")),
        "the retry is not recorded"
    );
}

/// Video ads are described per frame; the creative checks and the writer must see each frame's
/// on-screen text, not only its one-line summary.
#[test]
fn video_frames_carry_their_on_screen_text() {
    let ds = load_files(
        &root().join("dataset"),
        &root().join("code/media_index/media_index.sqlite"),
    )
    .expect("dataset and media index load");
    let r = ds
        .requests
        .iter()
        .find(|r| r.case_id == "case_126")
        .expect("case");
    let f = analyze(
        CaseBundle::build(&ds, r),
        ca_spec::parse::parse(&CaseBundle::build(&ds, r)),
    );
    let (ad, text) = f
        .bundle
        .ads
        .iter()
        .find_map(|a| {
            let m = a.media_path.as_deref()?;
            f.bundle
                .frames
                .iter()
                .filter(|x| x.media_path == m)
                .find_map(|x| {
                    let t = x.facts.as_ref()?["on_screen_text"].as_array()?.first()?["text"].as_str()?;
                    Some((a.ad_id.clone(), t.to_owned()))
                })
        })
        .expect("a video ad with on-screen text");
    let checked = ca_agent::constraints::ad_text(&f, &ad);
    assert!(checked.contains(&format!("\"{text}\"")), "{checked}");
    let pack = f.pack().to_string();
    assert!(
        pack.contains("on_screen_text") && pack.contains(&text),
        "pack lacks the frame text"
    );
}

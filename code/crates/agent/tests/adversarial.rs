//! The adversarial review binary on recorded LLM replies (replay mode, no live model).

#![allow(clippy::expect_used)] // Test fixtures: a failed setup is a test failure.

use ca_agent::adversarial;
use ca_agent::llm::Llm;
use ca_core::config::{Endpoint, ModelMode};
use ca_data::load::load_files;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

#[test]
fn writes_a_diff_report_for_two_cases_per_template() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let ds = load_files(&root.join("dataset"), &root.join(ca_data::MEDIA_INDEX_PATH)).expect("dataset");
    let sample = adversarial::sample(&ds, 2);

    let mut picked: BTreeMap<&str, usize> = BTreeMap::new();
    let mut available: BTreeMap<String, usize> = BTreeMap::new();
    for s in &sample {
        *picked.entry(s.group.as_str()).or_default() += 1;
    }
    for r in &ds.requests {
        *available.entry(adversarial::group(&ds, r)).or_default() += 1;
    }
    assert!(picked.len() > 11, "{picked:?}");
    for (group, total) in &available {
        assert_eq!(picked.get(group.as_str()), Some(&(*total).min(2)), "{group}");
    }

    // The first reply disagrees with the engine, the second case has no recording,
    // and every other reply repeats the engine plan.
    let cache = tempfile::tempdir().expect("tempdir");
    let endpoint = Endpoint {
        base_url: "http://127.0.0.1:9/v1".into(),
        model: "recorded".into(),
        api_key: "unused".into(),
    };
    let llm = Llm::new(
        &endpoint,
        ModelMode::Replay,
        cache.path().to_path_buf(),
        adversarial::params(),
    );
    let rules = std::fs::read_to_string(root.join("problem_statement.md")).expect("rules");
    let system = adversarial::system(&rules);
    for (i, s) in sample.iter().enumerate() {
        if i == 1 {
            continue;
        }
        let reply = if i == 0 {
            r#"{"allocations": [{"ad_id": "ad_wrong", "scope_id": "scope_wrong", "amount_usd": 1}], "unallocated_budget_usd": 0}"#.to_owned()
        } else {
            let plan = adversarial::engine_plan(&ds, &s.request);
            serde_json::json!({"allocations": plan.allocations, "unallocated_budget_usd": plan.unallocated_usd})
                .to_string()
        };
        llm.record(&system, &adversarial::prompt(&ds, &s.request), &reply)
            .expect("record");
    }

    let report = cache.path().join("review.md");
    let status = Command::new(env!("CARGO_BIN_EXE_adversarial-review"))
        .current_dir(&root)
        .env("LLM_MODEL", "recorded")
        .env("OPENAI_BASE_URL", &endpoint.base_url)
        .env("DATASET_DIR", "dataset")
        // Set explicitly: a local .env must not change the request key.
        .env("LLM_PARAMS_JSON", adversarial::params().to_string())
        .args(["--replay", "--cache"])
        .arg(cache.path())
        .arg("--output")
        .arg(&report)
        .status()
        .expect("binary runs");
    assert!(status.success());

    let text = std::fs::read_to_string(&report).expect("report");
    let row = |case: &str| {
        text.lines()
            .find(|l| l.starts_with(&format!("| {case} |")))
            .unwrap_or_else(|| panic!("no row for {case}"))
            .to_owned()
    };
    assert!(row(&sample[0].request.case_id).contains("disagree"));
    assert!(text.contains("ad_wrong in scope_wrong: engine $0.00, LLM $1.00"));
    assert!(row(&sample[1].request.case_id).contains("no answer"));
    for s in &sample[2..] {
        assert!(
            row(&s.request.case_id).contains("| agree |"),
            "{}",
            s.request.case_id
        );
    }
}

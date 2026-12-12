//! Exercises the evaluator CLI against the published sample plans.

#![allow(clippy::unwrap_used)]

use std::{fs, process::Command};

/// An over-budget plan receives a FAIL verdict in the Markdown report.
#[test]
fn rejects_over_budget_plan() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let dir = std::env::temp_dir().join(format!("campaign-eval-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let output = dir.join("output.csv");
    let report = dir.join("evaluation.md");
    let mut rows =
        ca_output::read_csv(fs::File::open(root.join("dataset/sample_output.csv")).unwrap()).unwrap();
    rows[0].unallocated_budget_usd += 1000.0;
    ca_output::write_csv(fs::File::create(&output).unwrap(), &rows).unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_evaluate"))
        .current_dir(root)
        .env_remove("DATABASE_URL")
        .args(["--samples", "--output"])
        .arg(output)
        .arg("--report")
        .arg(&report)
        .output()
        .unwrap();
    assert!(!run.status.success());
    let contents = fs::read_to_string(report).unwrap();
    assert!(
        contents
            .lines()
            .any(|line| line.contains("case_01") && line.contains("FAIL") && line.contains("budget"))
    );
    fs::remove_dir_all(dir).unwrap();
}

/// The published sample plans produce one PASS verdict per sample request.
#[test]
fn accepts_all_reference_samples() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let report = std::env::temp_dir().join(format!("campaign-eval-gold-{}.md", std::process::id()));
    let run = Command::new(env!("CARGO_BIN_EXE_evaluate"))
        .current_dir(root)
        .env_remove("DATABASE_URL")
        .args(["--samples", "--output", "dataset/sample_output.csv", "--report"])
        .arg(&report)
        .output()
        .unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let contents = fs::read_to_string(&report).unwrap();
    assert_eq!(
        contents.lines().filter(|line| line.contains("**PASS**")).count(),
        37
    );
    fs::remove_file(report).unwrap();
}

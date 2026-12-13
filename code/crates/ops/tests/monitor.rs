//! Integration tests of `campaign-ops monitor`: the plan-diff release gate and the thresholds.
//!
//! Imports: `ca_ops::monitor`, `tempfile`. Functions: `csv_file`, `args`, one test per scenario.

use std::path::{Path, PathBuf};

use anyhow::Result;
use ca_ops::monitor::{cli, metrics};

/// Writes an output CSV with one row per `(case_id, ad_id, amount)`.
fn csv_file(dir: &Path, name: &str, rows: &[(&str, &str, u32)]) -> Result<PathBuf> {
    let path = dir.join(name);
    let mut writer = csv::Writer::from_path(&path)?;
    writer.write_record(["case_id", "allocations_json"])?;
    for (case, ad, amount) in rows {
        let json = if *amount == 0 {
            "[]".to_owned()
        } else {
            format!(r#"[{{"ad_variant_id":"{ad}","scope":{{"scope_id":"s1"}},"allocation_usd":{amount}}}]"#)
        };
        writer.write_record([case, json.as_str()])?;
    }
    writer.flush()?;
    Ok(path)
}

/// Turns string slices into the argument vector of `cli`.
fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

/// Spec: an unexplained plan change fails the gate and names the case. An allowed one passes.
#[tokio::test]
async fn unexplained_plan_change_fails_the_gate() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let base = csv_file(
        dir.path(),
        "a.csv",
        &[("case_1", "ad_1", 10), ("case_2", "ad_1", 20)],
    )?;
    let cand = csv_file(
        dir.path(),
        "b.csv",
        &[("case_1", "ad_1", 10), ("case_2", "ad_2", 20)],
    )?;
    let (base, cand) = (base.display().to_string(), cand.display().to_string());
    let gate = ["gate", "--baseline", &base, "--candidate", &cand];

    let Err(error) = cli(args(&gate)).await else {
        anyhow::bail!("the gate passed an unexplained change");
    };
    assert!(error.to_string().contains("case_2"), "{error}");
    assert!(!error.to_string().contains("case_1"), "{error}");

    let allow = dir.path().join("allow.txt");
    std::fs::write(&allow, "# reviewed\ncase_2\n")?;
    let allow = allow.display().to_string();
    let mut allowed = args(&gate);
    allowed.extend(args(&["--allow", &allow]));
    cli(allowed).await
}

/// A case that disappears from the candidate is a change.
#[tokio::test]
async fn missing_case_fails_the_gate() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let base = csv_file(
        dir.path(),
        "a.csv",
        &[("case_1", "ad_1", 10), ("case_2", "ad_1", 20)],
    )?;
    let cand = csv_file(dir.path(), "b.csv", &[("case_1", "ad_1", 10)])?;
    let (base, cand) = (base.display().to_string(), cand.display().to_string());
    let result = cli(args(&["gate", "--baseline", &base, "--candidate", &cand])).await;
    assert!(result.is_err_and(|e| e.to_string().contains("case_2")));
    Ok(())
}

/// The metrics count the trace flags, and a breached threshold fails and names the metric.
#[tokio::test]
async fn breached_threshold_fails_the_check() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let traces = dir.path().join("traces");
    std::fs::create_dir(&traces)?;
    std::fs::write(
        traces.join("case_1.json"),
        r#"{"case_id":"case_1",
            "spec":{"leftovers":["a","b"]},
            "cascade":{"decisions":["llm extraction: not applied: x (y)",
                "decision_model: closest to requirement [0] is ad_1 (share 0.6); verdicts kept"],
                "rejected":["exclusion of ad_2 rejected (no quote)"]},
            "model_calls":[{"purpose":"extract","input_tokens":5,"output_tokens":2,"cached":true},
                {"purpose":"narrative","input_tokens":7,"output_tokens":3,"cached":false}],
            "narrative":{"source":"template","rejected_drafts":["d"]}}"#,
    )?;
    std::fs::write(traces.join("usage.json"), r#"{"calls":1}"#)?;
    let output = csv_file(dir.path(), "out.csv", &[("case_1", "ad_1", 0)])?;

    let m = metrics(&traces, &output)?;
    assert_eq!(
        (m.cases, m.unparsed_sentences, m.flags, m.zero_funded),
        (1, 2, 1, 1)
    );
    assert_eq!(
        (
            m.rejected_exclusions,
            m.kept_close_calls,
            m.template_narratives,
            m.rejected_drafts
        ),
        (1, 1, 1, 1)
    );
    assert_eq!((m.model_calls, m.input_tokens, m.output_tokens), (2, 12, 5));
    assert!((m.cache_hit_rate - 0.5).abs() < 1e-9);

    let thresholds = dir.path().join("t.json");
    std::fs::write(
        &thresholds,
        r#"{"zero_funded_max":0,"flags_max":5,"cases_min":1}"#,
    )?;
    let (traces, output, thresholds) = (
        traces.display().to_string(),
        output.display().to_string(),
        thresholds.display().to_string(),
    );
    let check = [
        "check",
        "--traces",
        &traces,
        "--output",
        &output,
        "--thresholds",
        &thresholds,
    ];
    let Err(error) = cli(args(&check)).await else {
        anyhow::bail!("the check passed a breached threshold");
    };
    assert!(error.to_string().contains("zero_funded_max"), "{error}");
    assert!(!error.to_string().contains("flags_max"), "{error}");
    Ok(())
}

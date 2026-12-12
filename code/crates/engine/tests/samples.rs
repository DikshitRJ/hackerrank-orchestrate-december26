//! The engine must reproduce every sample allocation and every sample metric row.

use ca_core::num::round2;
use ca_data::bundle::CaseBundle;
use ca_data::load::load_files;
use ca_engine::evidence::resolve;
use ca_engine::solve::solve;
use ca_spec::CaseSpec;
use serde_json::Value;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64()
}

#[test]
fn reproduces_all_sample_allocations_and_metrics() -> Result<(), Box<dyn std::error::Error>> {
    let ds = load_files(&root().join("dataset"), &root().join("no-media-index"))?;
    let mut reader = csv::Reader::from_path(root().join("dataset/sample_output.csv"))?;
    let (mut cases, mut rows, mut bad) = (0, 0, Vec::new());
    for rec in reader.deserialize::<std::collections::BTreeMap<String, String>>() {
        let gold = rec?;
        let case = &gold["case_id"];
        let req = ds.request(case).ok_or("missing request")?;
        let b = CaseBundle::build(&ds, req);
        let spec = CaseSpec::default();
        let pairs = resolve(&b, &spec);
        let plan = solve(&b, &spec, &pairs);
        let mut mine: Vec<(String, String, f64)> = plan
            .allocations
            .iter()
            .map(|a| (a.ad_id.clone(), a.scope_id.clone(), a.amount_usd))
            .collect();
        mine.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let g: Value = serde_json::from_str(&gold["allocations_json"])?;
        let mut theirs: Vec<(String, String, f64)> = g
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| {
                (
                    x["ad_variant_id"].as_str().unwrap_or("").to_owned(),
                    x["scope"]["scope_id"].as_str().unwrap_or("").to_owned(),
                    x["allocation_usd"].as_f64().unwrap_or(f64::NAN),
                )
            })
            .collect();
        theirs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        if mine != theirs {
            bad.push(format!("{case} allocations {mine:?} vs {theirs:?}"));
        }
        let unalloc: f64 = gold["unallocated_budget_usd"].parse()?;
        if (unalloc - plan.unallocated_usd).abs() > 0.005 {
            bad.push(format!(
                "{case} unallocated {} vs {unalloc}",
                plan.unallocated_usd
            ));
        }
        let gm: Value = serde_json::from_str(&gold["decision_metrics_json"])?;
        let gm = gm.as_array().cloned().unwrap_or_default();
        if gm.len() != pairs.len() {
            bad.push(format!("{case} metric rows {} vs {}", pairs.len(), gm.len()));
        }
        for x in &gm {
            let (ad, scope) = (
                x["ad_variant_id"].as_str().unwrap_or(""),
                x["scope"]["scope_id"].as_str().unwrap_or(""),
            );
            let Some(p) = pairs.iter().find(|p| p.ad_id == ad && p.scope_id == scope) else {
                bad.push(format!("{case} missing pair {ad} {scope}"));
                continue;
            };
            rows += 1;
            let checks = [
                (
                    "p_value",
                    num(&x["primary"]["value"]) == p.primary_value.map(round2),
                ),
                (
                    "p_status",
                    x["primary"]["status"].as_str() == Some(p.primary_status.as_str()),
                ),
                (
                    "s_value",
                    num(&x["secondary"]["value"]) == p.secondary_value.map(round2),
                ),
                (
                    "s_status",
                    x["secondary"]["status"].as_str() == Some(p.secondary_status.as_str()),
                ),
                ("meets", x["secondary"]["meets_limit"].as_bool() == p.meets_limit),
            ];
            for (n, ok) in checks {
                if !ok {
                    bad.push(format!("{case} {ad} {scope} {n}: gold {} mine {:?}", x, p));
                }
            }
        }
        cases += 1;
    }
    assert_eq!(cases, 37);
    assert!(
        bad.is_empty(),
        "{} mismatches over {rows} rows:\n{}",
        bad.len(),
        bad.join("\n")
    );
    Ok(())
}

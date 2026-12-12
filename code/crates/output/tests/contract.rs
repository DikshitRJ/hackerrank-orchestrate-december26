//! Checks the published sample against the typed CSV contract.

use ca_output::{check_contract, check_generated_contract, read_csv, write_csv};
use serde_json::Value;

const SAMPLE: &[u8] = include_bytes!("../../../../dataset/sample_output.csv");
const REQUESTS: &[u8] = include_bytes!("../../../../dataset/sample_marketing_requests.csv");

#[test]
fn sample_round_trips() -> ca_core::Result<()> {
    let rows = read_csv(SAMPLE)?;
    let mut written = Vec::new();
    write_csv(&mut written, &rows)?;
    assert!(!written.contains(&b'\r'));
    let records = |bytes: &[u8]| {
        csv::Reader::from_reader(bytes)
            .into_records()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| ca_core::Error::Other(error.to_string()))
    };
    let original = records(SAMPLE)?;
    let regenerated = records(&written)?;
    assert_eq!(original.len(), regenerated.len());
    for (before, after) in original.iter().zip(&regenerated) {
        for column in [1, 3, 4, 5, 6] {
            let mut expected = json_value(&before[column]);
            if column == 3 {
                // The writer fills these omitted sample fields with explicit nulls.
                for metric in expected.as_array_mut().into_iter().flatten() {
                    if let Some(fields) = metric.as_object_mut() {
                        fields.entry("spend_usd").or_insert(Value::Null);
                        fields.entry("qualifying_outcomes").or_insert(Value::Null);
                    }
                }
            }
            assert_eq!(expected, json_value(&after[column]));
        }
        for column in [0, 2, 7] {
            assert_eq!(&before[column], &after[column]);
        }
    }
    assert!(String::from_utf8_lossy(&written).contains(r#""value"":6,"#));
    Ok(())
}

fn json_value(cell: &str) -> Value {
    // Compare JSON values with integral float spellings normalized, and ignore key order.
    fn normalize(value: &mut Value) {
        match value {
            Value::Number(number) if number.is_f64() => {
                if let Some(n) = number.as_f64()
                    && n.fract() == 0.0
                {
                    *number = (n as i64).into();
                }
            }
            Value::Array(items) => items.iter_mut().for_each(normalize),
            Value::Object(fields) => fields.values_mut().for_each(normalize),
            _ => {}
        }
    }
    let parsed = serde_json::from_str(cell);
    assert!(parsed.is_ok(), "invalid JSON: {cell}");
    let mut value = parsed.unwrap_or_default();
    normalize(&mut value);
    value
}

#[test]
fn checker_reports_missing_case() -> ca_core::Result<()> {
    assert!(check_contract(SAMPLE, REQUESTS).is_empty());
    let mut rows = read_csv(SAMPLE)?;
    let missing = rows.remove(0).case_id;
    let mut written = Vec::new();
    write_csv(&mut written, &rows)?;
    assert_eq!(
        check_contract(written.as_slice(), REQUESTS),
        [format!("missing case_id {missing}")]
    );
    Ok(())
}

#[test]
fn checker_reports_invalid_cells() -> ca_core::Result<()> {
    let mut row = csv::Reader::from_reader(SAMPLE)
        .records()
        .next()
        .transpose()
        .map_err(|error| ca_core::Error::Other(error.to_string()))?
        .ok_or_else(|| ca_core::Error::Other("sample has no rows".into()))?;
    let mut cells: Vec<_> = row.iter().map(str::to_owned).collect();
    cells[1] = r#"[{"ad_variant_id":"ad_12","scope":{"scope_id":"scope_110"},"allocation_usd":-1}]"#.into();
    cells[3] = cells[3].replacen("\"confirmed\"", "\"invalid\"", 1);
    cells[4] = "[null]".into();
    cells[6] = r#"[{"source_id":"case_01"}]"#.into();
    row = cells.iter().collect();
    let mut output = csv::Writer::from_writer(Vec::new());
    output
        .write_record(ca_output::HEADER)
        .map_err(|error| ca_core::Error::Other(error.to_string()))?;
    output
        .write_record(&row)
        .map_err(|error| ca_core::Error::Other(error.to_string()))?;
    let output = output
        .into_inner()
        .map_err(|error| ca_core::Error::Other(error.to_string()))?;
    let problems = check_contract(output.as_slice(), b"case_id\ncase_01\n".as_slice());
    assert_eq!(problems.len(), 4, "{problems:?}");
    for expected in [
        "negative allocation",
        "unknown variant",
        "expected an object",
        "missing field `detail`",
    ] {
        assert!(
            problems.iter().any(|problem| problem.contains(expected)),
            "{problems:?}"
        );
    }
    Ok(())
}

#[test]
fn generated_contract_requires_explicit_unknown_counts() -> ca_core::Result<()> {
    let problems = check_generated_contract(SAMPLE, REQUESTS);
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("missing field `spend_usd`"))
    );
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("missing field `qualifying_outcomes`"))
    );
    let mut written = Vec::new();
    write_csv(&mut written, &read_csv(SAMPLE)?)?;
    assert!(check_generated_contract(written.as_slice(), REQUESTS).is_empty());
    Ok(())
}

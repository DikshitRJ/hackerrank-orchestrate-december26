//! Reads, writes, and checks rows in the published CSV format.

use std::collections::BTreeSet;
use std::io::{Read, Write};

use ca_core::{Error, Result, num::round2};
use csv::{Reader, StringRecord, Terminator, WriterBuilder};
use serde::Deserialize;
use serde_json::Value;

use crate::{Allocation, Comparison, CreativeRecommendation, DecisionMetric, EvidenceRef, HEADER};

/// All eight output columns for one request.
#[derive(Clone, Debug, PartialEq)]
pub struct OutputRow {
    /// Request ID.
    pub case_id: String,
    /// Funded placements.
    pub allocations: Vec<Allocation>,
    /// Budget left after funding placements.
    pub unallocated_budget_usd: f64,
    /// Metrics that support the allocations.
    pub decision_metrics: Vec<DecisionMetric>,
    /// Creative changes and elements to keep.
    pub creative_recommendations: Vec<CreativeRecommendation>,
    /// Test findings and proposals.
    pub comparisons: Vec<Comparison>,
    /// Sources and supported claims.
    pub evidence_refs: Vec<EvidenceRef>,
    /// Explanation of the decision.
    pub rationale: String,
}

/// Writes rows and the published header as UTF-8 CSV with LF record endings.
///
/// Returns an error if writing or JSON serialization fails.
pub fn write_csv(output: impl Write, rows: &[OutputRow]) -> Result<()> {
    let mut writer = WriterBuilder::new()
        .terminator(Terminator::Any(b'\n'))
        .from_writer(output);
    writer.write_record(HEADER).map_err(output_error)?;
    for row in rows {
        writer
            .write_record([
                row.case_id.clone(),
                serde_json::to_string(&row.allocations).map_err(output_error)?,
                round2(row.unallocated_budget_usd).to_string(),
                serde_json::to_string(&row.decision_metrics).map_err(output_error)?,
                serde_json::to_string(&row.creative_recommendations).map_err(output_error)?,
                serde_json::to_string(&row.comparisons).map_err(output_error)?,
                serde_json::to_string(&row.evidence_refs).map_err(output_error)?,
                row.rationale.clone(),
            ])
            .map_err(output_error)?;
    }
    writer.flush().map_err(output_error)
}

/// Reads typed output rows from a CSV stream.
///
/// Returns an error if the header, a row, or a JSON cell is invalid.
pub fn read_csv(input: impl Read) -> Result<Vec<OutputRow>> {
    let mut reader = Reader::from_reader(input);
    check_header(&mut reader)?;
    reader
        .records()
        .map(|record| {
            let mut problems = Vec::new();
            let row = decode_row(&record.map_err(output_error)?, &mut problems, false);
            if problems.is_empty() {
                Ok(row)
            } else {
                Err(Error::Other(problems.join("\n")))
            }
        })
        .collect()
}

/// Checks output CSV against the case IDs in a request CSV stream.
///
/// Returns every detected problem, including read errors. An empty list means the check passed.
pub fn check_contract(output: impl Read, requests: impl Read) -> Vec<String> {
    check_rows(output, requests, false)
}

/// Checks generated output and requires explicit spend and outcome keys for every metric.
///
/// Use null for an unknown spend or outcome count.
pub fn check_generated_contract(output: impl Read, requests: impl Read) -> Vec<String> {
    check_rows(output, requests, true)
}

/// Checks the CSV with the selected metric field requirements.
fn check_rows(output: impl Read, requests: impl Read, generated: bool) -> Vec<String> {
    let mut problems = Vec::new();
    let expected = match request_ids(requests) {
        Ok(ids) => Some(ids),
        Err(error) => {
            problems.push(format!("request CSV: {error}"));
            None
        }
    };
    let mut reader = Reader::from_reader(output);
    if let Err(error) = check_header(&mut reader) {
        problems.push(error.to_string());
        return problems;
    }
    let mut seen = BTreeSet::new();
    for record in reader.records() {
        match record {
            Ok(record) => {
                let case_id = &record[0];
                if !seen.insert(case_id.to_owned()) {
                    problems.push(format!("duplicate case_id {case_id}"));
                }
                if expected.as_ref().is_some_and(|ids| !ids.contains(case_id)) {
                    problems.push(format!("unexpected case_id {case_id}"));
                }
                decode_row(&record, &mut problems, generated);
            }
            Err(error) => problems.push(format!("output CSV: {error}")),
        }
    }
    if let Some(expected) = expected {
        for case_id in expected.difference(&seen) {
            problems.push(format!("missing case_id {case_id}"));
        }
    }
    problems
}

/// Locates the case ID column and reads its values.
fn request_ids(input: impl Read) -> Result<BTreeSet<String>> {
    let mut reader = Reader::from_reader(input);
    let index = reader
        .headers()
        .map_err(output_error)?
        .iter()
        .position(|name| name == "case_id")
        .ok_or_else(|| Error::Other("missing case_id column".into()))?;
    reader
        .records()
        .map(|record| Ok(record.map_err(output_error)?[index].to_owned()))
        .collect()
}

/// Checks column names and order against the published header.
fn check_header(reader: &mut Reader<impl Read>) -> Result<()> {
    if reader.headers().map_err(output_error)?.iter().eq(HEADER) {
        Ok(())
    } else {
        Err(Error::Other(format!(
            "output CSV header must be {}",
            HEADER.join(",")
        )))
    }
}

/// Decodes a row and records errors with their case and column names.
fn decode_row(record: &StringRecord, problems: &mut Vec<String>, generated: bool) -> OutputRow {
    let case_id = &record[0];
    let allocations = decode_cell::<Allocation>(record, 1, problems, &[]);
    for allocation in &allocations {
        if allocation.allocation_usd < 0.0 {
            problems.push(format!("{case_id} allocations_json: negative allocation"));
        }
    }
    let budget = record[2].parse::<f64>();
    let unallocated_budget_usd = match budget {
        Ok(value) if value.is_finite() => value,
        _ => {
            problems.push(format!("{case_id} unallocated_budget_usd: expected a number"));
            0.0
        }
    };
    let required_metric_keys: &[&str] = if generated {
        &["spend_usd", "qualifying_outcomes"]
    } else {
        &[]
    };
    OutputRow {
        case_id: case_id.to_owned(),
        allocations,
        unallocated_budget_usd,
        decision_metrics: decode_cell(record, 3, problems, required_metric_keys),
        creative_recommendations: decode_cell(record, 4, problems, &[]),
        comparisons: decode_cell(record, 5, problems, &[]),
        evidence_refs: decode_cell(record, 6, problems, &[]),
        rationale: record[7].to_owned(),
    }
}

/// Checks that a cell holds an array of objects, then decodes the required fields.
fn decode_cell<T: for<'de> Deserialize<'de>>(
    record: &StringRecord,
    index: usize,
    problems: &mut Vec<String>,
    required_keys: &[&str],
) -> Vec<T> {
    let case_id = &record[0];
    let column = HEADER[index];
    match serde_json::from_str::<Vec<Value>>(&record[index]) {
        Ok(objects) => objects
            .into_iter()
            .enumerate()
            .filter_map(|(item, object)| {
                let Some(fields) = object.as_object() else {
                    problems.push(format!("{case_id} {column}[{item}]: expected an object"));
                    return None;
                };
                for key in required_keys {
                    if !fields.contains_key(*key) {
                        problems.push(format!("{case_id} {column}[{item}]: missing field `{key}`"));
                    }
                }
                match serde_json::from_value(object) {
                    Ok(value) => Some(value),
                    Err(error) => {
                        problems.push(format!("{case_id} {column}[{item}]: {error}"));
                        None
                    }
                }
            })
            .collect(),
        Err(error) => {
            problems.push(format!(
                "{case_id} {column}: expected an array of objects: {error}"
            ));
            Vec::new()
        }
    }
}

/// Converts an I/O or JSON error to the workspace error type.
fn output_error(error: impl std::fmt::Display) -> Error {
    Error::Other(error.to_string())
}

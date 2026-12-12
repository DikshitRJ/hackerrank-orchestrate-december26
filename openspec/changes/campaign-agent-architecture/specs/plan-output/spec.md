## Purpose

Write one plan per scored request to `output.csv` in the published contract, with narrative fields that stay true to the computed facts.

## ADDED Requirements

### Requirement: Follow the output contract
The agent SHALL write `output.csv` at the repository root with the exact published header, one record per scored `case_id`, UTF-8, LF line endings, and compact single-line JSON arrays of objects in every `_json` column, using `null` for pending values and `0` for measured zeros.

#### Scenario: Contract check
- **WHEN** the run finishes
- **THEN** the contract checker reports 500 records, every scored case ID once, and no errors

### Requirement: Match sample field conventions
Each JSON column SHALL follow the key names, value units, rounding and coverage used in `sample_output.csv`, including one decision metric row for every ad and eligible scope with delivery evidence, with spend and qualifying outcomes on the primary metric.

#### Scenario: Sample conformance
- **WHEN** the agent runs on the sample requests
- **THEN** the field-level conformance score against `sample_output.csv` is reported for every column

### Requirement: Cite the records behind each claim
`evidence_refs_json` SHALL list the request, every scope, outcome report, secondary report, limit, comparison, segment report, ad and delivery that a metric, finding or recommendation used, each with a short detail, and no record published after the cutoff.

#### Scenario: Pending report cited
- **WHEN** a pending secondary report blocks a candidate
- **THEN** its report ID is cited with a detail saying it is pending

### Requirement: Keep narrative faithful
The LLM SHALL write rationale, findings, creative changes and evidence details from a fact pack. Every number in the text SHALL appear in the computed facts, every cited ID SHALL exist, and each sub-question in the request SHALL be answered. On a validation failure after one retry, the agent SHALL use template text.

#### Scenario: Invented number
- **WHEN** the draft rationale states a rate that is not in the fact pack
- **THEN** the validator rejects the draft and the agent retries or falls back to the template

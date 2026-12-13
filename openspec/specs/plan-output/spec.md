# plan-output Specification

## Purpose
Write one plan per scored request to `output.csv` in the published contract, with narrative fields that stay true to the computed facts.

## Requirements

### Requirement: Follow the output contract
The agent SHALL write `output.csv` at the repository root with the exact published header, one record per scored `case_id`, UTF-8, LF line endings, and compact single-line JSON arrays of objects in every `_json` column, using `null` for pending values and `0` for measured zeros.

#### Scenario: Contract check
- **WHEN** the run finishes
- **THEN** the contract checker reports 500 records, every scored case ID once, and no errors

### Requirement: Match sample field conventions
Each JSON column SHALL follow the key names, units, rounding and coverage of `sample_output.csv`. Each decision metric row SHALL carry `ad_variant_id`, `scope`, `spend_usd`, `qualifying_outcomes`, `primary` (`name`, `value`, `unit`, `status`) and `secondary` (adding `operator`, `limit`, `meets_limit`, and `numerator` and `denominator` when counts are asked).

#### Scenario: Sample conformance
- **WHEN** the agent runs on the sample requests
- **THEN** allocations, unallocated amounts and every metric row value and status match `sample_output.csv` exactly, and the other columns get a reported score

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

### Requirement: State uncertainty and what would change the plan
When a result is pending, partial or projected, the plan SHALL state the settle date or bound, and the rationale SHALL name the fact that would change the allocation.

#### Scenario: Pending report decides the next booking
- **WHEN** a cheaper ad's secondary report settles after the deadline
- **THEN** the rationale names the settle date and says the plan changes only if that report passes the limit

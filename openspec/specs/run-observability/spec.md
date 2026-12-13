# run-observability Specification

## Purpose
Make every run reproducible and auditable by logging decisions, tool calls and model usage in Postgres and exporting them for the submission.

## Requirements

### Requirement: Log runs and decisions
Each run SHALL write to the Postgres schema `run`: the run record with configuration and code version, one case record per request, every decision with its tier and confidence, every tool call, and every model call with provider, model, input and output tokens.

#### Scenario: Decision trace for a case
- **WHEN** a case finishes
- **THEN** its decisions, the records it retrieved with their visibility, and its model calls can be queried by run and case ID

### Requirement: Replay without network
Every LLM and Laya response SHALL be cached by a hash of the model, request and tool definitions. In replay mode the agent SHALL read only the cache and fail on a cache miss.

#### Scenario: Reproduce the submission
- **WHEN** the agent runs in replay mode with the shipped cache
- **THEN** it writes an `output.csv` identical to the submitted file

### Requirement: Export traces and usage
The run SHALL export one JSON trace per scored case to `code/traces/` and generate `code/evaluation/usage_report.md` with providers, models, call counts, input and output tokens, totals, per-request averages and estimated cost.

#### Scenario: Usage report totals
- **WHEN** the usage report is generated
- **THEN** its per-model token totals equal the sums in the `run` schema for that run

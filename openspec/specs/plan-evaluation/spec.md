# plan-evaluation Specification

## Purpose
Review each plan from evidence to decision on an independent code path and give one verdict per scored case.

## Requirements

### Requirement: Recompute independently
The evaluator SHALL recompute eligibility, visible evidence, metrics, limits in force and budget reconciliation with direct SQL on the `dataset` schema, without using the agent's engine.

#### Scenario: Engine bug
- **WHEN** the agent funds a pair whose secondary report was published after the cutoff
- **THEN** the evaluator marks the case FAIL with the report ID

### Requirement: Give one verdict per case
The evaluator SHALL write a PASS, WARN or FAIL verdict with reasons for every scored case under Evidence, Reasoning and Decision, store it in the Postgres schema `eval`, and render `code/evaluation/evaluation.md` with the relevant steps behind each verdict.

#### Scenario: Verdict coverage
- **WHEN** the evaluator finishes
- **THEN** `code/evaluation/evaluation.md` has exactly one verdict for each of the 500 scored case IDs

### Requirement: Score sample conformance
The evaluator SHALL score the agent's sample plans against `sample_output.csv` per column: exact allocation match, unallocated amount, metric values and statuses, comparison fields and citation overlap.

#### Scenario: Regression gate
- **WHEN** the allocation match on samples drops below 37 of 37
- **THEN** the evaluator exits non-zero

### Requirement: Check paired requests
The evaluator SHALL group scored requests of one campaign whose inputs differ in one field or one question fact, classify the fact (visibility, limit, budget, count, rule), and flag a pair when the fact class predicts a change in allocations and the plans are identical, or predicts none and they differ.

#### Scenario: Pending count flips the plan
- **WHEN** two paired requests differ only in whether one count is visible at the cutoff
- **THEN** the evaluator accepts different allocations and flags identical ones

# production-operations Specification

## Purpose
TBD - created by archiving change production-ops. Update Purpose after archive.

## Requirements

### Requirement: Spend guardrails
The ops layer SHALL check every plan against a spend policy before booking and MUST hold any plan above the approval threshold for a person to approve.

#### Scenario: Plan above the threshold waits for approval
- WHEN a plan spends more than the policy's approval threshold
- THEN the guard records it as pending and does not mark it bookable

#### Scenario: Kill switch blocks every plan
- WHEN the kill switch is on
- THEN the guard blocks every plan with the reason "kill switch"

### Requirement: Durable job queue
The ops layer SHALL run work as jobs in Postgres with retries and idempotency keys.

#### Scenario: A duplicate job is not queued twice
- WHEN a job is queued with a key that is already queued
- THEN the queue keeps one job

#### Scenario: A failed job is retried with backoff
- WHEN a job fails and has attempts left
- THEN the queue makes it available again after a delay

### Requirement: Flag review loop
The ops layer SHALL import the trace flags into a review queue, and a resolved flag MUST become a golden-set entry.

#### Scenario: A resolved flag joins the golden set
- WHEN a reviewer resolves a flag
- THEN the flag and its resolution are appended to the golden-set file

### Requirement: Run monitoring and release gate
The ops layer SHALL compute run metrics from the traces and MUST fail the gate when a plan changes without an explanation.

#### Scenario: An unexplained plan change fails the gate
- WHEN a candidate output changes a plan that the allowlist does not name
- THEN the gate exits with an error and lists the case

### Requirement: Test-result learning
The ops layer SHALL recommend a budget split from confirmed results by Thompson sampling, within the guard's limits.

#### Scenario: A recommendation stays inside the budget
- WHEN the bandit recommends a split
- THEN the amounts add up to at most the budget and the result is reproducible for a seed

### Requirement: Media at upload time
The ops layer SHALL queue an index job for each new or changed media file, found by content hash.

#### Scenario: An unchanged asset is not queued
- WHEN a media file has the same sha256 as its media index row
- THEN no job is queued for it

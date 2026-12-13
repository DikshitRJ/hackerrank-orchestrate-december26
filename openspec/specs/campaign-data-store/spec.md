# campaign-data-store Specification

## Purpose
Seed one Postgres database from the kickoff dataset and give the agent an in-memory, cutoff-aware view of one campaign and its cases.

## Requirements

### Requirement: Seed every dataset table
The seeder SHALL copy every table of every `dataset/*.sqlite` file into the Postgres schema `dataset`, keeping table names, column names, values and NULLs. It SHALL also load both request CSV files, `sample_output.csv`, the campaign briefs and the tables of `code/media_index/media_index.sqlite`.

#### Scenario: Row counts match the source
- **WHEN** the seeder finishes on a fresh database
- **THEN** each Postgres table has the same row count as its SQLite or CSV source, and a checksum table records the source file hashes

#### Scenario: Seeding is idempotent
- **WHEN** the seeder runs again with unchanged sources
- **THEN** it detects matching hashes and leaves the tables unchanged

### Requirement: Load one campaign into memory
The agent SHALL load, for one campaign, its brief, ads, peer ads, media facts, every case scope, delivery, outcome report, secondary report, ad limit, A/B arm and video segment, and every delivery referenced in its requests, with one round of queries per campaign.

#### Scenario: Case bundle is complete
- **WHEN** the agent builds the bundle for a case
- **THEN** the bundle holds every record joined to that case's scopes and every delivery ID named in the question

### Requirement: Mark visibility at the cutoff
Every dated record in a case bundle SHALL carry a flag that says whether it was published by the case's `as_of` date, counting the cutoff day as visible.

#### Scenario: Report published after the cutoff
- **WHEN** a report has `reported_on` later than `as_of`
- **THEN** the bundle marks it not visible and no metric uses it

### Requirement: Read SQLite without Docker
The loader SHALL read the same records directly from the SQLite files when Postgres is not configured, so the agent can run without Docker.

#### Scenario: Same output from both sources
- **WHEN** the agent runs once against Postgres and once against SQLite in replay mode
- **THEN** both runs write byte-identical `output.csv` files

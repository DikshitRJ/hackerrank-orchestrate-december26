# containerized-runtime Specification

## Purpose
Run the database, seeding, agent, evaluator and optional local models with Docker Compose so one command reproduces the submission.

## Requirements

### Requirement: One command reproduces the output
`docker compose up` with the default profile SHALL start Postgres, seed it, run the agent and the evaluator, and write `output.csv`, `code/evaluation/evaluation.md` and `code/evaluation/usage_report.md` to the host checkout.

#### Scenario: Fresh checkout
- **WHEN** a reviewer runs the documented command on a fresh checkout with the replay cache
- **THEN** the three files appear and the contract check passes

### Requirement: Configure model endpoints
The stack SHALL read the LLM and decision model endpoints, keys and model names from environment variables, support a host Ollama, an Ollama service in an optional profile, or cloud endpoints, and keep secrets out of images and files.

#### Scenario: README documents the run
- **WHEN** a reviewer opens `code/README.md`
- **THEN** it gives setup, the one command, replay versus live mode, the evaluator, model costs and sources of nondeterminism

#### Scenario: Missing key in live mode
- **WHEN** live mode starts without the LLM key
- **THEN** the agent stops with a message naming the missing variable

### Requirement: Keep Postgres state isolated
Postgres data SHALL live in a named volume, the seeder SHALL wait for the database health check, and the dataset schema SHALL be read-only for the agent's database role.

#### Scenario: Agent write attempt
- **WHEN** the agent role tries to change a table in the `dataset` schema
- **THEN** Postgres rejects the statement

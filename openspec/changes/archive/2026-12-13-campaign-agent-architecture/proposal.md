# Proposal

## Why

The challenge scores one `output.csv` with 500 campaign plans. A rule spike reproduced all 37 sample allocations exactly, so the reference plans come from deterministic rules. The agent must emulate those rules field by field, use models only where rules cannot decide, and stay reproducible and cheap in tokens.

## What Changes

- Add a Rust workspace under `code/` that builds the campaign agent, the media indexer, the seeder and the evaluator.
- Add a Docker Compose stack: Postgres seeded with every dataset table, the agent, the evaluator and an optional Ollama service.
- Store run logs, decision traces, model usage and evaluation verdicts in Postgres, and export them to files for `code.zip`.
- Resolve evidence, limits, and allocations deterministically. Use a three-tier cascade (rules, then the Laya decision model, then an OpenAI-compatible LLM through rig-core tools) for text that rules cannot classify.
- Index every image and video once with local gemma4 and answer creative requirements from that cache.
- Write narrative fields with the LLM from computed facts, validate every number and citation, and fall back to templates.
- Measure progress with a sample conformance score and a pair consistency check over the scored requests.

## Capabilities

### New Capabilities

- `campaign-data-store`: Seeding Postgres from the kickoff dataset and loading one campaign's records into memory with cutoff visibility.
- `evidence-resolution`: Choosing the authoritative outcome and secondary reports, the limit in force, and the metric status for each ad and scope.
- `request-constraints`: Turning request text and limit notes into typed constraints through the rules, Laya and LLM cascade.
- `budget-allocation`: Producing allocations and the unallocated amount under all caps, limits and allocation modes.
- `creative-analysis`: Media facts, creative requirement checks, video segment analysis, completed A/B findings and proposed tests.
- `plan-output`: Writing the eight output columns, the narrative text and the CSV file to the published contract.
- `run-observability`: Recording traces, decisions, model calls and token usage in Postgres, with replay and the usage report.
- `plan-evaluation`: Reviewing every plan for evidence, reasoning and decision, and writing one verdict per scored case.
- `containerized-runtime`: Running the whole pipeline with one Docker Compose command.

### Modified Capabilities

None. The project has no existing specs.

## Impact

- New code: `code/` Rust workspace, `code/docker/`, `docker-compose.yml`, `code/media_index/`.
- Replaces the Python starter stubs in `code/main.py` and `code/evaluation/main.py`.
- Dependencies: rig-core (latest), tokio, sqlx (Postgres), rusqlite, serde, csv, reqwest; Docker images for Postgres and Ollama; ffmpeg in the indexer image.
- External services: an OpenAI-compatible LLM endpoint and a systemone decision endpoint (local Ollama or cloud).

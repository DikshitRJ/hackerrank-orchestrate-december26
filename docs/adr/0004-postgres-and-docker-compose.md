# 0004. Postgres in Docker Compose for data, logs and evaluation

Date: 2026-12-13

## Status

Accepted

## Context

The user asked for a dockerized stack with Postgres seeded from every SQLite table, also used for logging and evaluation.

## Decision

- `docker-compose.yml` runs `postgres:18` with a named volume and a health check.
- Schemas: `dataset` (seeded, read-only to app roles), `run`, `cache`, `eval`.
- Roles: the owner seeds and migrates; `campaign_agent` writes rows in `run` and `cache`; `campaign_eval` writes rows in `eval`.
- App services (seed, agent, evaluate) run by default; media indexer in profile `index`; Ollama in `local-models`. Models default to the host Ollama.
- Loaders also read the SQLite files directly, so a reviewer can run without Docker.

## Consequences

- One command reproduces the run. Queries over traces and verdicts are plain SQL.
- Two data paths (Postgres and SQLite) must give identical bundles. A test enforces this (task #5).
- No staging or production servers: the product is a file. `development` integrates, `main` holds the submission.

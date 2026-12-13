# Production operations layer

## Why
The agent answers a fixed set of 500 requests once. A persistent marketing agent needs guardrails on real spend, a durable job queue, a review loop for its flags, monitoring, a test loop that learns from results, and media indexing at upload time.

## What changes
- A new crate `ca-ops` and a binary `campaign-ops` with one subcommand group per capability: `guard`, `queue`, `flags`, `monitor`, `bandit`, `media`.
- An `ops` schema in Postgres, created with idempotent SQL. It does not touch the `run`, `eval` or `cache` schemas.
- The submission path (`campaign-agent`, `output.csv`, the replay) does not change.

## Impact
- New code only: `code/crates/ops/`, `docs/PRODUCTION.md`, `docs/production/`, ADR 0005.
- No change to allocations, so `output.csv` stays byte-identical.

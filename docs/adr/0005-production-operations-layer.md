# 0005. A separate operations layer for production use

Date: 2026-12-13

Status: Accepted

## Context

The agent answers a fixed request set once. A persistent agent needs spend guardrails, a durable queue, a review loop, monitoring, learning from test results and media indexing at upload time. Adding these to the agent would put new code on the path that writes `output.csv`, and the replay would have to prove again that the plans did not change.

## Decision

Add a crate `ca-ops` with a binary `campaign-ops`. It reads `output.csv`, the trace files, the dataset and the media index. It writes only to an `ops` schema in Postgres, created with idempotent SQL. It does not import `ca-engine` or `ca-agent`. Each capability is one module with one SQL file and one test file.

## Consequences

- The submission path does not change. `output.csv` and the replay stay byte-identical.
- Each module can be built, tested and replaced on its own. Six modules were built in parallel without a merge conflict.
- The layer works on the agent's outputs after a run. It cannot stop a single bad allocation inside a run. The guard stops it before booking.
- The `ops` schema sits beside the `run`, `eval` and `cache` schemas. It is not managed by `sqlx::migrate!`, so its files must stay idempotent.

# ca-ops

Purpose: production operations around the agent. It reads `output.csv`, `code/traces/` and the dataset, and it writes only to the `ops` schema in Postgres.

Public interface: `campaign-ops <group> <command>`; the library modules `db`, `guard`, `queue`, `flags`, `monitor`, `bandit`, `media`.

Structure: one module and one `migrations/<module>.sql` per capability; `tests/<module>.rs` per module.

Rules:
- Never import `ca-engine` or `ca-agent`. This crate cannot change a plan.
- Tables go in the `ops` schema with `CREATE ... IF NOT EXISTS`.
- A test that needs Postgres skips when `DATABASE_URL` is unset, and uses unique keys so tests can run in parallel.
- Add no dependency that the workspace does not already have.

Tests: `cargo test -p ca-ops` (set `DATABASE_URL` for the database tests).

Docs: [docs/PRODUCTION.md](../../../docs/PRODUCTION.md), ADR 0005.

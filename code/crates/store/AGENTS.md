# ca-store

- Purpose: Postgres `run`, `eval`, `cache` schemas, run logging, record and replay.
- Public interface: `migrate`, `Store`, `ResponseCache`, `ModelRequest`, `StoreError`. Trace export comes in task #16.
- Structure: `migrations/` (SQL), `src/log.rs` (run logging), `src/cache.rs` (replay cache).
- Rules: Replay mode fails on a cache miss. Never store secrets. Never edit an applied migration: add a new one.
- Rules: Log the entries of one case one after another.
- Test: `DATABASE_URL=... cargo test -p ca-store`. The role must be able to create databases.
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)

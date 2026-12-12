# ca-store

- Purpose: Postgres `run`, `eval`, `cache` schemas, record and replay, trace export.
- Public interface: Migrations and the cache API (tasks #15, #16).
- Rules: Replay mode fails on a cache miss. Never store secrets.
- Test: `cargo test -p ca-store`
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)

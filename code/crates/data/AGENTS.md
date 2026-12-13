# ca-data

- Purpose: Dataset sources, loaders and cutoff-aware case bundles; the `seed` binary.
- Public interface: `SQLITE_SOURCES`, `sqlite_path`; later `CaseBundle` and the loader trait.
- Rules: Read-only on `dataset/`. Postgres and SQLite paths must give identical bundles.
- Test: `cargo test -p ca-data` (set `DATABASE_URL` for the Postgres test)
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)

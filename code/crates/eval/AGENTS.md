# ca-eval

- Purpose is to check submitted plans against the published contract and raw evidence.
- Run `evaluate --output output.csv` from the repository root with a seeded `DATABASE_URL`.
- Use `--run-id` to attach the verdicts to a specific run. The default selects the latest run with all requested cases.
- Use `--samples` to compare plans with the reference CSV. Sample comparison works without Postgres.
- Read [metrics.sql](src/metrics.sql) for report selection and delivery pooling.
- Use direct SQL. Keep this crate independent of `ca-engine` and `ca-spec`.
- Run `cargo test -p ca-eval` from `code/`.
- See [Testing](../../../docs/TESTING.md) for the CLI checks.

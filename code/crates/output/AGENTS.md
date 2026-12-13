# ca-output

Holds the output row and its JSON records. Use `read_csv` and `write_csv` for CSV streams.
Use `check_contract` for samples and `check_generated_contract` for generated output.
Generated metrics include spend and outcome count keys, with null for unknown values.

The sample round-trip test compares JSON values. It ignores object key order and treats `6.0` and `6` as equal.
It also treats omitted spend and outcome count keys in sample metrics as null.

Run `cargo test -p ca-output` from `code/`. See [CODEBASE](../../../docs/CODEBASE.md) for workspace context.

# ca-eval

- Purpose: Independent plan checks and the `evaluate` binary.
- Public interface: Verdicts and the report writer (task #20).
- Rules: Must not depend on `ca-engine` or `ca-spec`. Recompute with direct SQL.
- Test: `cargo test -p ca-eval`
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)

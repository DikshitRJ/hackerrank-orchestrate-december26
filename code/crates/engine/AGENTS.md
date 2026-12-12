# ca-engine

- Purpose: Evidence resolution, solver modes and analyses.
- Public interface: Pure functions from bundle and spec to facts and allocations (tasks #6 to #9).
- Rules: No I/O, no model calls. Ties break by metric, ad ID, scope ID.
- Test: `cargo test -p ca-engine`
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)

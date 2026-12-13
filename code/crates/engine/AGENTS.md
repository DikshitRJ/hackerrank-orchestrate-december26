# ca-engine

- Purpose: Evidence resolution, solver modes and analyses.
- Public interface: Pure functions from bundle and spec to facts and allocations (tasks #6 to #9).
- Solver modes (`solve.rs`), chosen by the spec:
  - `Greedy`: fill pairs by efficiency up to every cap.
  - `OneBlock`: book at most one indivisible block.
  - `FullBudgetAlternative`: the reservation with the highest positive net value.
  - `FixedOptions`: the legal combination of signed booking options with the most projected outcomes. Each option is bought once, and a bundle never joins a standalone buy. The combination must fit the budget and the scope and ad caps, and meet the combined limit and any per-market cap.
- Rules: No I/O, no model calls. Ties break by metric, ad ID, scope ID.
- Test: `cargo test -p ca-engine`
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)

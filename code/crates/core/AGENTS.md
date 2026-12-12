# ca-core

- Purpose: Shared config, errors, rounding, tracing setup.
- Public interface: `Config`, `Endpoint`, `ModelMode`, `Error`, `Result`, `num::round2`, `init_tracing`.
- Rules: No dependency on other workspace crates. No I/O except reading the environment.
- Test: `cargo test -p ca-core`
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)

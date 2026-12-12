# code/

Purpose: the submission code, a Cargo workspace.

- Public interface: the four binaries `seed`, `build-media-index`, `campaign-agent`, `evaluate`.
- Structure: `crates/<name>/` per concern; `docker/` for the image and Postgres init; `evaluation/` for generated reports.
- Rules: no I/O in `ca-engine`; `ca-eval` never depends on `ca-engine` or `ca-spec`; no secrets in code or logs.
- Test: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`.
- Docs: [CODEBASE](../docs/CODEBASE.md), [ARCHITECTURE](../docs/ARCHITECTURE.md), [ADR 0002](../docs/adr/0002-rust-and-rig.md).

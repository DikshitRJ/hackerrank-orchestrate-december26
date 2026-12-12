# Agent guide

## Commands

| Goal | Command |
|---|---|
| Build | `cd code && cargo build --workspace` |
| Check all | `cd code && cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` |
| Database | `docker compose up -d --wait postgres` |
| Full stack | `docker compose up` |
| Board | `tf board` |
| Start a task | `tf start <issue>` |
| Finish a task | `tf finish` |

## Rules

1. Never edit `dataset/`. Never edit `output.csv` by hand: fix the code and rerun.
2. Code computes every number. Models classify text only.
3. Keep `ca-eval` independent of `ca-engine`.
4. Use `as_of` as the cutoff for every record. The cutoff day counts.
5. Round output values with `ca_core::num::round2`.
6. Keep secrets in `.env`. Never log keys.
7. Append each user turn to the root `log.txt` (format in the root `AGENTS.md`).
8. Run slow jobs with `tf task <name> -- <command>`.

## Read first

[IDEA.md](IDEA.md), [ARCHITECTURE.md](ARCHITECTURE.md), [CODEBASE.md](CODEBASE.md), [TESTING.md](TESTING.md), [CONTRIBUTING.md](CONTRIBUTING.md).

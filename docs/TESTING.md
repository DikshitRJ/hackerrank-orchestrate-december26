# Testing

## Strategy

- Test first. Each task adds the failing test for its spec scenarios, then the code.
- Integration tests use the real `dataset/` files. No mocks of the data.
- Model calls in tests use recorded responses (replay). No network in CI.
- The sample plans are the regression gate: 37/37 allocations and 270/270 metric rows.

```mermaid
flowchart LR
    U["Unit tests: per crate"] --> I["Integration tests: crates/*/tests against dataset/"]
    I --> S["Sample gate: 37 sample plans"]
    S --> E["evaluate on the 500 scored plans"]
    E --> L["Live run: docker compose up"]
```

## Commands

| Goal | Command (from `code/`) |
|---|---|
| Format check | `cargo fmt --all --check` |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| All tests | `cargo test --workspace` |
| Tests with Postgres | `DATABASE_URL=postgres://campaign:campaign@localhost:5432/campaign cargo test --workspace` |
| One crate | `cargo test -p ca-output` |

Start Postgres first for the database tests: `docker compose up -d --wait postgres` (repository root). Without `DATABASE_URL`, the Postgres test prints a skip note and passes.

## Layout

- Unit tests: `#[cfg(test)] mod tests` in the source file.
- Integration tests: `code/crates/<crate>/tests/*.rs`.
- Fixtures: the `dataset/` folder, read through `CARGO_MANIFEST_DIR/../../../dataset`.

## Scenario map

Specs: `openspec/specs/` (from the archived change `openspec/changes/archive/2026-12-13-campaign-agent-architecture/`).

| Capability | Scenario | Test |
|---|---|---|
| plan-output | Contract check (header) | `ca-output/tests/contract_header.rs` |
| evidence-resolution | Half-even rounding | `ca-core/src/num.rs` `ties_go_to_even_like_python` |
| campaign-data-store | Row counts match the source (SQLite side) | `ca-data/tests/sources.rs` |
| containerized-runtime | Missing key in live mode | `ca-core/src/config.rs` `missing_key_in_live_mode_names_the_variable` |
| budget-allocation | Sample allocations | task #7 |
| evidence-resolution | Other scenarios | tasks #6 and #8 |
| request-constraints | Unfamiliar limit wording, Low Laya confidence (client, batching and threshold only) | `ca-decide/tests/client.rs` |
| request-constraints | All scenarios end to end | tasks #10 and #12 |
| creative-analysis | Unchanged asset is skipped | `ca-media/tests/index.rs` `indexes_then_skips_unchanged_assets` |
| creative-analysis | Index every media asset once (scan, frame plan) | `ca-media/tests/index.rs`, `ca-media/src/plan.rs` |
| creative-analysis | Other scenarios | tasks #9 and #14 |
| creative-analysis | Video checks see each frame's on-screen text | `ca-agent/tests/agent.rs` `video_frames_carry_their_on_screen_text` |
| creative-analysis | A close comparison settles only when three phrasings agree | `ca-agent/src/constraints.rs` `a_close_call_settles_only_when_every_phrasing_agrees` |
| request-constraints | An exclusion needs a restricting sentence and no bare count of one | `ca-agent/src/constraints.rs` `only_a_restricting_sentence_grounds_an_exclusion` |
| request-constraints | An extracted cap or count must state its number | `ca-agent/src/extract.rs` `a_number_must_be_stated_in_the_quote` |
| run-observability | Decision trace for a case | `ca-store/tests/store.rs` `logs_a_case_and_reads_it_back` |
| run-observability | Reproduce the submission (cache) | `ca-store/tests/store.rs` `replay_returns_recorded_bytes_and_fails_on_a_miss` |
| run-observability | Export traces and usage | task #16 |
| plan-evaluation | All scenarios | task #20 |

Each task adds its rows here when it lands.

## CI

```mermaid
flowchart LR
    P["push / pull_request, any branch"] --> Q["Phase 1: fmt, clippy, build, compose config"]
    Q --> T["Phase 2: cargo test with postgres:18"]
    Q & T --> G{"ci gate"}
    G -->|both pass| OK["green tick"]
```

## Evaluator

Run the sample gate from the repository root.

```sh
cargo run --manifest-path code/Cargo.toml -p ca-eval --bin evaluate -- \
  --samples --output dataset/sample_output.csv --report /tmp/sample-evaluation.md
```

The integration tests check the 37 reference verdicts and reject an injected budget error. The scored run needs a seeded Postgres database.

```sh
cargo run --manifest-path code/Cargo.toml -p ca-eval --bin evaluate -- \
  --output output.csv --traces code/traces
```

Read `code/evaluation/evaluation.md` for the findings. The report includes one verdict per expected request, including missing output rows. Use `--run-id` to record the findings under a specific run.

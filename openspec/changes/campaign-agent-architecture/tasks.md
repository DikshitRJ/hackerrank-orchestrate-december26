# Tasks
<!-- gh-tracking:#25 -->

## 1. Foundation

- [x] 1.1 [build] Create the `code/` Cargo workspace with the crates from design D2, rust-toolchain, rustfmt and clippy config, and remove the Python starter stubs; verify `cargo build --workspace` and `cargo clippy --workspace -- -D warnings` pass (importance: 2) <!-- gh:#1 -->
- [x] 1.2 [ci] Add a GitHub Actions workflow on all branches with phase 1 (fmt, clippy, build) and phase 2 (tests with a Postgres service); verify both jobs go green on the PR (importance: 2) (depends: 1.1) <!-- gh:#2 -->
- [x] 1.3 [build] Add `docker-compose.yml` with the `postgres` service (named volume, health check, agent and evaluator roles) and a multi-stage Rust Dockerfile; verify `docker compose up postgres` turns healthy and both roles exist (importance: 3) (depends: 1.1) <!-- gh:#3 -->

## 2. Data store

- [x] 2.1 [feat] Implement the `seed` binary that copies every SQLite table, both request CSVs, `sample_output.csv`, the briefs and the `media_index.sqlite` tables into schema `dataset` with source checksums; verify an integration test compares every row count and a second run changes nothing (importance: 4) (depends: 1.3) <!-- gh:#4 -->
- [x] 2.2 [feat] Implement the `data` crate loaders for Postgres and SQLite and the `CaseBundle` with cutoff visibility flags; verify tests show case_01 bundle completeness and identical bundles from both sources (importance: 4) (depends: 2.1) <!-- gh:#5 -->

## 3. Engine

- [x] 3.1 [feat] Implement evidence resolution (eligible scopes, outcome precedence, distractor rows, metric statuses, every secondary check, cohort bounds, delivery pooling, remaining capacity, contribution unit values, limit in force) with tests for every `evidence-resolution` scenario using case_37, case_59, case_62, case_63, case_85, case_429, case_642 and case_643 (importance: 5) (depends: 2.2) <!-- gh:#6 -->
- [ ] 3.2 [feat] Implement the greedy solver with scope caps, ad limits and budget reconciliation; verify an integration test matches all 37 sample allocations and unallocated amounts (importance: 5) (depends: 3.1) <!-- gh:#7 -->
- [x] 3.3 [feat] Add solver modes for indivisible blocks, full-budget alternatives with contribution and incentive, shared caps, minimum outcomes and rollout-then-test; verify tests on case_59, case_63, case_82, case_139 and case_636/637 (importance: 5) (depends: 3.2, 4.1) <!-- gh:#8 -->
- [ ] 3.4 [feat] Implement A/B analysis with arm pooling and element isolation, asked figures, test cost, sample size and timing, slot options, reference-delivery comparability, and video segment rates; verify tests on case_32, case_34, case_41 and case_636/637 (importance: 4) (depends: 3.1) <!-- gh:#9 -->

## 4. Request constraints

- [x] 4.1 [feat] Implement `CaseSpec`, rule parsers for the 11 request templates and known limit-note phrasings, and the unconsumed-fact check; verify a test reports the share of scored requests with every fact bound and lists the leftovers (importance: 5) (depends: 2.2) <!-- gh:#10 -->
- [x] 4.2 [feat] Implement the systemone `DecisionClient` with batched questions, caching hooks and a threshold calibration command; verify tests against a mock server and a calibration report on rule-labelled items (importance: 3) (depends: 1.1) <!-- gh:#11 -->
- [ ] 4.3 [feat] Wire the rules, Laya and LLM cascade with rig tools (read-only data and math tools, `propose_constraint`, `exclude_pair`) and proposal validation; verify replayed tests where Laya and LLM tiers each resolve a case and an invalid proposal is rejected (importance: 4) (depends: 3.3, 4.1, 4.2, 6.1) <!-- gh:#12 -->

## 5. Media

- [ ] 5.1 [feat] Implement `build-media-index` with ffmpeg frames at segment boundaries and every second and gemma4 descriptions with on-screen text, stored in `code/media_index/media_index.sqlite` keyed by path and hash; verify all 88 assets have facts and a rerun makes no model calls (importance: 4) (depends: 1.1) <!-- gh:#13 -->
- [x] 5.2 [feat] Implement creative requirement checks on the media as served (signed crops included), language checks, targeted questions, multiple frames and majority vote; verify case_78 excludes the black shoe ad, case_236 excludes the text-only ad and case_638/639 differ on the crop (importance: 4) (depends: 4.1, 5.1) <!-- gh:#14 -->

## 6. Observability

- [x] 6.1 [feat] Implement the `store` crate with `run`, `eval` and `cache` schema migrations, decision, tool and model-call logging, and record and replay of model responses; verify a replay cache miss fails and a cache hit returns the recorded bytes (importance: 4) (depends: 2.1) <!-- gh:#15 -->
- [x] 6.2 [feat] Export per-case JSON traces to `code/traces/` and generate `evaluation/usage_report.md` from the `run` schema; verify report totals equal the SQL sums for the run (importance: 3) (depends: 6.1) <!-- gh:#16 -->

## 7. Output and narrative

- [x] 7.1 [feat] Implement the `output` crate with contract types that follow sample conventions, the CSV writer and a Rust contract checker; verify `sample_output.csv` parses and re-serialises unchanged (importance: 4) (depends: 1.1) <!-- gh:#17 -->
- [x] 7.2 [feat] Implement the fact pack, the rig narrative writer, number, citation and sub-question validators, and template fallback; verify an invented number is rejected and the template output passes the contract check (importance: 4) (depends: 3.4, 6.1, 7.1) <!-- gh:#18 -->
- [ ] 7.3 [feat] Implement the `campaign-agent` binary with the per-campaign loop, concurrency limits, and live and replay modes; verify the sample run writes 37 contract-valid rows and two replay runs are byte-identical (importance: 5) (depends: 3.3, 3.4, 4.3, 5.2, 6.2, 7.2) <!-- gh:#19 -->

## 8. Evaluation

- [x] 8.1 [feat] Implement the `evaluate` binary with independent SQL recompute, Evidence, Reasoning and Decision checks, sample conformance, pair consistency and `evaluation/evaluation.md`; verify an injected faulty plan gets FAIL and a full run gives 500 verdicts (importance: 4) (depends: 2.1, 6.1, 7.1) <!-- gh:#20 -->
- [x] 8.2 [test] Add the adversarial review harness that has an LLM solve sampled scored cases per template from raw dumps and reports disagreements with the engine; verify it writes a diff report for at least two cases per template (importance: 3) (depends: 7.3) <!-- gh:#21 -->

## 9. Integration and delivery

- [x] 9.1 [build] Add the `seed`, `agent`, `evaluate`, `media-index` and optional `ollama` compose services with host Ollama by default; verify `docker compose up` on a fresh checkout writes `output.csv`, `evaluation.md` and `usage_report.md` (importance: 3) (depends: 7.3, 8.1) <!-- gh:#22 -->
- [x] 9.2 [docs] Write the solution README (setup, one command, comparison use, evaluator, nondeterminism, cost), module AGENTS.md files and `docs/`; verify the documented commands run as written (importance: 3) (depends: 9.1) <!-- gh:#23 -->
- [x] 9.3 [chore] Run the full scored set, the evaluator and the usage report, and add packaging scripts for `code.zip` and `chat_transcript.zip`; verify the contract check passes on 500 rows and both archives list the required entries (importance: 4) (depends: 9.2) <!-- gh:#24 -->

## Workflow follow-up

- Archive the change after the last task merges.

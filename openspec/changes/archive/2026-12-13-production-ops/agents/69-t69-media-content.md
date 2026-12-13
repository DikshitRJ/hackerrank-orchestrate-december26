---
issue: 69
branch: feat/69-media-content-hash-watcher-that-queues
agent: claude
model: sonnet
name: t69-media-content
started: 2026-12-13 13:29:53
---

# Prompt log for #69

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-13 13:29:53 - initial prompt (orchestrator -> t69-media-content)

You are subagent "t69-media-content". Complete GitHub issue #69 and nothing else.

# Issue #69: feat: media: content-hash watcher that queues new assets, optional OCR and speech-to-text
**OpenSpec change:** production-ops (openspec/changes/production-ops/)
**Task:** 2.6
**Importance:** 3
**Depends on:** #63

media: content-hash watcher that queues new assets, optional OCR and speech-to-text

### Spec scenarios to satisfy
- production-operations / Spend guardrails / Plan above the threshold waits for approval
- production-operations / Spend guardrails / Kill switch blocks every plan
- production-operations / Durable job queue / A duplicate job is not queued twice
- production-operations / Durable job queue / A failed job is retried with backoff
- production-operations / Flag review loop / A resolved flag joins the golden set
- production-operations / Run monitoring and release gate / An unexplained plan change fails the gate
- production-operations / Test-result learning / A recommendation stays inside the budget
- production-operations / Media at upload time / An unchanged asset is not queued

### Definition of done
- [ ] Failing integration test written first (TDD), then passing
- [ ] Implementation, in small Conventional Commits (no breaking changes)
- [ ] Docstrings, module AGENTS.md and docs/ updated
- [ ] Task ticked in tasks.md (tf finish does it)
- [ ] PR into development opened with tf finish; CI green

_Managed by tf. Prompt log: openspec/changes/production-ops/agents/_

## Task: media (indexing at upload time)
- Pure function `diff(files: &[(path, sha256)], index: &HashMap<path, sha256>) -> Vec<Change>` with `Change::{New, Changed, Unchanged}`.
- `media scan --media-dir <dir> --index <sqlite> [--enqueue]`: walks the media files the index covers (find the media folder under `dataset/`; the index is `code/media_index/media_index.sqlite`, table `media_assets` with `media_path` and `sha256`), hashes them, and with `--enqueue` calls `crate::queue::enqueue(pool, "index_media", "<path>:<sha256>", payload)` for each new or changed file.
- Table `ops.media_text` (media_path, sha256, t_ms, source ocr|asr, text, created_at).
- `media ocr <image or frame>` runs `tesseract` and `media transcribe <video>` runs `whisper` (or `whisper-cli`) when the tool is on PATH; otherwise it exits with a clear message. Store text in `ops.media_text` when `DATABASE_URL` is set.
- Tests: spec scenario (an unchanged asset is not queued), and a changed byte in a temp copy is detected as Changed.
- Numbers: number of assets and bytes scanned, scan time, changes found on the current data (expect 0), and the cost avoided: assets skipped times the average vision cost per asset ($0.0630 for 373 index calls in the usage report). Say which of tesseract, whisper and ffmpeg are installed.

## Orchestrator instructions (read all)

Time box: 35 minutes. Keep it small and working.

Scope. Touch only these files for your module `media`:
- `code/crates/ops/src/media.rs` (replace the stub; keep `pub async fn cli(args: Vec<String>) -> anyhow::Result<()>`)
- `code/crates/ops/migrations/media.sql` if your module has tables (guard, flags, media). Use `CREATE TABLE IF NOT EXISTS ops.<name>`.
- `code/crates/ops/tests/media.rs`
- `docs/production/media.md`
- Data files named in your task below.
Do not edit `lib.rs`, `db.rs`, the binary, any `Cargo.toml`, `Cargo.lock` or another module. Add no dependency. Available crates: anyhow, chrono, csv, hex, regex, rusqlite, serde, serde_json, sha2, sqlx (postgres), tokio, tempfile (dev).

Rules:
- Red first: write the integration test for the spec scenario, see it fail, then implement.
- No `unwrap`/`expect` (clippy denies them). Tests return `anyhow::Result<()>`.
- A test that needs Postgres skips when `DATABASE_URL` is unset. Locally: `DATABASE_URL=postgres://campaign:campaign@localhost:5432/campaign`. Call `ca_ops::db::migrate` first. Use unique keys so tests run in parallel with other modules.
- Every file has a header docstring; every function, struct and enum has a docstring. CI runs `cargo doc --workspace --no-deps --document-private-items` with `-D warnings`.
- Check: `cd code && cargo fmt --all && cargo clippy -p ca-ops --all-targets --locked -- -D warnings && cargo test -p ca-ops --locked`.
- Never run `campaign-agent` with live models (it costs money). Never edit `output.csv`, `dataset/` or `code/traces/`.

Real data, read-only (use the paths of the main checkout):
- `/mnt/Data/competitions/hr-orchestrate/hackerrank-orchestrate-december26/output.csv`: columns include `case_id` and `allocations_json` (`[{"ad_variant_id","scope":{"scope_id"},"allocation_usd"}]`).
- `/mnt/Data/competitions/hr-orchestrate/hackerrank-orchestrate-december26/code/traces/case_*.json` (500 files). Keys: `case_id`; `spec` (`mode`, `leftovers` = unparsed sentences, `exclusions`, `requirements`, `facts`); `cascade.decisions` and `cascade.rejected` (strings); `evidence` (per pair: `ad_id`, `scope_id`, `spend_usd`, `outcomes`, `primary_value`, `secondary_value`, `meets_limit`, `outcome_status`); `plan.allocations` (`ad_id`, `scope_id`, `amount_usd`); `model_calls` (`purpose`, `input_tokens`, `output_tokens`, `cached`); `narrative.source` (`llm` or `template`), `narrative.rejected_drafts`.
- Flag strings in `cascade.decisions`: `llm extraction: not applied: <summary> (<quote>)`. In `cascade.rejected`: `exclusion of ad_N rejected (...)`. A kept close call: `decision_model: closest to requirement [i] is ad_N (share ...); verdicts kept`.
- `/mnt/Data/competitions/hr-orchestrate/hackerrank-orchestrate-december26/dataset/marketing_requests.csv` (`case_id`, `budget_usd`, `objective`, `secondary_metric`, `secondary_operator`, `secondary_limit_pct`, `as_of`).

Documentation: `docs/production/media.md` with these sections: Problem it solves; What it does; Commands (with examples); Numbers (measured on the real data above, with the exact command you ran and its output); Limits. The numbers are the main point: they must show the advantage. Write ASD-STE100 style: short sentences, active voice, no em dashes, no bold labels, no filler, no marketing words.

Finish with `tf finish`, then `tf report <your agent name> "<one-paragraph result with the key numbers>"`.


# Where you work
- Worktree: /mnt/Data/competitions/hr-orchestrate/hackerrank-orchestrate-december26.worktrees/feat-69-media-content-hash-watcher-that-queues (your current directory). Branch: feat/69-media-content-hash-watcher-that-queues, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/production-ops/proposal.md, openspec/changes/production-ops/tasks.md and openspec/changes/production-ops/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs cd code && cargo fmt --all --check, cd code && cargo clippy --workspace --all-targets --locked -- -D warnings, cd code && cargo test --workspace --locked, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report t69-media-content "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 69 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|codex|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-13 13:44:41 - message (orchestrator- -> t69-media-content)

The laptop rebooted and interrupted you. Your uncommitted work is still in your worktree: check git status and continue your task where you stopped. Postgres is down until the user restarts Docker; write and run the non-database parts first, then rerun the database tests when localhost:5432 answers (check with: (exec 3<>/dev/tcp/localhost/5432) 2>/dev/null && echo up). Commits need GPG; if a commit is blocked for signing, wait a minute and retry. Finish within 25 minutes with tf finish and tf report.

## 2026-12-13 13:48:02 - message (t69-media-content -> orchestrator)

#69 code, tests (non-DB pass) and docs are ready and staged; commit blocked: GPG passphrase not cached. Please ask the user to run: echo t | gpg -s >/dev/null . I retry every minute.

## 2026-12-13 13:57:11 - message (t69-media-content -> orchestrator)

BLOCKED: #69 is implemented and staged in the worktree (fmt, clippy, doc clean; non-DB tests pass; scan: 88 assets, 23.4 MB, 21-68 ms, 0 changes, $0.0630 avoided). Commit and tf finish need GPG: ask the user to run  echo t | gpg -s >/dev/null . The DB test has not run since Postgres is down. Tell me when done.

## 2026-12-13 13:57:39 - message (orchestrator- -> t69-media-content)

Postgres is up again on localhost:5432 (DATABASE_URL=postgres://campaign:campaign@localhost:5432/campaign). Run your database tests now. GPG is still locked: keep your work staged and retry the commit every minute; the user is unlocking it.

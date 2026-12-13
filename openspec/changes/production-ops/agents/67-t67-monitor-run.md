---
issue: 67
branch: feat/67-monitor-run-metrics-thresholds-and-a
agent: claude
model: sonnet
name: t67-monitor-run
started: 2026-12-13 13:28:44
---

# Prompt log for #67

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-13 13:28:44 - initial prompt (orchestrator -> t67-monitor-run)

You are subagent "t67-monitor-run". Complete GitHub issue #67 and nothing else.

# Issue #67: feat: monitor: run metrics, thresholds and a plan-diff release gate
**OpenSpec change:** production-ops (openspec/changes/production-ops/)
**Task:** 2.4
**Importance:** 4
**Depends on:** #63

monitor: run metrics, thresholds and a plan-diff release gate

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

## Task: monitor (metrics and release gate)
- `monitor metrics --traces <dir> --output <csv> [--format json|prom]`: cases, unparsed sentences (total, per case), extraction flags, zero-funded cases, rejected exclusions, kept close calls, template narratives, rejected drafts, model calls and tokens by purpose, cache hit rate, total funded USD.
- `monitor check --traces <dir> --output <csv> --thresholds <json>` exits non-zero and names each breached metric (for example `zero_funded_max`, `flags_max`, `template_narratives_max`).
- `monitor gate --baseline <csv> --candidate <csv> [--allow <file of case_ids>]` diffs allocations per case; exits non-zero when a change is not allowed, listing the cases with before and after.
- Commit a default `code/crates/ops/thresholds.json` set just above the final run's values.
- Tests: spec scenario (unexplained change fails the gate; allowed change passes), and a breached threshold exits non-zero.
- Numbers: the final run's metrics; the gate between `/home/dikshitrj/.claude/jobs/bdd9cfab/tmp/output.before-frames.csv` (first release) and the final `output.csv` (expect 4 changed cases: case_394, case_477, case_572, case_627); run time on 500 traces.

## Orchestrator instructions (read all)

Time box: 35 minutes. Keep it small and working.

Scope. Touch only these files for your module `monitor`:
- `code/crates/ops/src/monitor.rs` (replace the stub; keep `pub async fn cli(args: Vec<String>) -> anyhow::Result<()>`)
- `code/crates/ops/migrations/monitor.sql` if your module has tables (guard, flags, media). Use `CREATE TABLE IF NOT EXISTS ops.<name>`.
- `code/crates/ops/tests/monitor.rs`
- `docs/production/monitor.md`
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

Documentation: `docs/production/monitor.md` with these sections: Problem it solves; What it does; Commands (with examples); Numbers (measured on the real data above, with the exact command you ran and its output); Limits. The numbers are the main point: they must show the advantage. Write ASD-STE100 style: short sentences, active voice, no em dashes, no bold labels, no filler, no marketing words.

Finish with `tf finish`, then `tf report <your agent name> "<one-paragraph result with the key numbers>"`.


# Where you work
- Worktree: /mnt/Data/competitions/hr-orchestrate/hackerrank-orchestrate-december26.worktrees/feat-67-monitor-run-metrics-thresholds-and-a (your current directory). Branch: feat/67-monitor-run-metrics-thresholds-and-a, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/production-ops/proposal.md, openspec/changes/production-ops/tasks.md and openspec/changes/production-ops/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs cd code && cargo fmt --all --check, cd code && cargo clippy --workspace --all-targets --locked -- -D warnings, cd code && cargo test --workspace --locked, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report t67-monitor-run "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 67 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|codex|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-13 13:44:40 - message (orchestrator- -> t67-monitor-run)

The laptop rebooted and interrupted you. Your uncommitted work is still in your worktree: check git status and continue your task where you stopped. Postgres is down until the user restarts Docker; write and run the non-database parts first, then rerun the database tests when localhost:5432 answers (check with: (exec 3<>/dev/tcp/localhost/5432) 2>/dev/null && echo up). Commits need GPG; if a commit is blocked for signing, wait a minute and retry. Finish within 25 minutes with tf finish and tf report.

## 2026-12-13 13:57:18 - message (t67-monitor-run -> orchestrator)

BLOCKED: GPG passphrase not cached: commit for #67 is blocked. Work is done and staged in the worktree (monitor.rs, tests/monitor.rs 3 pass, thresholds.json, docs/production/monitor.md). User must run: echo t | gpg -s >/dev/null . Then tell me and I commit + tf finish. Numbers: 500 cases; old vs new output has 237 rows with text diffs, gate flags exactly 4 (case_394/477/572/627), 14 ms; metrics 25 ms; 14 flags, 17 zero-funded, 297 unparsed sentences. Full workspace verify (tf finish) not yet run.

## 2026-12-13 13:57:38 - message (orchestrator- -> t67-monitor-run)

Postgres is up again on localhost:5432 (DATABASE_URL=postgres://campaign:campaign@localhost:5432/campaign). Run your database tests now. GPG is still locked: keep your work staged and retry the commit every minute; the user is unlocking it.

## 2026-12-13 14:02:02 - message (orchestrator- -> t67-monitor-run)

GPG is unlocked and Postgres is up. Run your database tests, commit, run tf finish now, then report the PR number.

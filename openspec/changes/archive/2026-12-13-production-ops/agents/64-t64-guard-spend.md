---
issue: 64
branch: feat/64-guard-spend-policy-approval-queue-dry
agent: claude
model: sonnet
name: t64-guard-spend
started: 2026-12-13 13:27:16
---

# Prompt log for #64

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-13 13:27:16 - initial prompt (orchestrator -> t64-guard-spend)

You are subagent "t64-guard-spend". Complete GitHub issue #64 and nothing else.

# Issue #64: feat: guard: spend policy, approval queue, dry run and kill switch
**OpenSpec change:** production-ops (openspec/changes/production-ops/)
**Task:** 2.1
**Importance:** 5
**Depends on:** #63

guard: spend policy, approval queue, dry run and kill switch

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

## Task: guard (spend guardrails)
- Pure function `evaluate(plan, budget_usd, policy, kill_switch) -> Verdict` with `Verdict::{Bookable, NeedsApproval(String), Blocked(String)}`. Blocked: kill switch on, total above budget, any amount negative, any single ad above `max_share_per_ad` of the budget. NeedsApproval: total above `approval_threshold_usd`. Policy is JSON (`max_share_per_ad`, `approval_threshold_usd`) with a default.
- Kill switch: env `OPS_KILL_SWITCH=1` or the file named by `OPS_KILL_SWITCH_FILE` exists.
- Table `ops.approvals` (id, case_id, plan JSONB, total_usd, status pending|approved|rejected|blocked|bookable, reason, decided_by, created_at, decided_at), unique open row per case_id.
- Commands: `guard check --output <csv> --requests <csv> [--policy <json>] [--dry-run]` (dry run prints a summary and writes nothing), `guard list [--status s]`, `guard approve <id> --by <name>`, `guard reject <id> --by <name> --reason <text>`.
- Tests: the two spec scenarios (threshold to pending; kill switch blocks all), plus an overspend plan is blocked.
- Numbers: on the 500 final plans, the distribution of totals and budget use; how many plans need approval at thresholds $100, $125 and $150; how many are blocked (expect 0); how many a kill switch blocks (500).

## Orchestrator instructions (read all)

Time box: 35 minutes. Keep it small and working.

Scope. Touch only these files for your module `guard`:
- `code/crates/ops/src/guard.rs` (replace the stub; keep `pub async fn cli(args: Vec<String>) -> anyhow::Result<()>`)
- `code/crates/ops/migrations/guard.sql` if your module has tables (guard, flags, media). Use `CREATE TABLE IF NOT EXISTS ops.<name>`.
- `code/crates/ops/tests/guard.rs`
- `docs/production/guard.md`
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

Documentation: `docs/production/guard.md` with these sections: Problem it solves; What it does; Commands (with examples); Numbers (measured on the real data above, with the exact command you ran and its output); Limits. The numbers are the main point: they must show the advantage. Write ASD-STE100 style: short sentences, active voice, no em dashes, no bold labels, no filler, no marketing words.

Finish with `tf finish`, then `tf report <your agent name> "<one-paragraph result with the key numbers>"`.


# Where you work
- Worktree: /mnt/Data/competitions/hr-orchestrate/hackerrank-orchestrate-december26.worktrees/feat-64-guard-spend-policy-approval-queue-dry (your current directory). Branch: feat/64-guard-spend-policy-approval-queue-dry, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/production-ops/proposal.md, openspec/changes/production-ops/tasks.md and openspec/changes/production-ops/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs cd code && cargo fmt --all --check, cd code && cargo clippy --workspace --all-targets --locked -- -D warnings, cd code && cargo test --workspace --locked, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report t64-guard-spend "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 64 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|codex|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-13 13:44:38 - message (orchestrator- -> t64-guard-spend)

The laptop rebooted and interrupted you. Your uncommitted work is still in your worktree: check git status and continue your task where you stopped. Postgres is down until the user restarts Docker; write and run the non-database parts first, then rerun the database tests when localhost:5432 answers (check with: (exec 3<>/dev/tcp/localhost/5432) 2>/dev/null && echo up). Commits need GPG; if a commit is blocked for signing, wait a minute and retry. Finish within 25 minutes with tf finish and tf report.

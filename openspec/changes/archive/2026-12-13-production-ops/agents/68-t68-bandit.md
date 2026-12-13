---
issue: 68
branch: feat/68-bandit-thompson-sampling-budget
agent: claude
model: sonnet
name: t68-bandit
started: 2026-12-13 13:29:16
---

# Prompt log for #68

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-13 13:29:16 - initial prompt (orchestrator -> t68-bandit)

You are subagent "t68-bandit". Complete GitHub issue #68 and nothing else.

# Issue #68: feat: bandit: Thompson-sampling budget recommendation under guard limits
**OpenSpec change:** production-ops (openspec/changes/production-ops/)
**Task:** 2.5
**Importance:** 3
**Depends on:** #63

bandit: Thompson-sampling budget recommendation under guard limits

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

## Task: bandit (learning from test results)
- Model outcomes per dollar per (ad, scope) as Gamma-Poisson: rate ~ Gamma(a0 + outcomes, b0 + spend_usd). Only pairs with `meets_limit == true` and confirmed outcomes are eligible.
- Own seeded RNG (splitmix64 or xorshift) and Marsaglia-Tsang gamma sampling. Same seed gives the same result.
- `bandit recommend --traces <dir> --requests <csv> --case <id> [--seed 7] [--samples 4000] [--explore 0.2]`: P(best) per eligible pair, and a split of the budget: the agent's greedy plan keeps (1 - explore), and explore is split by P(best) among the others. Whole dollars, total at most the budget. Print it next to the agent's plan. It never writes output.csv.
- Tests: spec scenario (amounts add up to at most the budget; same seed, same result), and an ad with far more outcomes per dollar gets P(best) near 1.
- Numbers on the 500 traces: how many cases have at least two eligible pairs; in how many the greedy pick has P(best) below 0.8 (an uncertain winner); a simulation over 20 rounds with true rates set to the observed rates: cumulative outcomes of always-greedy vs Thompson sampling, and how often greedy locks on a pair that is not the true best when the first rates are noisy (sample each round's outcomes from Poisson). Seed it and report the seed.

## Orchestrator instructions (read all)

Time box: 35 minutes. Keep it small and working.

Scope. Touch only these files for your module `bandit`:
- `code/crates/ops/src/bandit.rs` (replace the stub; keep `pub async fn cli(args: Vec<String>) -> anyhow::Result<()>`)
- `code/crates/ops/migrations/bandit.sql` if your module has tables (guard, flags, media). Use `CREATE TABLE IF NOT EXISTS ops.<name>`.
- `code/crates/ops/tests/bandit.rs`
- `docs/production/bandit.md`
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

Documentation: `docs/production/bandit.md` with these sections: Problem it solves; What it does; Commands (with examples); Numbers (measured on the real data above, with the exact command you ran and its output); Limits. The numbers are the main point: they must show the advantage. Write ASD-STE100 style: short sentences, active voice, no em dashes, no bold labels, no filler, no marketing words.

Finish with `tf finish`, then `tf report <your agent name> "<one-paragraph result with the key numbers>"`.


# Where you work
- Worktree: /mnt/Data/competitions/hr-orchestrate/hackerrank-orchestrate-december26.worktrees/feat-68-bandit-thompson-sampling-budget (your current directory). Branch: feat/68-bandit-thompson-sampling-budget, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/production-ops/proposal.md, openspec/changes/production-ops/tasks.md and openspec/changes/production-ops/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs cd code && cargo fmt --all --check, cd code && cargo clippy --workspace --all-targets --locked -- -D warnings, cd code && cargo test --workspace --locked, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report t68-bandit "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 68 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|codex|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-13 13:44:40 - message (orchestrator- -> t68-bandit)

The laptop rebooted and interrupted you. Your uncommitted work is still in your worktree: check git status and continue your task where you stopped. Postgres is down until the user restarts Docker; write and run the non-database parts first, then rerun the database tests when localhost:5432 answers (check with: (exec 3<>/dev/tcp/localhost/5432) 2>/dev/null && echo up). Commits need GPG; if a commit is blocked for signing, wait a minute and retry. Finish within 25 minutes with tf finish and tf report.

## 2026-12-13 13:50:26 - message (t68-bandit -> orchestrator)

Work done and tests pass. Waiting: commit blocked, GPG passphrase not cached. User must run: echo t | gpg -s >/dev/null

## 2026-12-13 13:57:39 - message (orchestrator- -> t68-bandit)

Postgres is up again on localhost:5432 (DATABASE_URL=postgres://campaign:campaign@localhost:5432/campaign). Run your database tests now. GPG is still locked: keep your work staged and retry the commit every minute; the user is unlocking it.

## 2026-12-13 13:59:20 - message (t68-bandit -> orchestrator)

BLOCKED: GPG passphrase not cached, so I cannot commit. Code, tests and docs/production/bandit.md are staged in the worktree. Ask the user to run: echo t | gpg -s >/dev/null ; then tell me and I run commit and tf finish. Numbers: 427/500 cases have 2+ eligible pairs; 105/412 funded picks have P(best)<0.8; 20-round sim: greedy ends on a wrong pair 7.30% vs Thompson 0.89%, with 0.4% fewer outcomes (1.0% more at 100 rounds).

## 2026-12-13 14:02:03 - message (orchestrator- -> t68-bandit)

GPG is unlocked and Postgres is up. Run your database tests, commit, run tf finish now, then report the PR number.

## 2026-12-13 14:03:07 - message (t68-bandit -> orchestrator)

PR #74 open for #68 (bandit). verify passed; ca-ops DB tests passed. 427/500 cases have 2+ eligible pairs; 105 of 412 funded picks have P(best)<0.8; 20-round sim: greedy ends on a wrong pair in 7.30% of runs vs Thompson 0.89%, at 0.4% fewer outcomes (1.0% more at 100 rounds). The sim tests plain Thompson sampling, not the 80/20 split.

## 2026-12-13 14:10:59 - message (orchestrator- -> t68-bandit)

Your PR conflicts with development, only in openspec/changes/production-ops/tasks.md (other tasks ticked their lines). Run: git fetch && git rebase origin/development, keep every ticked line in tasks.md, then rerun tf finish and report.

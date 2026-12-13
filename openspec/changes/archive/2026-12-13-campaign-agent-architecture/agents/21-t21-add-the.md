---
issue: 21
branch: test/21-add-the-adversarial-review-harness-that
agent: claude
model: sonnet
name: t21-add-the
started: 2026-12-13 05:12:12
---

# Prompt log for #21

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-13 05:12:12 - initial prompt (orchestrator -> t21-add-the)

You are subagent "t21-add-the". Complete GitHub issue #21 and nothing else.

# Issue #21: test: Add the adversarial review harness that has an LLM solve sampled scored cases per template from raw dumps and reports disagreements with the engine; verify it writes a diff report for at least two cases per template
**OpenSpec change:** campaign-agent-architecture (openspec/changes/campaign-agent-architecture/)
**Task:** 8.2
**Importance:** 3
**Depends on:** #19

Add the adversarial review harness that has an LLM solve sampled scored cases per template from raw dumps and reports disagreements with the engine; verify it writes a diff report for at least two cases per template

### Spec scenarios to satisfy
- budget-allocation / Fund only qualifying pairs / Minimum outcomes for an unproven option
- budget-allocation / Allocate greedily by efficiency / Ad limit leaves scope room
- budget-allocation / Allocate greedily by efficiency / Sample allocations
- budget-allocation / Support indivisible blocks / Two signed block quotes
- budget-allocation / Respect shared caps / Shared cap revised downward
- budget-allocation / Reconcile to the budget / No qualifying pair
- creative-analysis / Index every media asset once / Cached media
- creative-analysis / Check creative requirements / SKU colour rule
- creative-analysis / Analyze completed comparisons / Two elements changed
- creative-analysis / Propose testable follow-ups / Test does not fit
- creative-analysis / Use video segment metrics / Strong later segment
- creative-analysis / Use video segment metrics / Timing from delivery rate
- creative-analysis / Check the media as served / Signed crop hides an address
- creative-analysis / Recommend new creative explicitly / New opening scene
- evidence-resolution / Use only eligible client scopes / Ineligible audience with more outcomes
- evidence-resolution / Choose the authoritative outcome count / Signed review replaces a snapshot
- evidence-resolution / Choose the authoritative outcome count / Planning deck credit
- evidence-resolution / Report metric status / Pending secondary review
- evidence-resolution / Check the secondary limit / Rate exactly at a floor
- evidence-resolution / Apply the limit in force / Next-cycle release after the cutoff
- evidence-resolution / Compute primary metrics / Half-even rounding
- evidence-resolution / Compute primary metrics / Net value from request terms
- evidence-resolution / Compute primary metrics / Pending primary count
- evidence-resolution / Resolve the unit value for net value / Signed contribution with an incentive
- evidence-resolution / Resolve the unit value for net value / Contribution revised after the cutoff
- evidence-resolution / Apply every secondary check / Two safety checks
- evidence-resolution / Bound an unresolved cohort / Worst case still passes
- evidence-resolution / Combine deliveries of one ad and scope / Deduplicated roster
- evidence-resolution / Apply remaining capacity / Capacity above the spend cap
- containerized-runtime / One command reproduces the output / Fresh checkout
- containerized-runtime / Configure model endpoints / README documents the run
- containerized-runtime / Configure model endpoints / Missing key in live mode
- containerized-runtime / Keep Postgres state isolated / Agent write attempt
- run-observability / Log runs and decisions / Decision trace for a case
- run-observability / Replay without network / Reproduce the submission
- run-observability / Export traces and usage / Usage report totals
- plan-output / Follow the output contract / Contract check
- plan-output / Match sample field conventions / Sample conformance
- plan-output / Cite the records behind each claim / Pending report cited
- plan-output / Keep narrative faithful / Invented number
- plan-output / State uncertainty and what would change the plan / Pending report decides the next booking
- plan-evaluation / Recompute independently / Engine bug
- plan-evaluation / Give one verdict per case / Verdict coverage
- plan-evaluation / Score sample conformance / Regression gate
- plan-evaluation / Check paired requests / Pending count flips the plan
- request-constraints / Extract typed constraints / Test pricing in the question
- request-constraints / Decide with a three-tier cascade / Unfamiliar limit wording
- request-constraints / Decide with a three-tier cascade / Low Laya confidence
- request-constraints / Flag unconsumed facts / New sentence pattern
- request-constraints / Keep model choices bounded / LLM proposes an amount
- request-constraints / Check reference deliveries for comparability / Peer delivery with another outcome definition
- request-constraints / Check copy language against the audience / Spanish audience
- campaign-data-store / Seed every dataset table / Row counts match the source
- campaign-data-store / Seed every dataset table / Seeding is idempotent
- campaign-data-store / Load one campaign into memory / Case bundle is complete
- campaign-data-store / Mark visibility at the cutoff / Report published after the cutoff
- campaign-data-store / Read SQLite without Docker / Same output from both sources

### Definition of done
- [ ] Failing integration test written first (TDD), then passing
- [ ] Implementation, in small Conventional Commits (no breaking changes)
- [ ] Docstrings, module AGENTS.md and docs/ updated
- [ ] Task ticked in tasks.md (tf finish does it)
- [ ] PR into development opened with tf finish; CI green

_Managed by tf. Prompt log: openspec/changes/campaign-agent-architecture/agents/_

# Where you work
- Worktree: /mnt/Data/competitions/hr-orchestrate/hackerrank-orchestrate-december26.worktrees/test-21-add-the-adversarial-review-harness-that (your current directory). Branch: test/21-add-the-adversarial-review-harness-that, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/changes/campaign-agent-architecture/proposal.md, openspec/changes/campaign-agent-architecture/tasks.md and openspec/changes/campaign-agent-architecture/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs cd code && cargo fmt --all --check, cd code && cargo clippy --workspace --all-targets --locked -- -D warnings, cd code && cargo test --workspace --locked, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report t21-add-the "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 21 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|codex|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


## 2026-12-13 05:12:41 - message (orchestrator -> t21-add-the)

Orchestrator context: Reuse ca_agent::llm::Llm (rig OpenAI-compatible client, file response cache in code/recordings/llm, replay mode) and ca_data::load to build the raw per-case dump, and ca_engine for the engine plan. Add one binary 'adversarial-review' (crates/eval or crates/agent, whichever avoids a dependency cycle): pick at least 2 scored cases per request template (group by spec mode plus the request template), send the raw dump plus the published allocation rules from problem_statement.md to the LLM, parse its JSON allocation, diff it against the engine plan, write code/evaluation/adversarial_review.md. The integration test uses a recorded LLM reply fixture: no live model in CI. Do NOT call a live model: the local GPU is busy with media indexing; I run the live pass later. Keep it small: one binary, one test, a short AGENTS.md section.

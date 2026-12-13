---
issue: 82
branch: docs/82-rewrite-the-idea-approach-paragraph-from
agent: claude
model: sonnet
name: t82-rewrite-the
started: 2026-12-13 14:45:30
---

# Prompt log for #82

Every message between the orchestrator and this subagent, in order. Written by tf (deterministic).

## 2026-12-13 14:45:30 - initial prompt (orchestrator -> t82-rewrite-the)

You are subagent "t82-rewrite-the". Complete GitHub issue #82 and nothing else.

# Issue #82: docs: rewrite the IDEA approach paragraph from a neutral view
Rewrite the one-paragraph approach in docs/IDEA.md: what the agent does (rule layer and model layer), why this split fits the problem, and how it stays deterministic while it uses an LLM. Move the shared-cap note to the Allocation rule section.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

# Where you work
- Worktree: /mnt/Data/competitions/hr-orchestrate/hackerrank-orchestrate-december26.worktrees/docs-82-rewrite-the-idea-approach-paragraph-from (your current directory). Branch: docs/82-rewrite-the-idea-approach-paragraph-from, created from origin/development.
- Read first: AGENTS.md, docs/AGENTS.md, docs/CONTRIBUTING.md, openspec/proposal.md, openspec/tasks.md and openspec/specs/.
- Never touch other worktrees or branches. Never push to development or main. Never run gh pr merge.

# How you work (mandatory)
1. Plan: write a short plan (goal, files, tests, done criteria) before you change anything.
2. TDD: write the integration test(s) for the scenarios first, run them, see them fail; then implement until they pass; then refactor. (For pure documentation tasks, the test is the docs checks: typedoc validation, dependency-cruiser, markdown links, Mermaid syntax.)
3. Commits: the PR is one feature with 1 to 5 commits. Each commit is one coherent step that builds and passes its tests; put tests, docstrings and docs in the commit of the code they describe. Use Conventional Commits ("type(scope): summary"). No breaking change in one commit. Fix review findings with git commit --fixup <sha>; tf finish squashes them. Do not commit the prompt log or the tasks.md tick: tf finish puts them in one "chore(openspec): record task #N" commit. The git hooks add commit bullets; review them with git show.
4. Documentation: header docstring in every file you touch (purpose, imports, exports, functions), a docstring on every function/class/component/exported type, the module AGENTS.md, and docs/ when structure or behaviour changes. ADR in docs/adr/ for significant decisions.
5. Long commands (installs, builds, test suites): tf task <job> --wait -- <command>.
6. Finish: run "tf finish". It makes the record commit, rebases on development with autosquash, runs cd code && cargo fmt --all --check, cd code && cargo clippy --workspace --all-targets --locked -- -D warnings, cd code && cargo test --workspace --locked, ticks the task, pushes and opens the PR. Fix whatever it reports and rerun it.
7. Report: tf report t82-rewrite-the "<PR link and one-line summary>" when the PR is open, or "BLOCKED: <reason>" (and tf block 82 "<reason>") when you need a decision. Then wait: review feedback arrives as normal input.
8. Helpers: for a big, separate part of the task you may start a child agent with tf agent spawn <name> <claude|agy|codex|opencode> "<task>" (at most max_depth 3 levels). Children report to you; stop each one with tf agent stop <name> when you have its result. Your own reports go to your parent. Ask before you make a taskboard: tf board request <change-id> "<reason>" (layer-1 agents only), then wait for the grant.


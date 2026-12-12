# Contributing

## Flow

```mermaid
flowchart LR
    S["OpenSpec change on spec/&lt;id&gt;"] --> P["tf plan: one issue per task"]
    P --> B["tf start &lt;issue&gt;: branch + worktree"]
    B --> R["Red: failing test"]
    R --> G["Green: code"]
    G --> F["tf finish: verify, push, PR into development"]
    F --> V["Review: tf review"]
    V --> M["tf merge: merge commit"]
    M --> REL["tf release: development → main (user merges)"]
```

## Issues

- [ ] One issue per task in `openspec/changes/<id>/tasks.md`.
- [ ] Labels: `agent-task`, `status:*`, `type:*`, `importance:1-5`, `openspec:<id>`.
- [ ] A task starts only when its dependencies are closed.

## Branches

| Branch | Use |
|---|---|
| `main` | Submission. Only the user merges into it. |
| `development` | Integration. Changes arrive by PR only. |
| `<type>/<issue>-<slug>` | One task, for example `feat/4-seed` |
| `spec/<change-id>` | One OpenSpec change |

Worktrees live in `../hackerrank-orchestrate-december26.worktrees/<branch>`.

## Commits

- [ ] Conventional Commits: `type(scope): summary`, 72 characters at most.
- [ ] 1 to 5 commits per PR. Each commit builds and its tests pass.
- [ ] Test, code and docs of one step go in one commit.
- [ ] Fix review findings with `git commit --fixup <sha>`.
- [ ] No breaking change in one commit: expand, migrate, contract.

## Pull requests

- [ ] One task per PR, into `development`.
- [ ] Body: `Closes #N`, commits, verification output, docs checklist.
- [ ] CI green (both phases) and a recorded review before `tf merge`.
- [ ] Merge commits only. No squash.

## Review

- [ ] Reviewer reads the diff cold and checks it against the spec scenarios.
- [ ] Verdict through `tf review <pr> --approve|--changes --by <name>`.

## Standards

- [ ] `cargo fmt`, `cargo clippy -D warnings` clean.
- [ ] Every public item has a doc comment; every file starts with a `//!` header.
- [ ] Docs follow ASD-STE100: short sentences, active voice, one fact per sentence.
- [ ] No secrets in code, logs, traces or images.

## Releases

- [ ] All task issues closed, `development` green, live run done.
- [ ] `tf release --evidence <file>` opens the `development` → `main` PR. The user merges.

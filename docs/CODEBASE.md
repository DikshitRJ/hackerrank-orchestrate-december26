# Codebase

## Stack

| Layer | Choice |
|---|---|
| Language | Rust 1.99, edition 2024 |
| LLM framework | rig 0.47.2, OpenAI-compatible Chat Completions |
| Decision model | OpenAI Decisions API (`/v1/decisions`, gpt-6-luna in the submission run) or Laya (`/v1/systemone`) |
| Vision model | Any OpenAI-compatible vision model; the committed media index used gpt-6-luna |
| Database | Postgres 18 (sqlx 0.9), SQLite fallback (rusqlite 0.43) |
| Runtime | tokio, Docker Compose |
| CI | GitHub Actions, two phases |

## Folders

| Path | Contents |
|---|---|
| `dataset/` | Kickoff inputs. Never edit. |
| `code/` | Cargo workspace, Docker files, submission code |
| `code/crates/<name>/` | One crate per concern (table below) |
| `code/docker/` | Dockerfile, Postgres init script |
| `code/evaluation/` | Generated `evaluation.md` and `usage_report.md` |
| `code/media_index/` | `media_index.sqlite`: vision-model facts per image and video frame, committed |
| `code/traces/` | Per-case traces of a run (ignored by git, shipped in `code.zip`) |
| `docs/` | This documentation |
| `openspec/` | Specs and changes |
| `.github/workflows/` | CI |

## Crates

| Crate | Role | Binary |
|---|---|---|
| `ca-core` | Config, errors, `round2`, tracing setup | |
| `ca-data` | Dataset sources, loaders, `CaseBundle` | `seed` |
| `ca-media` | Media scan, frame plan, vision client, SQLite index, creative checks | `build-media-index` |
| `ca-decide` | systemone and OpenAI Decisions client, cache hook, calibration | `calibrate-decide` |
| `ca-spec` | `CaseSpec`, rule parsers, unconsumed-fact check | |
| `ca-engine` | Evidence, solver modes, analyses | |
| `ca-store` | `run`, `eval`, `cache` schemas, replay | |
| `ca-output` | Contract types, CSV writer | |
| `ca-agent` | rig tools, writer, validators, run loop, adversarial review | `campaign-agent`, `usage-report`, `adversarial-review` |
| `ca-eval` | Independent checks, report | `evaluate` |
| `ca-ops` | Production layer: guard, queue, flags, monitor, bandit, media watcher | `campaign-ops` |

## Module boundaries

```mermaid
flowchart LR
    agent --> engine & decide & media & store & output
    engine --> spec & data
    media --> data
    eval --> output & store
    data --> store
    data & media & decide & spec & store & output --> core
```

Rules:

- `ca-eval` must not depend on `ca-engine` or `ca-spec`.
- `ca-ops` must not depend on `ca-engine` or `ca-agent`. It reads outputs and writes only the `ops` schema.
- Only `ca-agent` calls the LLM. Only `ca-agent` and `ca-media` call models at all.
- `ca-engine` does no I/O.
- Library crates return `ca_core::Result`; binaries use `anyhow`.

## Entry points

| Command | Does |
|---|---|
| `cargo run --manifest-path code/Cargo.toml -p ca-data --bin seed` | Load `dataset/` into Postgres |
| `cargo run --manifest-path code/Cargo.toml -p ca-media --bin build-media-index` | Describe media once |
| `cargo run --manifest-path code/Cargo.toml -p ca-decide --bin calibrate-decide` | Report decision accuracy by confidence |
| `cargo run --manifest-path code/Cargo.toml -p ca-agent --bin campaign-agent` | Write `output.csv` |
| `cargo run --manifest-path code/Cargo.toml -p ca-agent --bin adversarial-review` | Write `code/evaluation/adversarial_review.md` |
| `cargo run --manifest-path code/Cargo.toml -p ca-eval --bin evaluate` | Write `code/evaluation/evaluation.md` |

Run them from the repository root, so the default paths (`dataset/`, `output.csv`) resolve.

## Glossary

| Term | Meaning |
|---|---|
| Case | One request row, keyed by `case_id` |
| Scope | Market, audience and channel slice; `eligible = 1` can get money |
| Delivery | One ad run in one scope, with spend |
| Visible | `reported_on <= as_of` |
| Limit in force | Latest ad limit reported and effective by `as_of` |
| Pair | One ad in one eligible scope |
| Tier | Who decided an item: rule, decision model or LLM |
| Replay | Run that reads model answers from the cache only |

## File index

<!-- AUTO-STRUCTURE:start -->
- `code/Cargo.toml`: workspace manifest and shared dependencies
- `code/crates/core/src/{config,error,num}.rs`: configuration, errors, rounding
- `code/crates/data/src/lib.rs`, `src/bin/seed.rs`, `tests/sources.rs`
- `code/crates/decide/src/{lib,client,cache,calibrate}.rs`: types, client, cache hook, calibration
- `code/crates/decide/src/bin/calibrate-decide.rs`, `tests/client.rs`, `calibration/`
- `code/crates/output/src/lib.rs`, `tests/contract_header.rs`
- `code/crates/agent/src/{lib,llm}.rs`, `src/bin/campaign-agent.rs`
- `code/crates/media/src/{scan,plan,ffmpeg,vision,store,build}.rs`, `src/bin/build-media-index.rs`, `tests/index.rs`
- `code/media_index/media_index.sqlite`: the generated media index
- `code/crates/eval/src/bin/evaluate.rs`
- `code/crates/store/src/{lib,log,cache}.rs`, `migrations/`, `tests/store.rs`: run log and replay cache
- `code/crates/{spec,engine}/src/lib.rs`: crate roots
- `code/docker/Dockerfile`, `code/docker/postgres/initdb/01-schemas-and-roles.sh`
- `docker-compose.yml`, `.env.example`, `.github/workflows/ci.yml`
<!-- AUTO-STRUCTURE:end -->

# Architecture

See [IDEA.md](IDEA.md) for the approach.

## System context

```mermaid
flowchart LR
    DS[("dataset/: CSV, SQLite, briefs, media")] --> SEED["seed"]
    SEED --> PG[("Postgres: dataset, run, eval, cache")]
    MEDIA["dataset/media"] --> MI["build-media-index"]
    MI --> VIS["Vision model: OpenAI-compatible (gpt-6-luna)"]
    MI --> IDX[("code/media_index/media_index.sqlite")]
    IDX --> SEED
    PG --> AG["campaign-agent"]
    AG --> LAYA["Decision model: OpenAI /v1/decisions or Laya /v1/systemone"]
    AG --> LLM["LLM: OpenAI-compatible /v1/chat/completions"]
    AG --> OUT[("output.csv")]
    AG --> PG
    OUT --> EV["evaluate"]
    PG --> EV
    EV --> REP[("code/evaluation/evaluation.md, usage_report.md")]
```

## Components

```mermaid
flowchart TD
    core["ca-core: config, errors, round2"]
    data["ca-data: loaders, CaseBundle, seed"]
    media["ca-media: SQLite media index, build-media-index"]
    decide["ca-decide: decision model client"]
    spec["ca-spec: CaseSpec, rule parsers"]
    engine["ca-engine: evidence, solver, analyses"]
    store["ca-store: run/eval/cache schemas, replay"]
    output["ca-output: contract types, CSV writer"]
    agent["ca-agent: rig tools, writer, campaign-agent"]
    eval["ca-eval: independent checks, evaluate"]
    ops["ca-ops: guard, queue, flags, monitor, bandit, media watcher"]
    data --> core
    media --> core
    decide --> core
    spec --> core
    engine --> spec
    engine --> data
    store --> core
    output --> core
    agent --> engine
    agent --> decide
    agent --> media
    media --> data
    agent --> store
    agent --> output
    eval --> output
    eval --> store
    ops -. "reads output.csv and traces" .-> agent
```

Rule: `ca-eval` never imports `ca-engine`. The evaluator recomputes on its own path.

Rule: `ca-ops` imports no other crate of the workspace. It reads the agent's files and writes only the `ops` schema, so it cannot change a plan ([ADR 0005](adr/0005-production-operations-layer.md)).

## Run flow

```mermaid
sequenceDiagram
    participant M as campaign-agent
    participant D as ca-data
    participant S as ca-spec
    participant L as Decision model
    participant E as ca-engine
    participant W as LLM writer
    participant P as Postgres run schema
    M->>D: load campaign (once per campaign)
    loop each case of the campaign
        M->>S: parse question and limit notes
        S-->>M: CaseSpec + unbound facts
        opt unparsed sentences
            M->>W: extract caps and counts
            W-->>M: classified sentences (code applies checked ones, flags the rest)
        end
        opt unbound facts or unknown notes
            M->>L: batched choice questions
            L-->>M: answers + confidence
            opt low confidence
                M->>W: propose_constraint via rig tools
            end
        end
        M->>E: resolve evidence, solve, analyse
        E-->>M: facts, allocations, metrics
        M->>W: fact pack
        W-->>M: text slots
        M->>M: validate numbers, IDs, sub-questions
        M->>P: case, decisions, tool calls, model calls
    end
    M->>M: write output.csv
```

Stages S0 to S5 (load, parse, evidence, creative checks, solve, analyses) are pure functions of the bundle, the media index and cached model answers.

## Data model

Dataset schema (seeded from `dataset/*.sqlite` and `code/media_index/media_index.sqlite`, read-only to the agent):

```mermaid
erDiagram
    marketing_requests ||--o{ case_scopes : "case_id"
    case_scopes ||--o{ delivery_report : "scope_id"
    ads ||--o{ delivery_report : "ad_id"
    delivery_report ||--o{ outcome_reports : "delivery_id"
    delivery_report ||--o{ secondary_reports : "delivery_id"
    delivery_report ||--o{ ab_tests : "delivery_id"
    delivery_report ||--o{ video_segment_metrics : "delivery_id"
    case_scopes ||--o{ ad_limits : "scope_id"
    ads ||--o{ ad_limits : "ad_id"
    ads ||--o| media_assets : "media_path"
    media_assets ||--o{ media_frames : "media_path"
    marketing_requests {
        text case_id PK
        text as_of
        real budget_usd
        text objective
        text success_event
        text secondary_metric
    }
    case_scopes {
        text scope_id PK
        text case_id "NULL for peer scopes"
        int eligible
        real max_spend_usd "NULL means no cap"
    }
    delivery_report {
        text delivery_id PK
        text scope_id FK
        text ad_id FK
        real spend_usd
    }
    outcome_reports {
        text report_id PK
        text event
        text stage "funnel or outcome"
        int count "NULL while pending"
        text reported_on
        text settles_on
        text measurement_definition
    }
    secondary_reports {
        text report_id PK
        text metric
        int numerator "NULL while pending"
        int denominator
        text reported_on
    }
    ad_limits {
        text limit_id PK
        real max_spend_usd
        int remaining_capacity
        text effective_on
        text reported_on
        text reason "creative rules, terms"
    }
    ads {
        text ad_id PK
        text ad_copy
        text cta
        text media_path
    }
    ab_tests {
        text comparison_id
        text arm_id
        text changed_element
        text held_fixed
    }
    media_assets {
        text media_path PK
        text sha256
        text facts_json "from the vision model"
    }
    media_frames {
        text media_path PK
        int t_ms PK
        text on_screen_text_json
    }
    video_segment_metrics {
        text segment_report_id PK
        int segment_start_ms
        int segment_end_ms
        int playbacks_at_start
        int cta_clicks
    }
```

Run, eval and cache schemas (written by the agent and the evaluator). `seed` creates them through the `ca-store` migrations. The table `cache_responses` is `cache.model_responses`. Replay mode reads it and fails on a miss:

```mermaid
erDiagram
    run_runs ||--o{ run_cases : "run_id"
    run_cases ||--o{ run_decisions : "case_id"
    run_cases ||--o{ run_tool_calls : "case_id"
    run_cases ||--o{ run_model_calls : "case_id"
    run_model_calls }o--|| cache_responses : "request_hash"
    run_runs ||--o{ eval_verdicts : "run_id"
    run_runs {
        bigint run_id PK
        text mode "live or replay"
        jsonb model_config "no keys"
        text git_commit
    }
    run_cases {
        text case_id
        text status "running, done, failed"
        text error
    }
    run_decisions {
        int seq
        text kind
        jsonb payload "tier, answer, confidence"
    }
    run_tool_calls {
        text tool
        jsonb input
        jsonb output
        bigint ms
    }
    run_model_calls {
        text provider
        text model
        int input_tokens
        int output_tokens
        text purpose
        text request_hash
        bool cached
    }
    cache_responses {
        text request_hash PK
        jsonb request
        bytea response_bytes
    }
    eval_verdicts {
        text case_id
        text verdict "PASS, WARN, FAIL"
        text reason
        jsonb checks
    }
```

## Production operations

`campaign-ops` runs around the agent, not inside it. [PRODUCTION.md](PRODUCTION.md) gives the measured benefit of each part.

```mermaid
sequenceDiagram
    participant R as New report or media file
    participant Q as ops.jobs
    participant W as queue worker
    participant A as campaign-agent
    participant F as ops.flags
    participant G as guard
    participant P as Person
    R->>Q: enqueue (one open job per key)
    W->>Q: claim with SKIP LOCKED
    W->>A: replan the affected case with the new as_of
    A-->>W: plan and trace
    W->>Q: complete, or fail with backoff
    W->>F: import the trace flags
    W->>G: check the plan
    alt total above the threshold
        G->>P: pending in ops.approvals
        P-->>G: approve or reject
    else kill switch or overspend
        G-->>W: blocked
    end
```

The `ops` schema:

```mermaid
erDiagram
    jobs {
        bigint id PK
        text kind
        text idem_key "unique while queued or running"
        jsonb payload
        text status "queued, running, done, failed"
        int attempts
        timestamptz run_after
    }
    approvals {
        bigint id PK
        text case_id
        jsonb plan
        float total_usd
        text status "pending, approved, rejected, blocked, bookable"
        text decided_by
    }
    flags {
        bigint id PK
        text case_id
        text kind "extraction_not_applied, exclusion_rejected, close_call_kept, template_narrative"
        text text
        text status "open, resolved, dismissed"
        text verdict "real, false_alarm"
    }
    media_text {
        text media_path
        text sha256
        int t_ms
        text source "ocr or asr"
        text text
    }
```

| Concern | Choice | Measured effect |
|---|---|---|
| Duplicate work | Unique open job per (kind, key) | 1,000 of 1,000 duplicates suppressed |
| Parallel workers | `FOR UPDATE SKIP LOCKED` | 118 jobs/s with 1 worker, 1,238 with 8 |
| Freshness | Replan only the cases a report affects | At most 1 case per report; 0.2% of a full rerun's tokens |
| Human control | Approval threshold and kill switch | 74 of 500 plans held at $150 |
| Release safety | Plan-diff gate with an allow list | 237 changed rows reduced to 4 moved plans |

## Deployment

```mermaid
flowchart TB
    subgraph compose["docker compose"]
        pg[("postgres: volume pgdata")]
        seed["seed (one-shot, runs migrations)"]
        agent["agent"]
        evaluate["evaluate"]
        ollama["ollama (profile local-models)"]
        mindex["media-index (profile index)"]
    end
    host["Host Ollama :11434"]
    cloud["Cloud OpenAI-compatible API"]
    seed --> pg
    agent --> pg
    evaluate --> pg
    agent -.-> host
    agent -.-> cloud
    agent -.-> ollama
    mindex -.-> host
```

- Containers read `COMPOSE_*_BASE_URL`, then the host `*_BASE_URL`, then the host Ollama through `host.docker.internal`. A `localhost` URL needs a `COMPOSE_*` value.
- Roles: the owner seeds `dataset` and runs migrations. `campaign_agent` reads `dataset`, writes rows in `run` and `cache`. `campaign_eval` reads `dataset`, `run` and `cache`, writes rows in `eval`.
- Without Docker: loaders read the SQLite files, and replay mode needs no network.
- Staging and production: not applicable. The product is a file, not a service. `development` integrates; `main` holds the submission.

## Cross-cutting rules

| Concern | Rule |
|---|---|
| Determinism | Temperature 0, stable case order, cached model responses, replay mode |
| Numbers | Code computes; half-even rounding to 2 decimals |
| Cutoff | Every dated record carries a visibility flag for `as_of` |
| Secrets | Read from the environment; never logged, never in images or traces |
| Tokens | Rules first, the decision model next, the LLM last; usage logged per call |

## Decisions

[ADR index](adr/README.md): 0002 Rust and rig, 0003 generator emulation and cascade, 0004 Postgres and Docker Compose.

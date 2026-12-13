# Idea

## Problem

- Input: 500 scored requests in `dataset/marketing_requests.csv`, 8 SQLite tables, 30 campaign briefs, 88 media files.
- Output: `output.csv`, one budget plan per request, 8 columns. The grade comes from this file.
- Each plan gives: allocations by ad and scope, unallocated budget, decision metrics, creative changes, comparisons, evidence and a rationale.

## Main finding

The reference plans come from fixed rules. A 60-line spike of one greedy rule reproduces the 37 sample plans:

| Field | Match |
|---|---|
| Allocations | 37 / 37 |
| Unallocated budget | 37 / 37 |
| Ad and scope pairs listed | 37 / 37 |
| Metric value, status, `meets_limit` | 270 / 270 |

Values round like Python `round(x, 2)`: exact halves go to the even digit (5.125 → 5.12). Without this rule, 10 metric rows fail.

Conclusion: copy the generator rules in code. Use models only where rules cannot decide.

## Approach

```mermaid
flowchart LR
    R["Request + campaign data"] --> P["Parse constraints"]
    P --> E["Resolve evidence"]
    E --> S["Solve allocation"]
    S --> A["Analyses: A/B, video, tests"]
    A --> W["Write text"]
    W --> V{"Validate"}
    V -->|pass| O["output.csv row"]
    V -->|fail twice| T["Template text"] --> O
```

Three rules:

1. Code makes every number. A model never writes an amount, a rate or an ID.
2. Models classify text that rules cannot read. They change the plan only through typed constraints, which the engine checks.
3. Every decision is logged with its source: rule, decision model or LLM.

## Decision cascade

```mermaid
flowchart TD
    Q["Text item: question sentence or limit note"] --> R{"Rule matches?"}
    R -->|yes| C["Typed constraint"]
    R -->|no| L["Decision model call"]
    L --> G{"Confidence above threshold?"}
    G -->|yes| C
    G -->|no| M["LLM with rig tools: propose_constraint, exclude_pair"]
    M --> K{"Engine check: IDs exist, evidence agrees"}
    K -->|yes| C
    K -->|no| X["Reject and log"]
```

- Submitted run: the OpenAI Decisions API (`/v1/decisions`, gpt-6-luna) is the decision model. Laya stays supported behind the same client.
- Laya: 421M ModernBERT decision model. Choice, score and yes/no questions. 1 to 64 questions per call.
- Laya measured: good on one-step labels (confidence 0.88, 0.71). Poor on two-step matching (0.52). Yes/no answers lean low (0.15 on a true statement), so questions use `choice` with both sides spelled out.
- Unconsumed-fact check: every amount, percent, date and ID in a question must bind to a constraint. An unbound fact sends the case to the LLM.

## Allocation rule

```mermaid
flowchart TD
    A["Each ad × eligible scope"] --> B["Latest visible outcome report for the success event"]
    B --> C["Latest visible secondary report"]
    C --> D{"Both settled and limit passes?"}
    D -->|no| N["Metric row only, no money"]
    D -->|yes| F{"Creative rules, minimum counts pass?"}
    F -->|no| N
    F -->|yes| K["Rank by objective"]
    K --> G["Give min(ad limit in force, scope room, shared cap room, budget left)"]
    G --> U["Rest stays unallocated"]
```

- Visible: `reported_on <= as_of`. The cutoff day counts.
- Limit in force: latest limit with `reported_on` and `effective_on` on or before `as_of`.
- Rank: cost per outcome ascending; net value per dollar descending; outcomes per dollar descending. Ties: ad ID, then scope ID.
- A metric row exists for every ad and eligible scope, including scopes with a $0 cap.

## Scored set

219 of 500 cases need only the plain rule. 281 have at least one extra feature (counts from keyword flags):

| Feature | Cases |
|---|---|
| Ad limits published or effective after the cutoff | 142 |
| Completed A/B tests | 96 |
| Reference deliveries named in the question | 57 |
| Pending outcome or secondary reports | 43 |
| Minimum confirmed outcome counts | 40 |
| Shared caps across ads | 21 |
| Indivisible blocks | 20 |
| Net value from signed contribution minus incentive | 16 |
| Test prices per arm and setup fees | 14 |
| Two secondary checks | 10 |
| Report precedence (signed review over later dashboard export) | 2 |

Other traps: distractor rows (planning-deck credit, dashboard counts), creative rules in limit notes (white shoe with contrasting Swoosh, pickup-time choice in the video), signed crops, worst-case bounds on partly reviewed groups, paired cases that differ in one fact.

## Self-checks without gold labels

```mermaid
flowchart LR
    G1["Sample gate: 37/37 allocations, 270/270 metric rows"] --> OK{"All pass?"}
    G2["Pair check: plans differ only where the changed fact says"] --> OK
    G3["Independent evaluator: raw SQL recompute"] --> OK
    G4["Adversarial review: LLM solves sampled cases from raw data"] --> OK
    OK -->|no| FIX["New rule test, fix engine"]
    OK -->|yes| RUN["Full run"]
```

## Media

- Index every image and video once with a vision model (gpt-6-luna for the committed index; local gemma4 was too slow): description, colours, on-screen text with position, UI elements.
- Video frames: every second plus every segment boundary (694 frames for 28 videos).
- Output: `code/media_index/media_index.sqlite`, committed. The seeder copies it into Postgres like every source table.
- Rows carry file hash, model and prompt version. Unchanged assets are skipped. The agent run sends no media to a model.

```mermaid
erDiagram
    ads ||--o| media_assets : "media_path"
    media_assets ||--o{ media_frames : "media_path"
    media_assets {
        text media_path PK
        text kind "image or video"
        text sha256
        int duration_ms
        text summary
        text facts_json
    }
    media_frames {
        text media_path PK
        int t_ms PK
        text reasons "step, segment_start, segment_end"
        text summary
        text on_screen_text_json
        text facts_json
    }
```
- Creative rules become targeted yes/no questions on the right frames, 3 samples, majority vote.

## Reproducibility

- Every LLM and decision-model response is cached by hash of model, request and parameters.
- Replay mode reads only the cache: the same `output.csv`, byte for byte, with no network.
- Postgres keeps the dataset, run logs, decisions, model calls, cache and evaluation verdicts.

## Related

[ARCHITECTURE.md](ARCHITECTURE.md), [PLAN.md](PLAN.md), [ADR 0003](adr/0003-generator-emulation-and-decision-cascade.md), OpenSpec change `openspec/changes/archive/2026-12-13-campaign-agent-architecture/`.

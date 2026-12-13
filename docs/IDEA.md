# Idea

## The approach in one paragraph

The agent builds each budget plan in two layers. The rule layer does everything that can be computed. It reads the numbers and limits in the request, takes the reports that were visible at the cutoff date, computes each ad's results, and splits the budget by a fixed rule: rank the eligible ads by the client's main metric and fund them in that order, up to each limit. The model layer does only what rules cannot read: whether a video or an image meets a creative requirement, whether an unusual sentence adds a constraint, and the written explanation. A model never sets an amount, and code checks each model answer before it can affect a plan. This split fits the task because the worked examples come from a fixed rule. The rule layer reproduces all 37 of them, and every dollar in a plan traces back to the records behind it. A plan written by an LLM alone would be hard to check and would change from run to run. A pure optimizer would disagree with the rule that the graders used. The output is deterministic, although the agent uses an LLM. The rules give the same plan for the same inputs. Each model call runs at temperature 0 with a fixed seed, and the agent records each answer under a hash of the model, the prompt and the settings. A rerun reads the recorded answers, so it gives the same `output.csv`, byte for byte, with no network call.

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

Rules decide first. A model answers only what the rules cannot read, and code checks every model answer before it can change a plan.

```mermaid
flowchart TD
    T["Request text, limit notes, media descriptions"] --> R{"Rule parser matches?"}
    R -->|yes| C["Typed constraint in CaseSpec"]
    R -->|"no: 297 sentences in 153 requests"| X["LLM extraction"]
    X --> XC{"Quote exact, number in quote, known ads, field empty?"}
    XC -->|yes| C
    XC -->|no| F["Flag in the trace: not applied"]
    T --> Q["Creative requirement per ad"]
    Q --> D["Decision model"]
    D -->|"confidence at least 0.85"| V["Verdict"]
    D -->|lower| L["LLM check"]
    L --> V
    V -->|"no ad meets it"| K["Comparison: which ad matches best?"]
    K -->|"share at least 0.85"| V2["Winner meets it"]
    K -->|lower| S{"Three phrasings name the same ad, each above 0.5?"}
    S -->|yes| V2
    S -->|no| KEEP["Verdicts kept, logged as a close call"]
    T --> E["LLM reviewer proposes an exclusion"]
    E --> EG{"Exact quote, known pair, restricting word, not a bare count of one?"}
    EG -->|yes| C
    EG -->|no| REJ["Rejected and logged"]
```

What each guard bought in the final run (details in [IMPROVEMENTS.md](IMPROVEMENTS.md)):

| Guard | Fires in the final run | Effect |
|---|---:|---|
| Extraction checks | 153 requests read, 14 flags in 9 requests, 0 applied | A flag exposed the case_477 error that the evaluator had passed |
| Self-consistency | 1 of 10 comparisons is close | case_572 funds ad_131; WARN 2 to 0 |
| Exclusion guards | 9 proposals rejected in 5 requests | case_477 books the $116 block instead of nothing |
| On-screen text | 285 video frames carry their text | case_394 and case_627 fund an ad ($260 that sat unspent) |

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
- A shared cap limits the fill. It is not an objective. With only a budget, the ranked fill already buys the most outcomes. With shared caps, an optimizer could find another split, but the reference plans use the ranked fill.
- One mode searches: fixed booking options are bought whole, so the agent tries every legal combination and keeps the best one that fits the budget, the caps and the rate limit.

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
- Video frames: one every 4 s plus every segment boundary, 512 px wide (285 frames for 28 videos). With the 60 images, the index made 373 vision calls for $0.063.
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
- Creative checks read the frames inside the window that actually played, with each frame's summary and on-screen text. A close comparison asks three phrasings and needs all three to agree.

## Evaluation

There are no gold labels for the 500 scored requests, so four checks look at a run from different sides. Each one can catch an error the others miss.

| Check | What it compares | Final run | Where it is described |
|---|---|---|---|
| Sample gate | Our plans against the 37 worked plans | 37 / 37 | [TESTING.md](TESTING.md) |
| Independent evaluator | Each plan against a raw SQL recompute of eligibility, metrics, caps and budget (`ca-eval`, which never imports the engine) | 500 PASS, 0 WARN, 0 FAIL | `code/README.md` "How the evaluator reviews decisions", [TESTING.md](TESTING.md) "Evaluator", `openspec/specs/plan-evaluation/spec.md` |
| Twin check | Pairs of requests that differ in one fact must differ in the plan | 0 WARN (was 2) | [IMPROVEMENTS.md](IMPROVEMENTS.md) fix 3 |
| Adversarial review | An LLM solves 43 sampled requests from the raw records | 28 agree, 15 disagree; 7 checked, 2 real errors fixed | `code/evaluation/adversarial_review.md` |

The verdict of every case is in `code/evaluation/evaluation.md`. The evaluator shares the agent's reading of the data, so it passed case_477 while a reviewer misread emptied that plan. The extraction flags found that error. [TRADEOFFS.md](TRADEOFFS.md) lists the limits of these checks.

## Reproducibility

- Every LLM and decision-model response is cached by hash of model, request and parameters.
- Replay mode reads only the cache: the same `output.csv`, byte for byte, with no network.
- Postgres keeps the dataset, run logs, decisions, model calls, cache and evaluation verdicts.

## From one run to a persistent agent

The scored run is a batch. A marketing agent in production runs every day against new reports, new media and real money. The `campaign-ops` layer keeps the same rule: models advise, code decides about money, and every change is measured. [PRODUCTION.md](PRODUCTION.md) has the full table and the commands.

- Spend: a guard holds plans above a threshold for a person. At $150, 74 of 500 plans (19% of the spend) wait for approval, and a kill switch stops all of them.
- Freshness: a new report affects at most 1 of the 500 cases, so the queue replans only that case, for 0.2% of the tokens of a full rerun.
- Learning: the 23 flags of the final run go to a review queue. Each resolved flag becomes a regression case, so the 297 unparsed sentences can shrink run by run.
- Safety of releases: the plan-diff gate shows the 4 plans that moved among 237 changed rows.
- Exploration: in 105 of 412 funded cases the greedy winner has P(best) below 0.8. In simulation, Thompson sampling finds the true best pair in 99.1% of runs after 20 rounds, against 92.7% for greedy.
- Media: a content-hash scan of the 88 assets takes under 0.1 s and queues only new or changed files.

## Related

[ARCHITECTURE.md](ARCHITECTURE.md), [PLAN.md](PLAN.md), [ADR 0003](adr/0003-generator-emulation-and-decision-cascade.md), OpenSpec change `openspec/changes/archive/2026-12-13-campaign-agent-architecture/`.

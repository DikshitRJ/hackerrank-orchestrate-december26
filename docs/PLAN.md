# Plan

## Goals

1. `output.csv` with the best possible plan for each of the 500 scored requests.
2. Byte-identical reruns from the response cache.
3. Submission files: `code.zip` (code, `evaluation.md`, `usage_report.md`, traces), `chat_transcript.zip`, `output.csv`.

## Milestones

OpenSpec change: `openspec/changes/campaign-agent-architecture/`. Tracking issue #25. Numbers below are GitHub issues.

```mermaid
gantt
    title Milestones
    dateFormat YYYY-MM-DD
    section M1 Foundation
    Workspace, CI, Postgres (#1 #2 #3)       :done, m1, 2026-12-13, 1d
    section M2 Data
    Seed and case bundles (#4 #5)            :m2, after m1, 1d
    section M3 Engine
    Evidence, solver, analyses (#6 to #9)    :m3, after m2, 3d
    section M4 Models
    Rules, Laya, cascade (#10 #11 #12)       :m4, after m2, 3d
    Media index and checks (#13 #14)         :m4b, after m1, 2d
    section M5 Output
    Store, output, writer, agent (#15 to #19):m5, after m3, 2d
    section M6 Evaluation
    Evaluator, adversarial review (#20 #21)  :m6, after m5, 2d
    section M7 Delivery
    Compose run, docs, full run (#22 to #24) :m7, after m6, 1d
```

## Task graph

```mermaid
flowchart LR
    t1["#1 workspace"] --> t2["#2 CI"]
    t1 --> t3["#3 compose postgres"]
    t3 --> t4["#4 seed"]
    t4 --> t5["#5 loaders, bundle"]
    t5 --> t6["#6 evidence"]
    t6 --> t7["#7 greedy solver"]
    t7 --> t8["#8 solver modes"]
    t5 --> t10["#10 rule parsers"]
    t10 --> t8
    t6 --> t9["#9 A/B, video, tests"]
    t1 --> t11["#11 Laya client"]
    t4 --> t15["#15 store, replay"]
    t8 --> t12["#12 cascade"]
    t10 --> t12
    t11 --> t12
    t15 --> t12
    t1 --> t13["#13 media index"]
    t10 --> t14["#14 creative checks"]
    t13 --> t14
    t15 --> t16["#16 traces, usage"]
    t1 --> t17["#17 output crate"]
    t9 --> t18["#18 writer, validators"]
    t15 --> t18
    t17 --> t18
    t8 --> t19["#19 campaign-agent"]
    t9 --> t19
    t12 --> t19
    t14 --> t19
    t16 --> t19
    t18 --> t19
    t4 --> t20["#20 evaluator"]
    t15 --> t20
    t17 --> t20
    t19 --> t21["#21 adversarial review"]
    t19 --> t22["#22 compose services"]
    t20 --> t22
    t22 --> t23["#23 README, docs"]
    t23 --> t24["#24 full run, packaging"]
```

## Current focus

- Done: #1, #2, #3 (Rust workspace, CI, Postgres service).
- In progress: #13 media index (full gemma4 run, about 2 h for 88 assets and 694 frames).
- Ready to start in parallel: #4 seed, #11 Laya client, #17 output crate.

## Open questions

| Question | Effect | Default |
|---|---|---|
| Writer model for the final run | Text quality and cost | Cloud model through the OpenAI-compatible endpoint |
| Audio transcripts for videos | Few cases depend on speech | Not in version 1 |

## Learned

- 2026-12-13: The greedy rule matches 37/37 sample plans and 270/270 metric rows. Rounding is half-even on the exact value.
- 2026-12-13: Latest-wins report choice is right on 82 of 84 multi-report deliveries. case_164 and case_323 need signed-report precedence.
- 2026-12-13: Spec review found 12 gaps (contribution terms, two secondary checks, cohort bounds, crops). All are in the specs now.
- 2026-12-13: gemma4:12b frames take about 12 s with thinking off and a short prompt (22 s with the long prompt). Frames must stay 100 ms before the end and use full-range YUV for ffmpeg MJPEG.
- 2026-12-13: `sqlx` 0.9.1 accepts `libsqlite3-sys` below 0.41, so `rusqlite` stays at 0.43.

## Done log

| Date | Item |
|---|---|
| 2026-12-13 | Dataset analysis, rule spike, OpenSpec change, issues #1 to #25 |
| 2026-12-13 | Spec PR #26 merged after review |
| 2026-12-13 | Rust workspace, CI, Postgres compose service, docs |

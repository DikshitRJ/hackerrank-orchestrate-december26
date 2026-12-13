# Production layer

The submission answers 500 requests once. A persistent marketing agent plans every day, with real money, new reports and new media. `ca-ops` and its `campaign-ops` binary add what that needs. They read the agent's outputs and write only to the `ops` schema in Postgres, so they cannot change a plan, and `output.csv` stays byte-identical.

Every number below was measured on the final run of the 500 scored requests. Each module page gives the exact command.

## What each part brings

| Part | Problem in production | Measured on the final run |
|---|---|---|
| [guard](production/guard.md) | A plan books real spend with no check | At the default $150 threshold, a person reads 74 of 500 plans (15%), which hold 19% of the spend. 0 final plans are blocked. The kill switch blocks all 500. |
| [queue](production/queue.md) | A new report means a full rerun, and a crash loses work | One report affects at most 1 of the 500 cases, so a targeted replan uses about 7,485 tokens, 0.2% of a full rerun. 1,000 duplicate jobs out of 1,000 are suppressed. Up to 1,238 jobs/s with 8 workers. |
| [flags](production/flags.md) | A doubtful sentence or a rejected guess hides in 500 trace files | A reviewer reads 23 rows from 13 cases. Import takes 0.10 s, and a second import adds 0 rows. Resolved flags go to `code/golden/resolved_flags.jsonl`, the regression set. |
| [monitor](production/monitor.md) | A release changes plans nobody looked at | The gate cuts 237 rows with text changes down to the 4 plans that moved, in 14 ms. 10 thresholds on run health; metrics on 500 traces take 25 ms. |
| [bandit](production/bandit.md) | The greedy plan never tests a runner-up, so a noisy first result can lock in the wrong ad | In 105 of 412 funded cases the winner has P(best) below 0.8. In simulation, greedy ends on the wrong pair in 7.30% of runs after 20 rounds and Thompson sampling in 0.89%. Outcomes are 0.4% lower at 20 rounds and 1.0% higher at 100. |
| [media](production/media.md) | Each new asset needs a vision call, and a rebuild re-describes all of them | A scan hashes 88 assets (23.4 MB) in 21 to 68 ms and finds 0 changes. It queues only new or changed files, which avoids the $0.063 of a full rebuild. OCR and speech-to-text run when `tesseract` or `whisper` is installed. |

## How the parts fit

```mermaid
flowchart LR
    REP["New or corrected report"] -->|"queue ingest"| Q["ops.jobs"]
    UP["New media file"] -->|"media scan --enqueue"| Q
    Q -->|"queue work: replan"| A["campaign-agent --case"]
    Q -->|"index_media"| MI["Media index"]
    A --> T["Trace + plan"]
    T -->|"flags import"| FL["ops.flags review queue"]
    FL -->|"flags resolve"| GS["Golden set"]
    T -->|"bandit recommend"| B["Exploration split"]
    T --> G{"guard check"}
    B --> G
    G -->|bookable| BOOK["Book"]
    G -->|"above threshold"| AP["ops.approvals: a person approves"]
    G -->|"kill switch, overspend"| BL["Blocked"]
    T -->|"monitor check, monitor gate"| REL{"Release gate"}
    GS --> REL
```

- A report or a media file creates a job. The queue keeps one open job per key, retries a failure with backoff, and lets several workers claim jobs with `FOR UPDATE SKIP LOCKED`.
- The worker replans only the affected case with the new `as_of`.
- Every plan, including a bandit split, goes through the guard. Nothing is booked when the kill switch is on.
- Flags from the traces go to a review queue. A resolved flag joins the golden set, so the same mistake becomes a test.
- Before a release, `monitor gate` compares the new output with the old one. A changed plan must be on the allow list.

## Commands

```bash
export DATABASE_URL=postgres://campaign:campaign@localhost:5432/campaign
campaign-ops migrate
campaign-ops guard check --output output.csv --requests dataset/marketing_requests.csv --dry-run
campaign-ops queue ingest --report-ids <id,...>
campaign-ops queue work --command 'campaign-agent --case {case_id}' --concurrency 4
campaign-ops flags import --traces code/traces
campaign-ops monitor gate --baseline old.csv --candidate output.csv --allow allowed.txt
campaign-ops bandit recommend --traces code/traces --requests dataset/marketing_requests.csv --case case_572
campaign-ops media scan --media-dir dataset/media --index code/media_index/media_index.sqlite --enqueue
```

## Limits

- The layer is not connected to an ad platform. A bookable plan is a row in `ops.approvals`, not a purchase.
- The queue worker runs the agent as a command. It does not yet run inside a workflow engine with timers.
- The bandit numbers come from a simulation with the observed rates as the true rates. A live test can differ.
- OCR and speech-to-text were not run on real media, because `tesseract` and `whisper` are not installed on the build machine.
- See [ADR 0005](adr/0005-production-operations-layer.md) for the design choice and its costs.

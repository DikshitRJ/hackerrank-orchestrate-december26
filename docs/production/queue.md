# Job queue

## Problem it solves

The agent answers a fixed batch of requests once.
New and corrected reports arrive later.
A full rerun of 500 cases pays for model calls on cases that did not change.
A script that stops halfway loses its place.

## What it does

- Keeps jobs in `ops.jobs` in Postgres.
- Keeps one open job per kind and key.
- Gives each job to one worker with `FOR UPDATE SKIP LOCKED`.
- Retries a failed job after `30 s * 2^attempts`. After 5 attempts the job is `failed`.
- Returns a job to the queue when its worker sends no heartbeat for 5 minutes.
- Finds the cases that a report affects and queues one `replan` job per case.
- Adds later reports to the open job of a case. A running job then runs once more.

A report affects a case when its delivery ran in a scope of the case.
It also affects a case whose question names the delivery.
The new `as_of` is the later of the case `as_of` and the report date.

## Commands

Set `DATABASE_URL`. Run from the repository root.

```bash
campaign-ops queue ingest --report-ids outcome-report_4979,outcome-report_4980
campaign-ops queue work --command 'echo replan {case_id} {as_of}' --once --concurrency 4
campaign-ops queue status
```

`ingest` accepts outcome and secondary report IDs. `--dataset` sets the dataset folder.
`work` runs the command through `sh -c`. Exit code 0 completes the job.
`--kinds` sets the job kinds. The default is `replan`.
`--once` stops when no job is ready. Without it the worker waits for more jobs.

## Numbers

### Cases that one report affects

```bash
cargo test -p ca-ops --release --locked --test queue fan_out -- --ignored --nocapture
```

```text
reports=6764 cases_per_report_avg=0.745 max=Some(1) reports_by_case_count={0: 1723, 1: 5041}
```

One report changes at most 1 of the 500 scored cases.
1,723 reports change no scored case.

### Model tokens that a targeted replan avoids

```bash
jq -s '{cases:length, calls:(map(.model_calls|length)|add),
  input:(map([.model_calls[].input_tokens]|add//0)|add),
  output:(map([.model_calls[].output_tokens]|add//0)|add)}' code/traces/case_*.json
```

```text
{ "cases": 500, "calls": 806, "input": 3616415, "output": 125962 }
```

A case uses 7,485 tokens on average.
A full rerun uses 3,742,377 tokens.
A replan for one report uses about 7,485 tokens, which is 0.2% of a full rerun.
These are trace averages. They are not a measurement of a live replan.

### Throughput

```bash
DATABASE_URL=postgres://campaign:campaign@localhost:5432/campaign \
  cargo test -p ca-ops --release --locked --test queue throughput -- --ignored --nocapture
```

The test queues 1,000 jobs, sends each a second time, then claims and completes them.
This is one run on local Postgres:

```text
workers=1 jobs=1000 duplicates_suppressed=1000 enqueue_s=1.25 claim_complete_s=7.24 total_s=8.49 jobs_per_s=118
workers=4 jobs=1000 duplicates_suppressed=1000 enqueue_s=1.30 claim_complete_s=1.15 total_s=2.45 jobs_per_s=408
workers=8 jobs=1000 duplicates_suppressed=1000 enqueue_s=0.30 claim_complete_s=0.50 total_s=0.81 jobs_per_s=1238
```

The queue suppressed all 1,000 duplicates in each run.
Three runs gave 91 to 118 jobs/s with 1 worker, 201 to 408 with 4, and 716 to 1,238 with 8.
Other work ran on the machine, so the rates vary.

## Limits

- `campaign-agent` has no `as_of` option. A real replan needs that option or a wrapper that sets it.
- The queue does not start a replan by itself. A person or a feed calls `ingest`.
- Peer ad reports queue no job. Peer records are references and never receive budget.
- A job runs at least once. A command must be safe to run twice.
- Command values can contain only letters, digits and `_.:-`.
- Finished jobs stay in the table. There is no cleanup command.

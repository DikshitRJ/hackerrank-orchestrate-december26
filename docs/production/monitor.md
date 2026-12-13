# Monitor and release gate

## Problem it solves

A run writes 500 trace files and one output file. Nobody reads them all. A code change can move money in a few cases, and a text diff hides those cases in rewritten rationales.

## What it does

- `metrics` counts what the agent did not read, did not apply or did not fund. It also sums model calls and tokens for each purpose.
- `check` compares the metrics with limits and fails on each breach.
- `gate` compares the allocations of two output files. It fails on each changed case that the allow file does not name.

The commands read files only. They need no database and call no model.

## Commands

```sh
campaign-ops monitor metrics --traces code/traces --output output.csv [--format json|prom]
campaign-ops monitor check --traces code/traces --output output.csv --thresholds code/crates/ops/thresholds.json
campaign-ops monitor gate --baseline old.csv --candidate output.csv [--allow allow.txt]
```

A threshold key is a metric name with `_max` or `_min`, for example `zero_funded_max`. The limit itself passes. An unknown key is an error.

The allow file has one case ID on each line. A line that starts with `#` is a comment. A case that is present in only one file is a change.

## Numbers

Measured on 2026-12-13 on the final run of 500 cases, release build, 24 CPU threads. The baseline is the output of the first release.

| Result | Value |
|---|---|
| Rows with any text difference between the two outputs | 237 |
| Cases with a changed allocation | 4 |
| Time of `gate`, median of 7 runs | 14 ms |
| Time of `metrics` on 500 traces, median of 7 runs | 25 ms (maximum 133 ms) |

The gate reduces a review of 237 rows to 4 cases.

```text
$ campaign-ops monitor gate --baseline output.before-frames.csv --candidate output.csv
BLOCKED case_394: [] -> [ad_193@scope_896=$130.00]
BLOCKED case_477: [] -> [ad_12@scope_568=$116.00]
BLOCKED case_572: [ad_132@scope_1337=$120.00] -> [ad_131@scope_1337=$120.00]
BLOCKED case_627: [] -> [ad_203@scope_1377=$130.00]
500 cases compared, 4 changed, 4 blocked
Error: unexplained plan changes: case_394, case_477, case_572, case_627
```

With the four IDs in the allow file, the last line is `500 cases compared, 4 changed, 0 blocked` and the exit code is 0.

`campaign-ops monitor metrics --traces code/traces --output output.csv` gives these values.

| Metric | Value | Limit in `thresholds.json` |
|---|---|---|
| cases | 500 | min 500 |
| unparsed_sentences (mean 0.59, maximum 8 for one case) | 297 | max 310 |
| flags | 14 | max 15 |
| zero_funded | 17 | max 18 |
| rejected_exclusions | 9 | max 10 |
| kept_close_calls | 0 | max 1 |
| template_narratives | 0 | max 1 |
| rejected_drafts | 9 | max 10 |
| cache_hit_rate | 0.998 | min 0.99 |
| total_funded_usd | 61322 | min 61000 |
| model_calls | 806 | none |
| input_tokens | 3616415 | none |
| output_tokens | 125962 | none |

The narrative purpose uses 3355524 of the input tokens (93%).

```text
$ campaign-ops monitor check --traces code/traces --output output.csv --thresholds code/crates/ops/thresholds.json
10 thresholds hold for 500 cases
$ campaign-ops monitor check ... --thresholds strict.json   # {"zero_funded_max":10,"flags_max":15}
Error: breached: zero_funded_max (value 17, limit 10)
```

## Limits

- The gate compares allocations only. It ignores the rationale, the metrics and the evidence columns.
- The gate does not decide whether a change is correct. A person writes the allow file.
- The token counts include cached calls. They are not the cost of a new run.
- Flags and rejected exclusions come from the text of the trace lines. A change of that text in the engine needs a change here.
- The limits fit this set of 500 cases. A different set needs its own limits.

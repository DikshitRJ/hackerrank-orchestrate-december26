# Flag review queue

## Problem it solves

A trace records the places where the agent could not apply a rule, or had to overrule a model.
These records sit in 500 separate files. A person cannot find or close them there.

## What it does

`flags import` reads the traces and puts each flag in the table `ops.flags`.
A reviewer resolves a flag with a verdict and a resolution.
The answer is appended to the golden set, `code/golden/resolved_flags.jsonl`.

| Kind | Trace record |
|---|---|
| `extraction_not_applied` | a decision that starts with `llm extraction: not applied:` |
| `exclusion_rejected` | a rejected entry `exclusion of ad_N rejected (...)` |
| `close_call_kept` | a close call that ends with `verdicts kept` |
| `template_narrative` | `narrative.source` is `template` |

## Commands

Run the commands from the repository root. Set `DATABASE_URL`.

```sh
campaign-ops flags import --traces code/traces
campaign-ops flags list --status open --kind extraction_not_applied
campaign-ops flags resolve 13 --verdict real --resolution "count rule" --by alice
```

`resolve` takes `--golden <path>` to write to another file.
The golden file holds two flags that were checked by hand before this queue existed.
Case 477 is a real flag: the count-of-one guard fixed it, and the case now books the $116 block.
Case 307 is a false alarm: the `one_block` mode already holds the rule.

## Numbers

Measured on the 500 final traces with a release build and a local Postgres 18.

```text
$ campaign-ops flags import --traces code/traces
files 500, flags 23, added 23, cases 13, seconds 0.10
$ campaign-ops flags import --traces code/traces
files 500, flags 23, added 0, cases 13, seconds 0.03
```

Counts from `campaign-ops flags list --kind <kind>`:

| Kind | Flags | Cases |
|---|---|---|
| `extraction_not_applied` | 14 | 9 |
| `exclusion_rejected` | 9 | 5 |
| `close_call_kept` | 0 | 0 |
| `template_narrative` | 0 | 0 |
| total | 23 | 13 |

A reviewer reads 23 rows from 13 cases, and not 500 trace files.

The traces hold 297 sentences that the rule parser did not parse.
14 of them (4.7%) became a flag.
The count matches the quote of each extraction flag against the sentences of its case:

```sh
python3 -I -c 'import json,glob
total=0; hit=set()
for f in glob.glob("code/traces/case_*.json"):
    t=json.load(open(f)); left=t["spec"]["leftovers"]; total+=len(left)
    for s in t["cascade"]["decisions"]:
        if s.startswith("llm extraction: not applied: "):
            q=s[s.rfind(" (")+2:-1].strip().rstrip(".")
            hit.update((f,i) for i,l in enumerate(left) if q in l)
print(total, len(hit))'
# 297 14
```

## Limits

- A sentence without a flag is not proven correct. The queue only holds what a trace records.
- No final trace has a close call or a template narrative, so tests cover those two kinds.
- A resolved flag cannot be opened again. No command sets the status `dismissed`.
- The golden set does not add a second line for the same case, kind and text.
- Import adds rows. It does not remove a flag that a newer trace no longer has.

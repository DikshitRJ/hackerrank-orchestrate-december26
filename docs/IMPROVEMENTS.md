# What we fixed after the first release

After the first release we found four ways the agent reached a wrong plan without any error. This page shows each one with the real case that exposed it, the fix, and what the fix changed in the final run. Every number comes from a full run of the 500 scored requests (`code/evaluation/`, `code/traces/`).

## Results

| Measure | First release | Now |
|---|---:|---:|
| Evaluator verdicts (PASS / WARN / FAIL) | 498 / 2 / 0 | 500 / 0 / 0 |
| Worked samples that match | 37 / 37 | 37 / 37 |
| Requests that fund nothing | 20 | 17 |
| Plans that changed | | 4 |
| Budget that now goes to the right ad | | $496 |
| Cost of a live run from an empty cache | $0.32 | $0.42 |
| Cost with the one-time media index | $0.38 | $0.49 |
| Replay of the recorded run | matches | matches |

The $496 has two parts. $376 was left unspent in three requests and now funds an ad that meets the client's rules. $120 moved from the wrong ad to the right one. The four fixes cost $0.10 more per full run, about $0.0002 per request.

```mermaid
flowchart LR
    Q["Request text"] --> P["Rule parsers"]
    P -->|"297 sentences no parser reads"| X["4. Extraction:<br/>apply a checked cap or count,<br/>flag the rest"]
    P --> R["LLM reviewer:<br/>proposed exclusions"]
    R --> G["2. Exclusion guards:<br/>quote, pair, restricting word,<br/>no count rule"]
    M["Media index"] -->|"1. On-screen text per frame"| C["Creative checks"]
    C -->|"no clear winner"| S["3. Self-consistency:<br/>3 phrasings must agree"]
    X --> E["Engine: allocation"]
    G --> E
    S --> E
```

## 1. Videos are judged on the text they show

Problem: for each video frame, the media index holds a one-line summary and a list of on-screen text. The creative checks read only the summary. A requirement about exact wording on screen could not be proved, so the ad failed the check.

Example: case_394 requires the played footage to show the pickup-time step. At 7102 ms the frame shows "Pickup time", "ASAP in 3–6 mins" and the scheduled-time options, but the summary did not quote them. Both ads failed, and the request funded nothing.

Fix: the checks and the explanation writer now get each frame's on-screen text, for example `[7102 ms] ... On screen: "Pickup time" (top); "ASAP in 3–6 mins" (middle).` (`agent/src/facts.rs`, `frame_text`).

Result:

| Case | Before | After | Evidence the check now cites |
|---|---|---|---|
| case_394 | nothing funded | ad_193, $130 | "Pickup time", "ASAP in 3–6 mins" at 7102 ms |
| case_627 | nothing funded | ad_203, $130 | "Release notes draft", "Highlights" at 10758 ms |

Cost: about 0.8M more input tokens per full run, about $0.09. This fix accounts for most of the cost increase.

## 2. An exclusion must quote a sentence that forbids something

Problem: the LLM reviewer may propose an exclusion for a sentence that no parser reads. Code already required an exact quote and a known (ad, market) pair. The reviewer still marked plain instructions as exclusions, and the longer prompts from fix 1 made this more frequent.

Examples:

| Case | Sentence the reviewer quoted | What it did |
|---|---|---|
| case_636 (sample) | "First book the current Copilot ad with mature results up to the Northeast rollout cap." | Excluded the ad the sentence asks us to book. The sample failed. |
| case_358 | "The audited rate must be at least 82%." | Excluded an ad for a threshold the engine already checks |
| case_643 | "Stripe must commit today's budget for the US Eastern Payment Link rollout." | Excluded the rollout the client wants to fund |
| case_477 | "Seattle has two fixed Starbucks pickup bookings and can reserve only one." | Excluded both bookings, so nothing was funded |

Fix: an exclusion now needs a restricting word in its quote (not, no, only, except, without, avoid and similar). A quote that only limits a count to one, with no negation, is a count rule and is rejected. The engine's booking modes hold that limit already (`agent/src/constraints.rs`, `restricts` and `count_rule`). Six quotes from the data and two made-up sentences are unit tests.

Result: the guards rejected 9 proposed exclusions in 5 cases (case_126, case_228, case_358, case_477, case_643). All real exclusions still pass. case_477 now books the $116 block: 116 / 1183.49 × 187 = 18.3, rounded down to 18 projected orders, against 12 for the $57 block. In case_126 and case_228 the plan still funds nothing, because every ad also fails its creative requirement.

## 3. Close creative calls are settled by self-consistency

Problem: when no ad clearly meets a creative requirement, the agent asks the decision model which ad matches best. It accepts the answer only when the winner holds 85% of the probability given to the ads. Below that bar the agent keeps its earlier verdicts. The model's confidence also changes with the wording of a question.

Example: case_572 and case_64 have the same two ads and different requirements:

| Case | Requirement | ad_131 copy | ad_132 copy |
|---|---|---|---|
| case_572 | "first sandbox publish walkthrough copy" | "Use the sandbox exercise to take your first campaign from draft to published." | "3M+ views and no conversions?" |
| case_64 | "views-without-conversions creative and copy" | same | same |

ad_131 is the walkthrough, so case_572 should fund it. A direct check failed ad_131 at 0.96 confidence. The comparison picked ad_131 with only a 0.65 share, below the bar. The plan funded ad_132, the same ad as case_64. The twin check flagged both cases as WARN.

Fix: when the first comparison is below the bar, the agent asks two more phrasings of the same question. It accepts the winner only when all three name the same ad, and each gives it more than half of the ad probability (`agent/src/constraints.rs`, `PHRASINGS` and `consensus`). The first phrasing is the original question, so the recorded answers stay valid, and a clear first answer costs no extra call.

Result: all three phrasings pick ad_131, with a mean share of 0.76. case_572 now funds ad_131 with $120, and case_64 still funds ad_132. WARN goes from 2 to 0. Of the 10 comparisons in the run, only this one was close, so the fix added 2 calls and 1,673 input tokens, less than $0.001.

## 4. Unparsed sentences are read, and the doubtful ones are flagged

Problem: 297 sentences in 153 requests match no rule parser. Before this fix, a sentence that set a cap or a count in a new phrasing was silently ignored. This is how the fixed booking options of case_293 and case_442 were missed until the adversarial review.

Fix: one LLM call per request classifies each unparsed sentence as context, covered, a minimum outcome count, a shared spend cap, or another constraint (`agent/src/extract.rs`, `prompts/extract.md`). Code applies a count or a cap only when all of these are true:

- The quote is word for word in the sentence.
- The number is in the quote.
- The ads are pairs of the request.
- The rules did not set that field.

Any other constraint goes into the trace as "not applied", for a reviewer to check. The flags do not go into the client text.

Result:

| Measure | Value |
|---|---:|
| Requests read | 153 |
| Sentences classified | 297 |
| Caps or counts applied | 0 |
| Sentences flagged "not applied" | 14, in 9 requests |
| Cost | $0.020 (105k input, 19.6k output tokens) |

No cap or count passed the checks, so no plan changed through this path. The flags are what count. One of them pointed at the case_477 bug in fix 2, which our evaluator had passed. We checked two of the 14 flags. case_477 was a real error and is fixed. case_307 is a false alarm, because its one-block mode holds the rule. The other 12 are listed in the traces as open review items.

A first version of the prompt flagged 16 sentences in the 37 samples, and almost all were false alarms. "Boston is closed for this buy" was one, though no Boston market is in that request. The prompt now says that a market with no candidate pair is already covered by the data. The sample flags fell to 3, all of them real booking-order rules.

## What the evaluator missed, and why it matters

Our evaluator passed case_477 before the fix. It recomputes the plan from the same exclusions the agent accepted, so it inherits the reviewer's misread. The extraction flag found the error, and the evaluator did not. A check that shares the agent's inputs cannot find errors in those inputs. Each new guard is a separate check that does not trust the reviewer.

## How each fix was tested

- A red test first, then the fix: `video_frames_carry_their_on_screen_text`, `only_a_restricting_sentence_grounds_an_exclusion`, `a_close_call_settles_only_when_every_phrasing_agrees`, and `a_number_must_be_stated_in_the_quote`.
- The 37 samples after each change, before any full run.
- A full run of the 500 requests, the evaluator, and a byte-for-byte replay from the recordings.
- A diff of `output.csv` against the previous run. We read every changed plan against the raw records. Only the 4 plans above changed.

## Related

- [TRADEOFFS.md](TRADEOFFS.md): the limits that remain
- [IDEA.md](IDEA.md): the approach and the allocation rule
- [TESTING.md](TESTING.md): the test strategy

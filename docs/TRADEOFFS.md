# Tradeoffs, bottlenecks and weak points

This page says where the agent is slow, expensive, fragile or wrong. The figures come from the final run of the 500 scored requests (`code/traces/`, `code/evaluation/`).

## Design tradeoffs

| Choice | What we gain | What we give up |
|---|---|---|
| Rules make every allocation. Models can only remove a pair that breaks a stated requirement. | The plans match all 37 worked samples. A model error cannot add money to a pair. | The agent does not generalize well. A request type the rules do not know falls back to the greedy rule. For example, fixed booking options were funded as $62/$58 until the adversarial review found them. |
| Hand-written parsers for the request text (`ca-spec`) | Exact numbers, caps and modes, with no model call | 297 sentences in 153 requests match no parser. The extraction step applies a cap or a count only when the quote and the number check out, and it flags the rest. A flag needs a person to read it. |
| Comparisons explain and recommend, and never move money | Allocations stay tied to each ad's own confirmed evidence, as in the worked plans. | A clear A/B winner does not change the plan by itself. A client who expects "fund the winner" can disagree. |
| A decision model first, then the LLM, with a 0.85 confidence bar | Cheap answers for easy checks. A doubtful answer goes to a stronger reader. | The decision model's confidence changes with the phrasing of a question. A check near 0.85 can flip between runs. |
| The writer may only state numbers and IDs from the fact pack | No invented figures in the rationales | The check proves that each number exists, not that the sentence uses it correctly. 9 cases had a draft rejected. 1 case uses the plain template text. |
| Recordings keyed by a hash of the model, its parameters and the prompt | A replay is free and byte-identical. | Any change to a prompt or to the fact pack misses the recordings. Adding the frame text called the models again 301 times. A replay with other model settings stops with an error. |
| Media described once, offline, into `media_index.sqlite` | A plan run makes no vision call. | The agent trusts the descriptions. Nothing checks them against the pixels. |

## Bottlenecks

- Tokens: the narrative calls use about 96% of the input tokens (about 6,700 tokens per request). The fact pack is the cost driver, and the on-screen text added about 0.8M input tokens.
- Cost: a full live run from an empty cache costs about $0.42, and the media index cost $0.06 once. The total is $0.49, or $0.00098 per request, at $0.10 and $0.50 per million input and output tokens.
- Vision: local models took 12 to 22 s per frame, so the index was built with gpt-6-luna (373 calls). A new media file needs a vision call before any plan can use it.
- The evaluator's SQL checks need Postgres. Without `DATABASE_URL`, it checks only the budget arithmetic.

## Where the agent fails or is weak

- Close creative calls. Self-consistency now settles case_572 (three phrasings agree on ad_131), and no WARN is left. The three phrasings go to the same model, so they share its blind spots. A close call where the model is wrong in every phrasing still funds the wrong ad.
- The LLM reviewer misreads sentences. It marked a booking instruction (sample case_636), a rate floor (case_358) and a funding statement (case_643) as exclusions, and it read "can reserve only one" as excluding both bookings of case_477. Code guards reject these now: the `forbids` flag, a word-for-word quote, a known pair, a restricting word in the quote, and no bare count of one. The guards rejected 9 proposals in 5 cases in the final run. They are heuristics. A new kind of misread can pass them.
- Video evidence is sampled. Frames are taken every 4 s and at segment bounds, at 512 px wide. Text that shows between two frames, or small text, can be missed. There is no audio transcript, so spoken claims are not checked.
- Unknown request templates. The fixed booking options (case_293, case_442) show the risk: an unparsed template gives a plan that looks valid and is wrong. The extraction step now reads the 297 unparsed sentences and flags 14 of them in 9 requests. We checked 2 of the 14 (one real error, one false alarm). The other 12 are not checked.
- 17 requests fund nothing. Most are correct (pending or failing evidence, or a requirement no ad meets), but each one rests on a single failed check. case_477 was one of them until fix 2 in [IMPROVEMENTS.md](IMPROVEMENTS.md).

## Limits of our own checks

- The evaluator was written with the agent and shares its reading of the data. A PASS means the plan agrees with our recomputation, not that it is right. case_477 passed while its plan funded nothing because of a reviewer misread.
- The evaluator compares the structure of comparisons and recommendations, not their prose.
- The adversarial review solves 43 scored cases with an LLM from the raw records. It disagrees on 15. We checked 7 of them: in 5 the agent was right, and 2 were real errors that we fixed (the booking options). The other 8 are not checked.
- The twin-request check finds plans that should differ and do not. It cannot tell which of the two plans is wrong.

## Related

- [IDEA.md](IDEA.md): the approach and the rules
- [PLAN.md](PLAN.md): open questions and what we learned
- [TESTING.md](TESTING.md): the tests behind each claim

# Design

## Context

See proposal.md for motivation. Facts that shape the design:

- The dataset is synthetic and templated. A Python spike of a greedy rule matched all 37 sample allocations, so the reference answers are rule-generated.
- The scored set differs from the samples: 248 of 500 cases have ad limits, 184 limits are published or effective after the cutoff, 96 cases have A/B tests, 26 have video segments, and questions embed shared caps, block quotes, contribution terms, minimum counts and test prices. Scored cases come in near-duplicate pairs.
- Laya (421M ModernBERT) answers choice, score and yes/no questions through `POST /v1/systemone`, up to 64 per call, with probabilities and confidence. It is reliable on single-hop text classification and weak on two-hop matching.
- The user runs an OpenAI-compatible LLM and wants Rust, rig-core, Docker Compose and Postgres for data, logs and evals.

## Goals / Non-Goals

**Goals:**
- Emulate the reference rules for every structured field; spend model calls only where rules cannot decide.
- Byte-identical reruns from a shipped response cache.
- A self-check loop (sample conformance, pair consistency, independent evaluator) that guides development without gold labels for the scored set.

**Non-Goals:**
- Hand-labelling scored cases or editing `output.csv`.
- Audio transcription in the first version (videos are judged from frames and on-screen text).
- A general marketing agent beyond this dataset's request types.

## Decisions

### D1. Generator emulation over open reasoning
Structured fields come from Rust code that reproduces the reference rules. The LLM never produces numbers or allocations. Alternative: an LLM agent that reasons over tools end to end. Rejected: it is non-deterministic, costs more tokens, and cannot beat a rule that already scores 37 of 37.

### D2. Workspace layout
`code/` is a Cargo workspace:

| Crate | Responsibility |
|---|---|
| `data` | Postgres (sqlx) and SQLite (rusqlite) loaders behind one trait, typed records, `CaseBundle` with visibility flags |
| `media` | `MediaFacts` types; `build-media-index` binary (ffmpeg frames plus gemma4 vision) |
| `decide` | `DecisionClient` for systemone, question builders, calibrated thresholds |
| `spec` | rule parsers for question and limit text, unconsumed-fact check, `CaseSpec` |
| `engine` | evidence precedence, metrics, limits in force, solver modes, A/B, segments, asked figures, test design |
| `agent` | rig tools, LLM resolver, narrative writer, validators, templates |
| `store` | `run` and `eval` schema writes, response cache, trace export |
| `output` | contract types and CSV writer |
| `eval` | independent evaluator with direct SQL |

Binaries: `seed`, `build-media-index`, `campaign-agent`, `evaluate`.

### D3. Processing loop
Load once per campaign (30 campaigns) into memory, then process its cases sequentially in a stable order. Campaigns run as tokio tasks under a semaphore. Per case: S0 gather, S1 constraints, S2 evidence, S3 creative checks, S4 solve, S5 analyses, S6 narrative, S7 validate and log. S0 to S5 are pure functions of the bundle, the media cache and cached model answers.

### D4. Decision cascade
1. Rules: regex and keyword parsers for the request templates (11 large families cover about 380 cases; the rest form smaller families, including language and reference-delivery checks) and the known limit-note phrasings.
2. Laya: one batched systemone call per case for whatever rules left open, with `choice` questions that spell out both sides (yes/no questions showed a low bias). Accept when confidence clears a threshold calibrated on rule-labelled items.
3. LLM: rig agent with read-only tools plus `propose_constraint` and `exclude_pair`. The engine validates every proposal and re-solves.
An unconsumed-fact check (every amount, date and ID in the question must bind to a constraint) routes new sentence patterns to tier 3 instead of silently ignoring them.

### D5. Solver modes
`greedy_efficiency` (default), `indivisible_block`, `full_budget_alternatives` and `rollout_then_test`. All share constraint groups: scope caps, ad limits in force, shared caps and the budget. Ties break by metric, ad ID, then scope ID.

### D5b. Evidence edge cases
Net value uses the signed contribution in force minus the incentive when `outcome_value_usd` is empty. Every stated secondary check gates funding; the output row reports the request's named metric. Fixed cohorts with unresolved items get best and worst case rates. Deliveries of one ad and scope are pooled only under one event and measurement definition with no duplicate warning. `remaining_capacity` 0 blocks a pair.

### D6. Media facts
Index all 88 assets once with local gemma4 through Ollama (thinking off, temperature 0): image descriptions; video frames at every segment boundary and each second (scaled to 512 px), with on-screen text and its position. The index is a SQLite file, `code/media_index/media_index.sqlite`, with tables `media_assets`, `media_frames` and `media_index_meta`. The seeder copies it into the Postgres schema `dataset` like every source table, and the agent joins it on `ads.media_path`. For each distinct creative requirement found in limit notes and questions, ask targeted questions on the relevant frames, sampled three times and settled by majority. Rows carry the file hash, model and prompt version; unchanged assets are skipped. Signed crops are applied with ffmpeg before the targeted questions, so checks see the media as served.

### D7. Narrative with guard rails
The writer gets a compact fact pack (computed metrics, decisions, asked figures, citations) and returns structured slots, not free JSON. Validators check that every number appears in the facts, every ID exists and was visible, and every sub-question extracted in S1 is answered. One retry, then templates. Style follows the samples: two to four short sentences that name the chosen ad, the metric, the secondary result and why money stays unallocated.

### D8. Postgres layout
Schemas: `dataset` (seeded source tables, read-only to the agent role), `run` (runs, cases, decisions, tool calls, model calls, outputs), `eval` (checks and verdicts), `cache` (model responses keyed by hash). The seeder is a Rust binary using COPY, so types stay as in SQLite (dates as text) and loads are checksummed.

### D9. Compose services
`postgres` (named volume, health check), `seed` (one-shot), `agent` (`campaign-agent`, replay or live), `evaluate`, optional `ollama` (profile `local-models`, GPU) and `media-index` (profile `index`). By default the agent reaches the host Ollama through `host.docker.internal`. Outputs are bind-mounted back to the checkout.

### D10. Self-checks that replace gold labels
- Sample conformance score per column against `sample_output.csv`; allocations must stay at 37 of 37.
- Pair consistency over scored pairs.
- An independent evaluator path (direct SQL) that disagrees loudly with the engine.
- An adversarial review loop during development: an LLM solves a sampled scored case from its raw dump, and disagreements with the engine are reviewed and turned into rule tests.

## Risks / Trade-offs

- [Scored templates absent from samples may follow rules we guess wrong] → pair consistency, adversarial review per template, and the plan states which alternative reading would change it.
- [gemma4 misses fine visual details] → targeted questions per requirement, multiple frames and majority vote; low-agreement answers go to the LLM with the frame descriptions.
- [Laya misclassifies] → used only after rules, gated by calibrated confidence, and every Laya decision is logged for the evaluator.
- [Graders cannot run Docker] → SQLite loader and replay cache let `cargo run --release -p campaign-agent -- --replay` reproduce the file without containers.
- [Narrative quality depends on the writer model] → the writer is configurable; templates guarantee a valid, factual fallback.

## Migration Plan

Not applicable: new code. The Python starter stubs are removed in the first implementation task.

## Open Questions

- Writer model for the final run (cloud or local gemma4). It changes cost and text quality, not the architecture.

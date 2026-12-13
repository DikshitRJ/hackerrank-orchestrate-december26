# ca-agent

- Purpose: the `campaign-agent` binary and the per-case loop: rule spec, constraint cascade, engine, narrative, output row and trace.
- Public interface: `run::plan_case`, `run::Models`, `llm::Llm`, `facts::analyze`, `row`, `narrative`, `constraints`, `validate`.
- Structure:
  - `facts.rs`: runs the engine and builds the fact pack.
  - `row.rs`: allocations, metrics and evidence references, plus the template text.
  - `constraints.rs`: requirement checks (Laya, then the LLM, then one comparison of the ads when none meets, asked in three phrasings when it is close) and quoted exclusions for unbound sentences, with the restricting-word and count-rule guards.
  - `extract.rs`: classifies the unparsed sentences; applies a checked cap or minimum count and logs the rest as "not applied".
  - `narrative.rs`: the LLM draft, its validation, one retry, and the template fallback.
  - `llm.rs`: rig Chat Completions client with a response cache (`code/recordings/llm/<sha256>.json`).
  - `validate.rs`: number and record ID checks.
  - `adversarial.rs`: sampling, prompts, diff and report of the adversarial review.
  - `prompts/`: system prompts.
- Rules:
  - The LLM never writes numbers that are not in the fact pack.
  - An LLM exclusion must quote the request or a limit note word for word and name a known ad.
  - Replay mode reads only the cache; a miss falls back to the template.
- Run: `campaign-agent [--samples] [--no-llm] [--no-laya] [--replay] [--case case_N] [--limit N]`. It writes `output.csv`, `code/traces/<case>.json` and `code/traces/usage.json`. Extra request fields come from `LLM_PARAMS_JSON`, for example `{"seed":7,"reasoning_effort":"none","response_format":{"type":"json_object"}}` for local Ollama.
- Test: `cargo test -p ca-agent` (no model needed).

## Adversarial review

`adversarial-review` checks the engine with a second solver. It takes two scored cases for each solver mode and request template. The LLM gets the raw case bundle and `problem_statement.md`. Code diffs the reply against the rules-only engine plan.

- Run from the repository root: `cargo run --manifest-path code/Cargo.toml -p ca-agent --bin adversarial-review`. It writes `code/evaluation/adversarial_review.md`.
- `--replay` reads only recorded replies. `LLM_PARAMS_JSON` sets extra request fields.
- A failed call shows as `no answer`. The command fails when no case gets an answer.
- The largest prompt is about 26,000 characters. Give a local model a context of at least 10,000 tokens. A short window cuts records without an error.
- A disagreement is a lead for a person. It does not prove an engine error.
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)

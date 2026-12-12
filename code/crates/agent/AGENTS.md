# ca-agent

- Purpose: the `campaign-agent` binary and the per-case loop: rule spec, constraint cascade, engine, narrative, output row and trace.
- Public interface: `run::plan_case`, `run::Models`, `llm::Llm`, `facts::analyze`, `row`, `narrative`, `constraints`, `validate`.
- Structure:
  - `facts.rs`: runs the engine and builds the fact pack.
  - `row.rs`: allocations, metrics and evidence references, plus the template text.
  - `constraints.rs`: requirement checks (Laya, then the LLM) and quoted exclusions for unbound sentences.
  - `narrative.rs`: the LLM draft, its validation, one retry, and the template fallback.
  - `llm.rs`: rig Chat Completions client with a response cache (`code/recordings/llm/<sha256>.json`).
  - `validate.rs`: number and record ID checks.
  - `prompts/`: system prompts.
- Rules:
  - The LLM never writes numbers that are not in the fact pack.
  - An LLM exclusion must quote the request or a limit note word for word and name a known ad.
  - Replay mode reads only the cache; a miss falls back to the template.
- Run: `campaign-agent [--samples] [--no-llm] [--replay] [--case case_N] [--limit N]`. It writes `output.csv`, `code/traces/<case>.json` and `code/traces/usage.json`. Extra request fields come from `LLM_PARAMS_JSON`, for example `{"seed":7,"reasoning_effort":"none","response_format":{"type":"json_object"}}` for local Ollama.
- Test: `cargo test -p ca-agent` (no model needed).
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)

# ca-decide

- Purpose: decision-model wire types, the client for Laya (`/v1/systemone`) and the OpenAI Decisions API (`/v1/decisions`, `openai.rs`), the cache hook and threshold calibration.
- Public interface: `Request`, `Question`, `Response`, `Answer`, `MAX_QUESTIONS`, `DecisionClient`, `DecisionCache`, `NoCache`, `MemoryCache`, `cache_key`, `Item`, `Report`, `calibrate`, `recommend_threshold`.
- Structure: `client.rs`, `openai.rs`, `cache.rs`, `calibrate.rs`, `bin/calibrate-decide.rs`, `calibration/`.
- Behaviour: the client splits more than 64 questions into batches. It retries once on a timeout, a 429 or a 5xx.
- Behaviour: a long request to `laya` goes to `laya-8k`, because `laya` has a short context.
- Behaviour: in replay mode a cache miss is an error. `ca-store` implements `DecisionCache`. `Response.cached` is true when every batch came from the cache.
- Rules: Prefer `choice` over `noul` (yes/no answers lean low). Tests make no live calls.
- Calibrate (from the repository root, live model): `cargo run --manifest-path code/Cargo.toml -p ca-decide --bin calibrate-decide`
- Items: `calibration/items.json` holds rule-labelled items, built once from the dataset limit notes by their opening words. These labels are easy, so treat the threshold as optimistic.
- Test: `cargo test -p ca-decide`
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)

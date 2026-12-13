//! Production operations around the campaign agent.
//!
//! The crate reads the agent's outputs (`output.csv`, the trace files) and the dataset. It does
//! not import the engine, so it cannot change a plan. Each module owns one capability and one
//! SQL file in `migrations/`.
//!
//! Imports: `sqlx` (the `ops` schema), `serde_json` (traces and payloads).
//! Exports:
//! - [`db`]: connection and the idempotent schema runner.
//! - [`guard`]: spend policy, approval queue, dry run and kill switch.
//! - [`queue`]: durable jobs with retries and idempotency keys.
//! - [`flags`]: review queue for trace flags and the golden set.
//! - [`monitor`]: run metrics, thresholds and the plan-diff release gate.
//! - [`bandit`]: Thompson-sampling budget recommendations.
//! - [`media`]: content-hash watcher, optional OCR and speech-to-text.

pub mod bandit;
pub mod db;
pub mod flags;
pub mod guard;
pub mod media;
pub mod monitor;
pub mod queue;

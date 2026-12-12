//! Model access and orchestration for the campaign agent.
//!
//! Builds OpenAI-compatible clients with rig. From tasks #12, #18 and #19: the rig tools, the
//! narrative writer and validators, and the per-campaign loop.
//!
//! Exports:
//! - [`llm`]: [`llm::client`] for any OpenAI-compatible endpoint.

pub mod llm;

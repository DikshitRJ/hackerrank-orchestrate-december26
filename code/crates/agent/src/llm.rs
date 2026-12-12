//! OpenAI-compatible model clients built with rig.
//!
//! Uses the Chat Completions route (`/chat/completions`), which Ollama, vLLM and most gateways
//! serve; rig's default OpenAI route is the Responses API.

use ca_core::config::Endpoint;
use rig::providers::openai::{OpenAI, OpenAIConfig};

/// Builds a rig OpenAI client for an endpoint.
///
/// # Arguments
/// * `endpoint` - base URL (with `/v1`), model and key.
///
/// # Returns
/// A client; call `.chat(model)` on it for a Chat Completions model.
pub fn client(endpoint: &Endpoint) -> OpenAI {
    let mut cfg = OpenAIConfig::new(endpoint.api_key.clone());
    cfg.base_url = endpoint.base_url.trim_end_matches('/').to_owned();
    cfg.client()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_chat_model_for_local_endpoint() {
        let e = Endpoint {
            base_url: "http://localhost:11434/v1/".into(),
            model: "gemma4".into(),
            api_key: "unused".into(),
        };
        let _model = client(&e).chat(e.model.clone());
    }
}

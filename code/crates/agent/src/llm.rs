//! OpenAI-compatible model calls through rig, with a response cache and usage records.
//!
//! Uses the Chat Completions route (`/chat/completions`), which Ollama, vLLM and most gateways
//! serve; rig's default OpenAI route is the Responses API. Every response is stored by request
//! hash, so a replay run reproduces a live run byte for byte without calling the model.

use ca_core::config::{Endpoint, ModelMode};
use rig::AgentBuilder;
use rig::providers::openai::{OpenAI, OpenAIConfig};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Instant;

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

/// One model call, for traces and the usage report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelCall {
    /// `openai-compatible` or `systemone`.
    pub provider: String,
    /// Model name.
    pub model: String,
    /// Why the call was made: `narrative`, `constraints` or `requirement_check`.
    pub purpose: String,
    /// Request hash (cache key).
    pub request_hash: String,
    /// Input tokens reported by the provider.
    pub input_tokens: u64,
    /// Output tokens reported by the provider.
    pub output_tokens: u64,
    /// Whether the response came from the cache.
    pub cached: bool,
    /// Wall time in milliseconds (0 when cached).
    pub ms: u64,
}

#[derive(Serialize, Deserialize)]
struct Cached {
    output: String,
    input_tokens: u64,
    output_tokens: u64,
}

/// Errors of a model call.
#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    /// Replay mode and no recorded response.
    #[error("replay cache miss for {0}")]
    CacheMiss(String),
    /// The provider call failed.
    #[error("model call failed: {0}")]
    Call(String),
    /// The cache could not be read or written.
    #[error("cache: {0}")]
    Cache(#[from] std::io::Error),
}

/// An LLM endpoint with a file cache.
#[derive(Clone)]
pub struct Llm {
    endpoint: Endpoint,
    client: OpenAI,
    mode: ModelMode,
    cache_dir: PathBuf,
    params: serde_json::Value,
    max_tokens: u64,
}

impl Llm {
    /// Creates the client.
    ///
    /// # Arguments
    /// * `endpoint` - the LLM endpoint.
    /// * `mode` - live (call and record) or replay (cache only).
    /// * `cache_dir` - folder of recorded responses.
    /// * `params` - extra request fields, for example `{"reasoning_effort": "none"}`.
    pub fn new(endpoint: &Endpoint, mode: ModelMode, cache_dir: PathBuf, params: serde_json::Value) -> Self {
        Self {
            endpoint: endpoint.clone(),
            client: client(endpoint),
            mode,
            cache_dir,
            params,
            max_tokens: 3000,
        }
    }

    /// Cache key of one request: SHA-256 of model, prompts and extra fields.
    pub fn key(&self, system: &str, user: &str) -> String {
        let mut h = Sha256::new();
        for part in [
            self.endpoint.model.as_str(),
            system,
            user,
            &self.params.to_string(),
        ] {
            h.update(part.as_bytes());
            h.update([0u8]);
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Records a response for a request, as a live call would.
    ///
    /// # Errors
    /// When the cache folder cannot be written.
    pub fn record(&self, system: &str, user: &str, output: &str) -> Result<(), LlmError> {
        std::fs::create_dir_all(&self.cache_dir)?;
        let rec = Cached {
            output: output.to_owned(),
            input_tokens: 0,
            output_tokens: 0,
        };
        std::fs::write(
            self.cache_dir.join(format!("{}.json", self.key(system, user))),
            serde_json::to_vec_pretty(&rec).unwrap_or_default(),
        )?;
        Ok(())
    }

    /// Model name.
    pub fn model(&self) -> &str {
        &self.endpoint.model
    }

    /// Sends one system and user message pair and returns the reply text.
    ///
    /// # Errors
    /// [`LlmError::CacheMiss`] in replay mode without a recording; [`LlmError::Call`] on provider errors.
    pub async fn complete(
        &self,
        purpose: &str,
        system: &str,
        user: &str,
    ) -> Result<(String, ModelCall), LlmError> {
        let mut h = Sha256::new();
        for part in [
            self.endpoint.model.as_str(),
            system,
            user,
            &self.params.to_string(),
        ] {
            h.update(part.as_bytes());
            h.update([0u8]);
        }
        let key: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        let path = self.cache_dir.join(format!("{key}.json"));
        let mut call = ModelCall {
            provider: "openai-compatible".into(),
            model: self.endpoint.model.clone(),
            purpose: purpose.into(),
            request_hash: key.clone(),
            input_tokens: 0,
            output_tokens: 0,
            cached: false,
            ms: 0,
        };
        if let Ok(bytes) = std::fs::read(&path)
            && let Ok(c) = serde_json::from_slice::<Cached>(&bytes)
        {
            call.cached = true;
            call.input_tokens = c.input_tokens;
            call.output_tokens = c.output_tokens;
            return Ok((c.output, call));
        }
        if self.mode == ModelMode::Replay {
            return Err(LlmError::CacheMiss(key));
        }
        let start = Instant::now();
        let model = self.client.chat(self.endpoint.model.clone());
        let agent = AgentBuilder::new(model)
            .preamble(system)
            .temperature(0.0)
            .max_tokens(self.max_tokens)
            .additional_params(self.params.clone())
            .build();
        let resp = agent
            .prompt(user)
            .run()
            .await
            .map_err(|e| LlmError::Call(e.to_string()))?;
        call.ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
        call.input_tokens = resp.usage.input_tokens.unwrap_or(0);
        call.output_tokens = resp.usage.output_tokens.unwrap_or(0);
        let output = resp.output();
        std::fs::create_dir_all(&self.cache_dir)?;
        let rec = Cached {
            output: output.clone(),
            input_tokens: call.input_tokens,
            output_tokens: call.output_tokens,
        };
        std::fs::write(&path, serde_json::to_vec_pretty(&rec).unwrap_or_default())?;
        Ok((output, call))
    }
}

/// Extracts the first JSON object from a reply (models sometimes wrap it in a code fence).
pub fn json_object(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    (end > start).then(|| &text[start..=end])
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

    #[test]
    fn finds_fenced_json() {
        assert_eq!(json_object("```json\n{\"a\": 1}\n```"), Some("{\"a\": 1}"));
    }
}

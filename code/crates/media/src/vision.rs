//! Vision model access: the [`Describer`] trait and an OpenAI-compatible client.
//!
//! The client sends one JPEG per request to `POST {base_url}/chat/completions` with temperature 0,
//! a fixed seed, thinking turned off and a JSON response format.

use crate::{MediaError, Result};
use base64::Engine;
use ca_core::config::Endpoint;
use serde_json::{Value, json};
use std::time::Duration;

/// Prompt for still images. Keys feed creative requirement checks.
pub const IMAGE_PROMPT: &str = "You index ad creatives for compliance checks. Describe only what is visible. \
Return JSON with keys: summary (one sentence); objects (list); dominant_colors (list); \
product_colors (object: product part to colour, for example upper, sole, logo); \
on_screen_text (list of {text, position}); position is vertical top|middle|bottom plus horizontal left|center|right; \
copy text exactly, including addresses and prices; people (list); setting (string); logos (list); \
ui_elements (list of app screens, buttons, pickers or menus, each with what it shows).";

/// Prompt for one video frame. Kept short: frames are most of the model calls.
pub const FRAME_PROMPT: &str = "Describe this video ad frame. Only visible facts. Be brief. \
Return JSON with keys: summary (max 20 words); on_screen_text (list of {text, position}; copy text exactly; \
position is top|middle|bottom plus left|center|right); product_colors (object, empty if none); \
ui_elements (list of short strings for app screens, buttons, pickers, maps).";

/// One description with its token use.
#[derive(Debug, Clone, PartialEq)]
pub struct Description {
    /// Parsed JSON facts.
    pub facts: Value,
    /// Prompt tokens reported by the server.
    pub input_tokens: u64,
    /// Completion tokens reported by the server.
    pub output_tokens: u64,
}

/// Something that describes one JPEG image with a prompt.
pub trait Describer {
    /// Model name recorded in the index.
    fn model(&self) -> &str;

    /// Describes one image.
    ///
    /// # Arguments
    /// * `jpeg` - image bytes.
    /// * `prompt` - [`IMAGE_PROMPT`] or [`FRAME_PROMPT`].
    ///
    /// # Errors
    /// Any transport or reply failure.
    fn describe(&self, jpeg: &[u8], prompt: &str) -> impl std::future::Future<Output = Result<Description>>;
}

/// [`Describer`] backed by an OpenAI-compatible Chat Completions endpoint.
#[derive(Debug, Clone)]
pub struct OpenAiVision {
    endpoint: Endpoint,
    http: reqwest::Client,
}

impl OpenAiVision {
    /// Builds the client.
    ///
    /// # Arguments
    /// * `endpoint` - base URL with `/v1`, model and key.
    ///
    /// # Errors
    /// [`MediaError::Http`] when the HTTP client cannot be built.
    pub fn new(endpoint: Endpoint) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(600))
            .build()?;
        Ok(Self { endpoint, http })
    }

    async fn call(&self, jpeg: &[u8], prompt: &str) -> Result<Description> {
        let image = base64::engine::general_purpose::STANDARD.encode(jpeg);
        let body = json!({
            "model": self.endpoint.model,
            "temperature": 0,
            "seed": 7,
            "reasoning_effort": "none",
            "response_format": {"type": "json_object"},
            "messages": [{"role": "user", "content": [
                {"type": "text", "text": prompt},
                {"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{image}")}}
            ]}]
        });
        let url = format!(
            "{}/chat/completions",
            self.endpoint.base_url.trim_end_matches('/')
        );
        let reply: Value = self
            .http
            .post(url)
            .bearer_auth(&self.endpoint.api_key)
            .json(&body)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let content = reply["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| MediaError::Vision("reply has no message content".into()))?;
        let facts: Value = serde_json::from_str(strip_fence(content))
            .map_err(|e| MediaError::Vision(format!("content is not JSON: {e}")))?;
        Ok(Description {
            facts,
            input_tokens: reply["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
            output_tokens: reply["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        })
    }
}

/// Removes a Markdown code fence around a JSON reply, if any.
fn strip_fence(s: &str) -> &str {
    let t = s.trim();
    let t = t
        .strip_prefix("```json")
        .or_else(|| t.strip_prefix("```"))
        .unwrap_or(t);
    t.strip_suffix("```").unwrap_or(t).trim()
}

impl Describer for OpenAiVision {
    fn model(&self) -> &str {
        &self.endpoint.model
    }

    async fn describe(&self, jpeg: &[u8], prompt: &str) -> Result<Description> {
        match self.call(jpeg, prompt).await {
            Err(MediaError::Vision(first)) => {
                tracing::warn!(%first, "unusable vision reply, retrying once");
                self.call(jpeg, prompt).await
            }
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_code_fences() {
        assert_eq!(strip_fence("```json\n{\"a\":1}\n```"), "{\"a\":1}");
        assert_eq!(strip_fence(" {\"a\":1} "), "{\"a\":1}");
    }
}

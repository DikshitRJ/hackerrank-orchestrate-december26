//! Vision model access: the [`Describer`] trait and an OpenAI-compatible client.
//!
//! The client sends one JPEG per request to `POST {base_url}/chat/completions` with temperature 0,
//! a fixed seed and a JSON response format. Thinking is off unless [`OpenAiVision::with_thinking`] turns it on.

use crate::{MediaError, Result};
use base64::Engine;
use ca_core::config::Endpoint;
use serde_json::{Value, json};
use std::time::Duration;

/// Prompt for still images. Asks for a full description and the call to action (CTA).
pub const IMAGE_PROMPT: &str = "You index one ad creative for compliance checks. Look at the whole image carefully. \
Describe only what is visible; never guess hidden details. Return one JSON object with these keys: \
summary (2 to 4 sentences: what the ad shows, the product, the layout and the message); \
brand (string or null); product (what is advertised, or null); \
objects (list of visible items); dominant_colors (list); \
product_colors (object: each product part to its colour, for example upper, sole, logo, laces, body, strap); \
on_screen_text (list of {text, position, role}; copy every text exactly, including addresses, prices, dates and fine print; \
position is top|middle|bottom plus left|center|right; role is headline|body|offer|price|legal|logo|cta|label|other); \
cta (object: present true|false, text exactly as shown or null, kind button|text|link|badge|none, position, \
prominence high|medium|low|none); offer (discount, price or promotion as shown, or null); \
people (list of short descriptions: count, age group, activity); setting (string); logos (list); \
ui_elements (list of app screens, buttons, pickers, maps or menus, each with what it shows); \
quality_notes (list: blur, cropping, unreadable or cut-off text, if any).";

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
    think: bool,
    params: serde_json::Map<String, Value>,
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
        Ok(Self {
            endpoint,
            http,
            think: false,
            params: env_params()?,
        })
    }

    /// Turns model thinking on or off. Thinking reads small text better and costs about twice the time.
    pub fn with_thinking(mut self, think: bool) -> Self {
        self.think = think;
        self
    }

    /// Sends one frame and prompt to the vision model and parses its description.
    ///
    /// # Errors
    /// When the call fails or the reply does not parse.
    async fn call(&self, jpeg: &[u8], prompt: &str) -> Result<Description> {
        let image = base64::engine::general_purpose::STANDARD.encode(jpeg);
        let mut body = json!({
            "model": self.endpoint.model,
            "temperature": 0,
            "seed": 7,
            "response_format": {"type": "json_object"},
            "messages": [{"role": "user", "content": [
                {"type": "text", "text": prompt},
                {"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{image}")}}
            ]}]
        });
        if !self.think {
            body["reasoning_effort"] = json!("none");
        }
        // MEDIA_PARAMS_JSON overrides request fields; a null value removes one.
        for (k, v) in &self.params {
            if v.is_null() {
                body.as_object_mut().map(|o| o.remove(k));
            } else {
                body[k] = v.clone();
            }
        }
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

/// Reads `MEDIA_PARAMS_JSON`: extra or replaced request fields, for example
/// `{"reasoning_effort": null}` for a model that does not take that field.
///
/// # Errors
/// [`MediaError::Vision`] when the variable is set but is not a JSON object.
fn env_params() -> Result<serde_json::Map<String, Value>> {
    match std::env::var("MEDIA_PARAMS_JSON") {
        Ok(s) if !s.trim().is_empty() => match serde_json::from_str::<Value>(&s) {
            Ok(Value::Object(m)) => Ok(m),
            _ => Err(MediaError::Vision(
                "MEDIA_PARAMS_JSON is not a JSON object".into(),
            )),
        },
        _ => Ok(serde_json::Map::new()),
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

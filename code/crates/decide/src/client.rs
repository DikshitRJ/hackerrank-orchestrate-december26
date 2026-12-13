//! Async client for `POST {base_url}/systemone`.
//!
//! It splits questions into batches, picks the long-context model for long states,
//! consults the cache and retries a failed call once.
//!
//! Imports: `ca_core` (endpoint, mode, errors), `reqwest` (HTTP), `tokio` (retry pause).
//! Exports: [`DecisionClient`].
//! Functions: builders `new`, `with_cache`, and `decide`.

use crate::cache::{DecisionCache, NoCache, cache_key};
use crate::{MAX_QUESTIONS, Question, Request, Response, Usage};
use ca_core::config::{Endpoint, ModelMode};
use ca_core::{Error, Result};
use std::collections::BTreeMap;
use std::time::Duration;

/// Time limit for one HTTP call.
const TIMEOUT: Duration = Duration::from_secs(60);
/// Pause before the single retry.
const RETRY_PAUSE: Duration = Duration::from_millis(500);
/// Request size in bytes above which `laya` (512 tokens of context) is too small.
const LONG_REQUEST: usize = 1600;

/// Client for the decision model.
#[derive(Debug, Clone)]
pub struct DecisionClient<C = NoCache> {
    http: reqwest::Client,
    url: String,
    model: String,
    api_key: String,
    mode: ModelMode,
    openai: bool,
    cache: C,
}

impl DecisionClient<NoCache> {
    /// Builds a client without a cache.
    ///
    /// # Arguments
    /// * `endpoint` - base URL (with `/v1`), model and key.
    /// * `mode` - in replay mode the client never calls out.
    ///
    /// # Errors
    /// When the HTTP client cannot be built.
    pub fn new(endpoint: &Endpoint, mode: ModelMode) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .map_err(|e| Error::Other(format!("decision client: {e}")))?;
        let openai = crate::openai::is_openai(&endpoint.base_url, &endpoint.model);
        let path = if openai { "decisions" } else { "systemone" };
        Ok(Self {
            http,
            openai,
            url: format!("{}/{path}", endpoint.base_url.trim_end_matches('/')),
            model: endpoint.model.clone(),
            api_key: endpoint.api_key.clone(),
            mode,
            cache: NoCache,
        })
    }
}

impl<C: DecisionCache> DecisionClient<C> {
    /// Model name, as the usage report shows it.
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Provider name: `openai` for the Decisions API, else `systemone`.
    pub fn provider(&self) -> &'static str {
        if self.openai { "openai" } else { "systemone" }
    }

    /// Replaces the cache.
    ///
    /// # Arguments
    /// * `cache` - storage for response bodies.
    pub fn with_cache<D: DecisionCache>(self, cache: D) -> DecisionClient<D> {
        DecisionClient {
            http: self.http,
            url: self.url,
            model: self.model,
            api_key: self.api_key,
            mode: self.mode,
            openai: self.openai,
            cache,
        }
    }

    /// Asks every question about `state`.
    ///
    /// # Arguments
    /// * `state` - the text the questions are about.
    /// * `questions` - any number of questions; batches hold at most [`MAX_QUESTIONS`].
    ///
    /// # Returns
    /// One answer per question, with the input tokens of all batches added up.
    ///
    /// # Errors
    /// On a replay cache miss, a failed call, an unreadable reply or a missing answer.
    pub async fn decide(&self, state: &str, questions: &BTreeMap<String, Question>) -> Result<Response> {
        let mut merged = Response {
            answers: BTreeMap::new(),
            usage: None,
            cached: true,
        };
        let all: Vec<_> = questions.iter().collect();
        for batch in all.chunks(MAX_QUESTIONS) {
            let request = self.request(state, batch)?;
            let reply = self.send(&request).await?;
            if let Some(id) = request
                .questions
                .keys()
                .find(|id| !reply.answers.contains_key(*id))
            {
                return Err(Error::Other(format!("decision reply has no answer for {id}")));
            }
            merged.cached &= reply.cached;
            merged.answers.extend(reply.answers);
            if let Some(u) = reply.usage {
                let sum = merged.usage.get_or_insert(Usage { input_tokens: 0 });
                sum.input_tokens += u.input_tokens;
            }
        }
        Ok(merged)
    }

    /// Builds one batch and picks its model.
    fn request(&self, state: &str, batch: &[(&String, &Question)]) -> Result<Request> {
        let questions: BTreeMap<String, Question> =
            batch.iter().map(|(k, q)| ((*k).clone(), (*q).clone())).collect();
        let mut request = Request {
            model: self.model.clone(),
            state: state.to_owned(),
            questions,
        };
        // ponytail: byte length stands in for tokens; count tokens if long notes still truncate.
        let size = serde_json::to_string(&request)
            .map_err(|e| Error::Other(e.to_string()))?
            .len();
        if request.model == "laya" && size > LONG_REQUEST {
            request.model = "laya-8k".to_owned();
        }
        Ok(request)
    }

    /// Returns the cached reply, or calls the model and caches a readable reply.
    async fn send(&self, request: &Request) -> Result<Response> {
        let key = cache_key(request)?;
        if let Some(body) = self.cache.get(&key).await? {
            return parse(&body).map(|r| Response { cached: true, ..r });
        }
        if self.mode == ModelMode::Replay {
            return Err(Error::Other(format!("replay cache miss for decision {key}")));
        }
        let body = match self.post(request).await {
            Ok(body) => body,
            Err((true, why)) => {
                tracing::warn!("decision call failed, retrying: {why}");
                tokio::time::sleep(RETRY_PAUSE).await;
                self.post(request).await.map_err(|(_, why)| Error::Other(why))?
            }
            Err((false, why)) => return Err(Error::Other(why)),
        };
        let reply = parse(&body)?;
        self.cache.put(&key, request, &body).await?;
        Ok(reply)
    }

    /// One HTTP call. The error says whether a retry can help.
    async fn post(&self, request: &Request) -> std::result::Result<String, (bool, String)> {
        let transport = |e: reqwest::Error| (true, format!("decision call: {e}"));
        let body = if self.openai {
            crate::openai::to_openai(request)
        } else {
            serde_json::to_value(request).map_err(|e| (false, e.to_string()))?
        };
        let response = self
            .http
            .post(&self.url)
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()
            .await
            .map_err(transport)?;
        let status = response.status();
        if !status.is_success() {
            let retry = status.is_server_error() || status.as_u16() == 429;
            return Err((retry, format!("decision call: HTTP {status}")));
        }
        let text = response.text().await.map_err(transport)?;
        if self.openai {
            crate::openai::from_openai(&text).map_err(|e| (false, e))
        } else {
            Ok(text)
        }
    }
}

/// Parses a response body.
fn parse(body: &str) -> Result<Response> {
    serde_json::from_str(body).map_err(|e| Error::Other(format!("unreadable decision reply: {e}")))
}

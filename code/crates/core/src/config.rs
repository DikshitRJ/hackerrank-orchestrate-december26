//! Run configuration read from environment variables.
//!
//! Every binary calls [`Config::from_env`]. A `.env` file in the working directory or a
//! parent is loaded first, so local runs and Docker Compose share one set of names.
//! Secrets are never printed: `Debug` hides API keys and the database password.
//!
//! Functions:
//! - [`Config::from_env`], [`Config::from_source`]: build the configuration.
//! - [`is_local_url`]: tells whether an endpoint runs on this machine or in the compose network.

use crate::error::{Error, Result};
use std::path::PathBuf;

/// How the agent reaches models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelMode {
    /// Call live endpoints and record every response in the cache.
    Live,
    /// Read responses only from the cache; a miss is an error.
    Replay,
}

/// One OpenAI-compatible or systemone endpoint.
#[derive(Clone)]
pub struct Endpoint {
    /// Base URL, for example `http://localhost:11434/v1`.
    pub base_url: String,
    /// Model name sent with each request.
    pub model: String,
    /// API key; local endpoints accept any value.
    pub api_key: String,
}

impl std::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Endpoint")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &"<redacted>")
            .finish()
    }
}

/// Full run configuration.
#[derive(Clone)]
pub struct Config {
    /// Folder with the kickoff dataset (`dataset/`).
    pub dataset_dir: PathBuf,
    /// Postgres URL; `None` makes loaders read the SQLite files directly.
    pub database_url: Option<String>,
    /// Live or replay model access.
    pub mode: ModelMode,
    /// LLM for constraint resolution and narrative text.
    pub llm: Endpoint,
    /// Decision model (Laya) behind `POST /v1/systemone`.
    pub decision: Endpoint,
    /// Vision model used by the media indexer.
    pub media: Endpoint,
    /// Campaigns processed at the same time.
    pub concurrency: usize,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("dataset_dir", &self.dataset_dir)
            .field("database_url", &self.database_url.as_deref().map(redact_url))
            .field("mode", &self.mode)
            .field("llm", &self.llm)
            .field("decision", &self.decision)
            .field("media", &self.media)
            .field("concurrency", &self.concurrency)
            .finish()
    }
}

/// Hosts treated as local: this machine and the compose network names.
const LOCAL_HOSTS: [&str; 5] = ["localhost", "127.0.0.1", "::1", "host.docker.internal", "ollama"];

/// Extracts the host of a URL such as `http://user:pw@host:1234/path`.
fn url_host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    if let Some(v6) = host_port.strip_prefix('[') {
        return v6.split(']').next().unwrap_or(v6);
    }
    host_port.split(':').next().unwrap_or(host_port)
}

/// Wraps a variable lookup so that `CAMPAIGN_MODE` reads `replay` when `replay` is set.
fn forcing_replay(lookup: impl Fn(&str) -> Option<String>, replay: bool) -> impl Fn(&str) -> Option<String> {
    move |name| {
        if replay && name == "CAMPAIGN_MODE" {
            Some("replay".to_owned())
        } else {
            lookup(name)
        }
    }
}

/// Tells whether an endpoint URL points at this machine or a compose service.
///
/// # Arguments
/// * `url` - endpoint base URL.
///
/// # Returns
/// `true` when the host is one of `localhost`, `127.0.0.1`, `::1`, `host.docker.internal`, `ollama`.
pub fn is_local_url(url: &str) -> bool {
    let host = url_host(url).to_ascii_lowercase();
    LOCAL_HOSTS.contains(&host.as_str())
}

/// Replaces the password in a URL with `***`.
fn redact_url(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => match rest.split_once('@') {
            Some((userinfo, host)) => {
                let user = userinfo.split(':').next().unwrap_or("");
                format!("{scheme}://{user}:***@{host}")
            }
            None => url.to_owned(),
        },
        None => url.to_owned(),
    }
}

impl Config {
    /// Reads the configuration from the environment after loading any `.env` file.
    ///
    /// # Errors
    /// See [`Config::from_source`].
    pub fn from_env() -> Result<Self> {
        let _ = dotenvy::dotenv();
        Self::from_source(|name| std::env::var(name).ok())
    }

    /// Reads the configuration like [`Config::from_env`], with replay mode forced on when asked.
    ///
    /// A `--replay` flag must count before the key check: a replay makes no call, so it needs no key
    /// even when `.env` says `CAMPAIGN_MODE=live` and names a cloud endpoint.
    ///
    /// # Arguments
    /// * `replay` - force replay mode.
    ///
    /// # Errors
    /// See [`Config::from_source`].
    pub fn from_env_replay(replay: bool) -> Result<Self> {
        let _ = dotenvy::dotenv();
        Self::from_source(forcing_replay(|name| std::env::var(name).ok(), replay))
    }

    /// Builds the configuration from a variable lookup.
    ///
    /// Defaults point at a local Ollama on port 11434.
    ///
    /// # Arguments
    /// * `lookup` - returns the value of a variable name, or `None`.
    ///
    /// # Returns
    /// The configuration.
    ///
    /// # Errors
    /// [`Error::MissingEnv`] when live mode targets a non-local endpoint without its key, and
    /// [`Error::InvalidEnv`] for unparsable values.
    pub fn from_source(lookup: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let get = |name: &str| {
            lookup(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let mode = match get("CAMPAIGN_MODE").as_deref().unwrap_or("live") {
            "live" => ModelMode::Live,
            "replay" => ModelMode::Replay,
            other => {
                return Err(Error::InvalidEnv {
                    name: "CAMPAIGN_MODE",
                    reason: format!("{other} (use live or replay)"),
                });
            }
        };
        let endpoint = |url_var: &'static str, model_var: &str, model: &str, key_var: &'static str| {
            let base_url = get(url_var).unwrap_or_else(|| "http://localhost:11434/v1".to_owned());
            let api_key = match get(key_var) {
                Some(k) => k,
                None if mode == ModelMode::Replay || is_local_url(&base_url) => "unused".to_owned(),
                None => return Err(Error::MissingEnv(key_var)),
            };
            Ok(Endpoint {
                base_url,
                model: get(model_var).unwrap_or_else(|| model.to_owned()),
                api_key,
            })
        };
        let concurrency = get("CAMPAIGN_CONCURRENCY")
            .unwrap_or_else(|| "4".to_owned())
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or(Error::InvalidEnv {
                name: "CAMPAIGN_CONCURRENCY",
                reason: "must be a positive integer".into(),
            })?;
        Ok(Self {
            dataset_dir: PathBuf::from(get("DATASET_DIR").unwrap_or_else(|| "dataset".to_owned())),
            database_url: get("DATABASE_URL"),
            mode,
            llm: endpoint("OPENAI_BASE_URL", "LLM_MODEL", "gemma4:12b", "OPENAI_API_KEY")?,
            decision: endpoint("DECISION_BASE_URL", "DECISION_MODEL", "laya", "DECISION_API_KEY")?,
            media: endpoint("MEDIA_BASE_URL", "MEDIA_MODEL", "gemma4:12b", "MEDIA_API_KEY")?,
            concurrency,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn config(vars: &[(&str, &str)]) -> Result<Config> {
        let map: HashMap<String, String> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Config::from_source(|name| map.get(name).cloned())
    }

    #[test]
    fn defaults_target_local_ollama() -> Result<()> {
        let c = config(&[])?;
        assert_eq!(c.llm.base_url, "http://localhost:11434/v1");
        assert_eq!(c.decision.model, "laya");
        assert_eq!(c.mode, ModelMode::Live);
        Ok(())
    }

    #[test]
    fn missing_key_in_live_mode_names_the_variable() {
        let err = config(&[("OPENAI_BASE_URL", "https://api.example.com/v1")]).err();
        assert!(matches!(err, Some(Error::MissingEnv("OPENAI_API_KEY"))));
        let err = config(&[("DECISION_BASE_URL", "https://laya.example.com/v1")]).err();
        assert!(matches!(err, Some(Error::MissingEnv("DECISION_API_KEY"))));
    }

    #[test]
    fn a_replay_flag_overrides_live_mode_before_the_key_check() -> Result<()> {
        let env = |name: &str| match name {
            "CAMPAIGN_MODE" => Some("live".to_owned()),
            "OPENAI_BASE_URL" | "DECISION_BASE_URL" => Some("https://api.openai.com/v1".to_owned()),
            _ => None,
        };
        assert!(Config::from_source(forcing_replay(env, false)).is_err());
        let c = Config::from_source(forcing_replay(env, true))?;
        assert_eq!(c.mode, ModelMode::Replay);
        Ok(())
    }

    #[test]
    fn replay_mode_needs_no_key() -> Result<()> {
        let c = config(&[
            ("CAMPAIGN_MODE", "replay"),
            ("OPENAI_BASE_URL", "https://api.example.com/v1"),
        ])?;
        assert_eq!(c.llm.api_key, "unused");
        Ok(())
    }

    #[test]
    fn local_hosts_are_parsed_not_substring_matched() {
        assert!(is_local_url("http://host.docker.internal:11434/v1"));
        assert!(is_local_url("http://ollama:11434/v1"));
        assert!(is_local_url("http://[::1]:11434/v1"));
        assert!(!is_local_url("https://api.example.com/ollama/v1"));
        assert!(!is_local_url("https://localhost.example.com/v1"));
    }

    #[test]
    fn debug_hides_keys_and_database_password() -> Result<()> {
        let c = config(&[
            (
                "DATABASE_URL",
                "postgres://campaign_agent:s3cret@postgres:5432/campaign",
            ),
            ("OPENAI_API_KEY", "sk-secret"),
        ])?;
        let shown = format!("{c:?}");
        assert!(!shown.contains("s3cret") && !shown.contains("sk-secret"));
        assert!(shown.contains("campaign_agent:***@postgres"));
        Ok(())
    }
}

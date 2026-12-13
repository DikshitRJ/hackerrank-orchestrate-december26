//! Wire types for the systemone decision endpoint (`POST /v1/systemone`).
//!
//! Laya answers `choice`, `score` and `noul` (yes or no) questions about a text `state`,
//! up to 64 questions per call. [`DecisionClient`] batches, caches and retries the calls;
//! [`calibrate`](fn@calibrate) measures which confidence the cascade can trust.
//!
//! Imports: `serde` (wire types); the client modules use `reqwest`, `tokio` and `sha2`.
//!
//! Functions: [`Answer::confidence`].
//!
//! Exports:
//! - [`Request`], [`Question`]: the request body.
//! - [`Response`], [`Answer`]: the parsed reply.
//! - [`DecisionClient`]: the async client.
//! - [`DecisionCache`], [`NoCache`], [`MemoryCache`], [`cache_key`]: the cache hook.
//! - [`Item`], [`Report`], [`calibrate`](fn@calibrate), [`recommend_threshold`]: calibration.

mod cache;
mod calibrate;
mod client;
pub mod openai;

pub use cache::{DecisionCache, MemoryCache, NoCache, cache_key};
pub use calibrate::{Item, Report, calibrate, recommend_threshold};
pub use client::DecisionClient;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most questions one request may carry.
pub const MAX_QUESTIONS: usize = 64;

/// Request body for `POST /v1/systemone`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Request {
    /// Model name, for example `laya`.
    pub model: String,
    /// The text the questions are about.
    pub state: String,
    /// Questions keyed by a caller-chosen ID; a BTreeMap keeps the JSON order stable for caching.
    pub questions: BTreeMap<String, Question>,
}

/// One question, tagged by `type`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Question {
    /// Pick one key; `criteria` maps each key to its description.
    Choice {
        /// What to decide.
        instructions: String,
        /// Option key to description.
        criteria: BTreeMap<String, String>,
    },
    /// Pick one of 2 to 10 ordered levels.
    Score {
        /// What to rate.
        instructions: String,
        /// Level descriptions, lowest first.
        criteria: Vec<String>,
    },
    /// Yes or no; the answer is a probability of yes.
    Noul {
        /// The statement to judge.
        instructions: String,
    },
}

/// Parsed reply from `POST /v1/systemone`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Response {
    /// Answers keyed by question ID.
    pub answers: BTreeMap<String, Answer>,
    /// Token usage, when the server reports it.
    #[serde(default)]
    pub usage: Option<Usage>,
    /// True when every batch came from the recordings, with no network call.
    #[serde(skip)]
    pub cached: bool,
}

/// Token usage of one call.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Usage {
    /// Input tokens counted by the server.
    pub input_tokens: u64,
}

/// One answer; the shape depends on the question type.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Answer {
    /// Answer to a `choice` question.
    Choice {
        /// Chosen key.
        choice: String,
        /// Probability per key.
        probabilities: BTreeMap<String, f64>,
        /// Model confidence in the choice.
        confidence: f64,
    },
    /// Answer to a `score` question.
    Score {
        /// Expected level index; it can fall between two levels.
        score: f64,
        /// Probability per level index.
        probabilities: BTreeMap<String, f64>,
        /// Level labels echoed back, keyed by index.
        #[serde(default)]
        legend: BTreeMap<String, String>,
        /// Model confidence in the score.
        confidence: f64,
    },
    /// Answer to a `noul` question: probability of yes.
    Noul {
        /// Probability that the statement holds.
        noul: f64,
    },
}

impl Answer {
    /// How sure the model is: the reported confidence, or for yes/no the likelier side.
    ///
    /// # Returns
    /// A value from 0 to 1.
    pub fn confidence(&self) -> f64 {
        match self {
            Self::Choice { confidence, .. } | Self::Score { confidence, .. } => *confidence,
            Self::Noul { noul } => noul.max(1.0 - noul),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_question_serializes_with_type_tag() -> Result<(), serde_json::Error> {
        let mut criteria = BTreeMap::new();
        criteria.insert("cap".to_owned(), "a spend cap".to_owned());
        let q = Question::Choice {
            instructions: "Which kind of note?".into(),
            criteria,
        };
        let v = serde_json::to_value(&q)?;
        assert_eq!(v["type"], "choice");
        assert_eq!(v["criteria"]["cap"], "a spend cap");
        Ok(())
    }

    #[test]
    fn parses_each_answer_shape() -> Result<(), serde_json::Error> {
        let body = r#"{"answers":{
            "a":{"choice":"cap","probabilities":{"cap":0.9,"other":0.1},"confidence":0.88},
            "b":{"noul":0.15},
            "c":{"score":1.6,"probabilities":{"0":0.1,"1":0.2,"2":0.7},"legend":{"0":"low","1":"mid","2":"high"},"confidence":0.55}},
            "usage":{"input_tokens":312}}"#;
        let r: Response = serde_json::from_str(body)?;
        assert!(matches!(r.answers["a"], Answer::Choice { ref choice, .. } if choice == "cap"));
        assert_eq!(r.answers["b"], Answer::Noul { noul: 0.15 });
        assert!(matches!(r.answers["c"], Answer::Score { .. }));
        assert_eq!(r.usage.map(|u| u.input_tokens), Some(312));
        Ok(())
    }
}

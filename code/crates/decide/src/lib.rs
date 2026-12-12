//! Wire types for the systemone decision endpoint (`POST /v1/systemone`).
//!
//! Laya answers `choice`, `score` and `noul` (yes or no) questions about a text `state`,
//! up to 64 questions per call. The HTTP client, batching and threshold calibration come in task #11.
//!
//! Exports:
//! - [`Request`], [`Question`]: the request body.
//! - [`Response`], [`Answer`]: the parsed reply.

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
        /// Chosen level index.
        score: f64,
        /// Probability per level.
        probabilities: Vec<f64>,
        /// Level labels echoed back.
        #[serde(default)]
        legend: Vec<String>,
    },
    /// Answer to a `noul` question: probability of yes.
    Noul {
        /// Probability that the statement holds.
        noul: f64,
    },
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
            "c":{"score":2,"probabilities":[0.1,0.2,0.7],"legend":["low","mid","high"]}},
            "usage":{"input_tokens":312}}"#;
        let r: Response = serde_json::from_str(body)?;
        assert!(matches!(r.answers["a"], Answer::Choice { ref choice, .. } if choice == "cap"));
        assert_eq!(r.answers["b"], Answer::Noul { noul: 0.15 });
        assert!(matches!(r.answers["c"], Answer::Score { .. }));
        assert_eq!(r.usage.map(|u| u.input_tokens), Some(312));
        Ok(())
    }
}

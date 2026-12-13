//! Translation between the systemone request and reply shapes and OpenAI's `POST /v1/decisions`.
//!
//! The client keeps one internal shape. It converts a [`Request`] to the OpenAI body before the
//! call and converts the OpenAI reply back to the systemone reply before caching, so the cache,
//! replay and callers do not change.
//!
//! Imports: `serde_json` (bodies), crate types [`Request`] and [`Question`].
//! Exports: [`is_openai`], [`to_openai`], [`from_openai`].

use crate::{Question, Request};
use serde_json::{Map, Value, json};

/// Returns true when the endpoint speaks the OpenAI Decisions API.
///
/// # Arguments
/// * `base_url` - endpoint base URL with `/v1`.
/// * `model` - model name.
pub fn is_openai(base_url: &str, model: &str) -> bool {
    base_url.contains("api.openai.com") || model.starts_with("gpt-")
}

/// Builds the OpenAI body: `input` is the state, each question carries its ID as `name`.
pub fn to_openai(request: &Request) -> Value {
    let questions: Vec<Value> = request
        .questions
        .iter()
        .map(|(id, q)| match q {
            Question::Choice { instructions, criteria } => json!({
                "type": "choice", "name": id, "instructions": instructions,
                "choices": criteria.iter().map(|(k, d)| json!({"value": k, "description": d})).collect::<Vec<_>>(),
            }),
            Question::Score { instructions, criteria } => json!({
                "type": "score", "name": id, "instructions": instructions,
                "levels": criteria.iter().map(|l| json!({"label": l})).collect::<Vec<_>>(),
            }),
            Question::Noul { instructions } => json!({
                "type": "predicate", "name": id, "instructions": instructions,
            }),
        })
        .collect();
    json!({"model": request.model, "input": request.state, "questions": questions})
}

/// Converts an OpenAI reply body to the systemone reply shape.
///
/// A refused question gets no answer, so the caller reports it as missing.
///
/// # Errors
/// A message when the body is not JSON or has no `answers` array.
pub fn from_openai(body: &str) -> std::result::Result<String, String> {
    let reply: Value = serde_json::from_str(body).map_err(|e| format!("unreadable decision reply: {e}"))?;
    let list = reply["answers"]
        .as_array()
        .ok_or_else(|| "decision reply has no answers array".to_owned())?;
    let mut answers = Map::new();
    for a in list {
        let Some(name) = a["name"].as_str() else { continue };
        let probs = |key: &str| -> Map<String, Value> {
            a["probabilities"]
                .as_array()
                .map(|ps| {
                    ps.iter()
                        .map(|p| {
                            let k = match &p[key] {
                                Value::String(s) => s.clone(),
                                v => v.to_string(),
                            };
                            (k, p["probability"].clone())
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let answer = match a["type"].as_str() {
            Some("choice") => json!({
                "choice": match &a["choice"] { Value::String(s) => Value::String(s.clone()), v => Value::String(v.to_string()) },
                "probabilities": probs("value"),
                "confidence": a["confidence"],
            }),
            Some("score") => {
                let legend: Map<String, Value> = a["probabilities"]
                    .as_array()
                    .map(|ps| {
                        ps.iter()
                            .map(|p| (p["value"].to_string(), p["label"].clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                json!({"score": a["score"], "probabilities": probs("value"), "legend": legend, "confidence": a["confidence"]})
            }
            Some("predicate") => json!({"noul": a["probability"]}),
            _ => continue,
        };
        answers.insert(name.to_owned(), answer);
    }
    let usage = json!({"input_tokens": reply["usage"]["input_tokens"].as_u64().unwrap_or(0)});
    Ok(json!({"answers": answers, "usage": usage}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn round_trip_matches_the_systemone_shape() {
        let mut qs = BTreeMap::new();
        qs.insert(
            "req".to_owned(),
            Question::Choice {
                instructions: "Does the ad meet it?".into(),
                criteria: [
                    ("meets".to_owned(), "yes".to_owned()),
                    ("fails".to_owned(), "no".to_owned()),
                ]
                .into(),
            },
        );
        let body = to_openai(&Request {
            model: "gpt-6-luna".into(),
            state: "Ad text".into(),
            questions: qs,
        });
        assert_eq!(body["questions"][0]["choices"][0]["value"], "fails");
        assert_eq!(body["input"], "Ad text");
        let reply = r#"{"model":"gpt-6-luna","answers":[{"type":"choice","name":"req","choice":"meets",
            "probabilities":[{"value":"meets","probability":0.9},{"value":"fails","probability":0.1}],"confidence":0.8},
            {"type":"refusal","name":"x"}],"usage":{"input_tokens":42,"output_tokens":0}}"#;
        let parsed: crate::Response = serde_json::from_str(&from_openai(reply).unwrap_or_default())
            .unwrap_or_else(|_| crate::Response {
                answers: BTreeMap::new(),
                usage: None,
                cached: false,
            });
        assert!(
            matches!(parsed.answers.get("req"), Some(crate::Answer::Choice { choice, confidence, .. }) if choice == "meets" && (*confidence - 0.8).abs() < 1e-9)
        );
        assert_eq!(parsed.usage.map(|u| u.input_tokens), Some(42));
    }
}

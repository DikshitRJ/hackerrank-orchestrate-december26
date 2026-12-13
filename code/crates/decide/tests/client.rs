//! Integration tests for the decision client and calibration against a local mock HTTP server.
//!
//! Imports: `ca_decide` (client, cache, calibration), `ca_core` (endpoint and mode).
//! Exports: none.
//! Functions: a mock server helper and one test per behaviour.

use ca_core::config::{Endpoint, ModelMode};
use ca_decide::{DecisionClient, Item, MemoryCache, Question, calibrate, recommend_threshold};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Seen = Arc<Mutex<Vec<(String, Value)>>>;

/// Serves HTTP on a random port. `reply` maps (request index, body) to status and body.
/// Returns the base URL and the log of (headers, body).
fn mock(reply: impl Fn(usize, &Value) -> (u16, Value) + Send + 'static) -> std::io::Result<(String, Seen)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}/v1", listener.local_addr()?);
    let seen: Seen = Arc::default();
    let log = seen.clone();
    std::thread::spawn(move || {
        for (i, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { return };
            let Ok(clone) = stream.try_clone() else { return };
            let mut reader = BufReader::new(clone);
            let (mut head, mut length) = (String::new(), 0usize);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                let lower = line.to_ascii_lowercase();
                if let Some(v) = lower.strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap_or(0);
                }
                head.push_str(&lower);
            }
            let mut body = vec![0; length];
            if reader.read_exact(&mut body).is_err() {
                continue;
            }
            let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let (status, out) = reply(i, &body);
            if let Ok(mut l) = log.lock() {
                l.push((head, body));
            }
            let out = out.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{out}",
                out.len()
            );
        }
    });
    Ok((url, seen))
}

/// Answers every question of a request with the first criteria key and the given confidence.
fn answer_all(body: &Value, confidence: f64) -> Value {
    let mut answers = serde_json::Map::new();
    for (id, q) in body["questions"].as_object().into_iter().flatten() {
        let key = q["criteria"]
            .as_object()
            .and_then(|c| c.keys().next().cloned())
            .unwrap_or_default();
        answers.insert(
            id.clone(),
            json!({"type":"choice","choice":key,"probabilities":{key.clone():confidence},"confidence":confidence}),
        );
    }
    json!({"model":"laya","answers":answers,"usage":{"input_tokens":10,"output_tokens":0}})
}

fn endpoint(base_url: String) -> Endpoint {
    Endpoint {
        base_url,
        model: "laya".into(),
        api_key: "k3y".into(),
    }
}

fn choice() -> Question {
    Question::Choice {
        instructions: "Which?".into(),
        criteria: BTreeMap::from([("a".into(), "first".into()), ("b".into(), "second".into())]),
    }
}

fn questions(n: usize) -> BTreeMap<String, Question> {
    (0..n).map(|i| (format!("q{i:03}"), choice())).collect()
}

#[tokio::test]
async fn splits_large_batches_and_merges_answers() -> TestResult {
    let (url, seen) = mock(|_, b| (200, answer_all(b, 0.9)))?;
    let client = DecisionClient::new(&endpoint(url), ModelMode::Live)?;
    let r = client.decide("state", &questions(70)).await?;
    assert_eq!(r.answers.len(), 70);
    assert_eq!(r.usage.map(|u| u.input_tokens), Some(20));
    let seen = seen.lock().map_err(|e| e.to_string())?;
    let sizes: Vec<usize> = seen
        .iter()
        .filter_map(|(_, b)| b["questions"].as_object().map(|q| q.len()))
        .collect();
    assert_eq!(sizes, [64, 6]);
    assert!(seen[0].0.contains("post /v1/systemone"));
    assert!(seen[0].0.contains("authorization: bearer k3y"));
    Ok(())
}

#[tokio::test]
async fn long_state_uses_the_long_context_model() -> TestResult {
    let (url, seen) = mock(|_, b| (200, answer_all(b, 0.9)))?;
    let client = DecisionClient::new(&endpoint(url), ModelMode::Live)?;
    client.decide("short", &questions(1)).await?;
    client.decide(&"word ".repeat(600), &questions(1)).await?;
    let seen = seen.lock().map_err(|e| e.to_string())?;
    assert_eq!(seen[0].1["model"], "laya");
    assert_eq!(seen[1].1["model"], "laya-8k");
    Ok(())
}

#[tokio::test]
async fn parses_score_and_noul_shapes_from_the_server() -> TestResult {
    let (url, _) = mock(|_, _| {
        (
            200,
            json!({"answers":{
            "n":{"type":"noul","noul":0.2},
            "s":{"type":"score","score":0.95,"legend":{"0":"low","1":"high"},
                 "probabilities":{"0":0.05,"1":0.95},"confidence":0.9}}}),
        )
    })?;
    let client = DecisionClient::new(&endpoint(url), ModelMode::Live)?;
    let asked = BTreeMap::from([
        (
            "n".to_owned(),
            Question::Noul {
                instructions: "x".into(),
            },
        ),
        (
            "s".to_owned(),
            Question::Score {
                instructions: "y".into(),
                criteria: vec!["low".into(), "high".into()],
            },
        ),
    ]);
    let r = client.decide("state", &asked).await?;
    assert_eq!(r.answers["n"].confidence(), 0.8);
    assert_eq!(r.answers["s"].confidence(), 0.9);
    Ok(())
}

#[tokio::test]
async fn retries_once_on_server_error() -> TestResult {
    let (url, seen) = mock(|i, b| {
        if i == 0 {
            (503, json!({}))
        } else {
            (200, answer_all(b, 0.9))
        }
    })?;
    let client = DecisionClient::new(&endpoint(url), ModelMode::Live)?;
    assert_eq!(client.decide("state", &questions(1)).await?.answers.len(), 1);
    assert_eq!(seen.lock().map_err(|e| e.to_string())?.len(), 2);

    let (url, seen) = mock(|_, _| (500, json!({})))?;
    let client = DecisionClient::new(&endpoint(url), ModelMode::Live)?;
    assert!(client.decide("state", &questions(1)).await.is_err());
    assert_eq!(seen.lock().map_err(|e| e.to_string())?.len(), 2);
    Ok(())
}

#[tokio::test]
async fn rejects_a_reply_that_skips_a_question() -> TestResult {
    let (url, _) = mock(|_, _| (200, json!({"answers":{}})))?;
    let client = DecisionClient::new(&endpoint(url), ModelMode::Live)?;
    assert!(client.decide("state", &questions(1)).await.is_err());
    Ok(())
}

#[tokio::test]
async fn cache_answers_repeats_and_replay_never_calls_out() -> TestResult {
    let (url, seen) = mock(|_, b| (200, answer_all(b, 0.9)))?;
    let cache = Arc::new(MemoryCache::default());
    let live = DecisionClient::new(&endpoint(url.clone()), ModelMode::Live)?.with_cache(cache.clone());
    let first = live.decide("state", &questions(2)).await?;
    let replay = DecisionClient::new(&endpoint(url), ModelMode::Replay)?.with_cache(cache);
    let again = replay.decide("state", &questions(2)).await?;
    assert_eq!(again.answers, first.answers);
    assert!(
        !first.cached && again.cached,
        "the replay reply comes from the cache"
    );
    assert!(replay.decide("other", &questions(2)).await.is_err());
    assert_eq!(seen.lock().map_err(|e| e.to_string())?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn calibration_reports_accuracy_by_confidence_band() -> TestResult {
    // The mock always picks "a", more confidently for the first two items.
    let (url, _) = mock(|i, b| (200, answer_all(b, if i < 2 { 0.95 } else { 0.6 })))?;
    let client = DecisionClient::new(&endpoint(url), ModelMode::Live)?;
    let items: Vec<Item> = ["a", "a", "b", "a"]
        .iter()
        .enumerate()
        .map(|(i, expected)| Item {
            id: format!("i{i}"),
            state: format!("note {i}"),
            instructions: "Which?".into(),
            criteria: BTreeMap::from([("a".into(), "first".into()), ("b".into(), "second".into())]),
            expected: (*expected).into(),
        })
        .collect();
    let report = calibrate(&client, &items, 0.9).await?;
    assert_eq!((report.total, report.correct), (4, 3));
    assert_eq!(report.threshold, Some(0.95));
    let text = report.to_string();
    assert!(text.contains("0.90-1.00") && text.contains("100.0%"), "{text}");
    assert_eq!(recommend_threshold(&[(0.9, false)], 0.9), None);
    Ok(())
}

#[test]
fn bundled_calibration_items_are_well_formed() -> TestResult {
    let items: Vec<Item> = serde_json::from_str(include_str!("../calibration/items.json"))?;
    assert!(items.len() >= 30);
    assert!(items.iter().all(|i| i.criteria.contains_key(&i.expected)));
    Ok(())
}

//! Threshold calibration on rule-labelled items.
//!
//! The cascade accepts a Laya answer only above a confidence threshold. This module asks the
//! model about items whose answer the rules already know, then reports accuracy by confidence.
//!
//! Imports: the client and cache of this crate.
//! Exports: [`Item`], [`Report`], [`calibrate`], [`recommend_threshold`].
//! Functions: [`calibrate`] runs the items; [`recommend_threshold`] picks the cut.

use crate::cache::DecisionCache;
use crate::{Answer, DecisionClient, Question};
use ca_core::{Error, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;

/// Lower edges of the report bands.
const BANDS: [f64; 5] = [0.0, 0.5, 0.7, 0.8, 0.9];

/// One choice question with the answer the rules give.
#[derive(Debug, Clone, Deserialize)]
pub struct Item {
    /// Unique name.
    pub id: String,
    /// The text to classify.
    pub state: String,
    /// The question.
    pub instructions: String,
    /// Option key to description.
    pub criteria: BTreeMap<String, String>,
    /// The key the rules chose.
    pub expected: String,
}

/// Result of one calibration run.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// Items asked.
    pub total: usize,
    /// Items where the model agreed with the rules.
    pub correct: usize,
    /// Accuracy wanted above the threshold.
    pub target: f64,
    /// Lowest confidence that reaches the target, if any.
    pub threshold: Option<f64>,
    /// `(confidence, agreed)` per item.
    pub scores: Vec<(f64, bool)>,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "| Confidence | Items | Correct | Accuracy |\n|---|---|---|---|"
        )?;
        let tops = BANDS.iter().skip(1).copied().chain([1.0]);
        for (low, high) in BANDS.into_iter().zip(tops) {
            let band = |c: f64| c >= low && (c < high || high >= 1.0);
            let items = self.scores.iter().filter(|s| band(s.0)).count();
            let right = self.scores.iter().filter(|s| band(s.0) && s.1).count();
            let accuracy = match items {
                0 => "-".to_owned(),
                n => format!("{:.1}%", 100.0 * right as f64 / n as f64),
            };
            writeln!(f, "| {low:.2}-{high:.2} | {items} | {right} | {accuracy} |")?;
        }
        writeln!(f, "\nAgreement: {}/{}.", self.correct, self.total)?;
        match self.threshold {
            Some(t) => writeln!(f, "Threshold for {:.0}% accuracy: {t:.3}.", 100.0 * self.target),
            None => writeln!(f, "No threshold reaches {:.0}% accuracy.", 100.0 * self.target),
        }
    }
}

/// Picks the lowest confidence whose items at or above it reach the target accuracy.
///
/// # Arguments
/// * `scores` - `(confidence, correct)` per item.
/// * `target` - wanted share of correct answers, for example `0.9`.
///
/// # Returns
/// `None` when no cut reaches the target.
pub fn recommend_threshold(scores: &[(f64, bool)], target: f64) -> Option<f64> {
    let mut sorted = scores.to_vec();
    sorted.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (mut right, mut best) = (0usize, None);
    for (i, &(confidence, correct)) in sorted.iter().enumerate() {
        right += usize::from(correct);
        // Equal confidences pass or fail together, so judge only at the end of a tie.
        let tie_ends = sorted.get(i + 1).is_none_or(|n| n.0 < confidence);
        if tie_ends && right as f64 / (i + 1) as f64 >= target {
            best = Some(confidence);
        }
    }
    best
}

/// Asks the model about every item and compares with the rule labels.
///
/// # Arguments
/// * `client` - decision client.
/// * `items` - labelled items.
/// * `target` - wanted accuracy above the threshold.
///
/// # Returns
/// The report.
///
/// # Errors
/// When a call fails or the answer is not a choice.
pub async fn calibrate<C: DecisionCache>(
    client: &DecisionClient<C>,
    items: &[Item],
    target: f64,
) -> Result<Report> {
    let mut scores = Vec::with_capacity(items.len());
    for item in items {
        let question = Question::Choice {
            instructions: item.instructions.clone(),
            criteria: item.criteria.clone(),
        };
        let asked = BTreeMap::from([(item.id.clone(), question)]);
        let reply = client.decide(&item.state, &asked).await?;
        let Some(Answer::Choice {
            choice, confidence, ..
        }) = reply.answers.get(&item.id)
        else {
            return Err(Error::Other(format!(
                "item {}: the answer is not a choice",
                item.id
            )));
        };
        scores.push((*confidence, *choice == item.expected));
    }
    Ok(Report {
        total: scores.len(),
        correct: scores.iter().filter(|s| s.1).count(),
        target,
        threshold: recommend_threshold(&scores, target),
        scores,
    })
}

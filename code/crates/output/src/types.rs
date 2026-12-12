//! JSON records for the published CSV contract.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

/// State of a metric at the evidence cutoff.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The result has settled.
    Confirmed,
    /// The result is still expected.
    Pending,
    /// There is no usable result.
    Unavailable,
    /// The result covers part of the measurement window.
    PartialWindow,
    /// The result comes from a forecast.
    Projected,
}

/// An ad placement scope.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Scope {
    /// Placement ID.
    pub scope_id: String,
    /// Additional keys carried through from the source.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A funded ad in one scope.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Allocation {
    /// Ad variant ID.
    pub ad_variant_id: String,
    /// Placement to fund.
    pub scope: Scope,
    /// Amount to spend in USD.
    #[serde(serialize_with = "serialize_number")]
    pub allocation_usd: f64,
    /// Additional keys carried through from the source.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The metric to optimize.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct PrimaryMetric {
    /// Metric name.
    pub name: String,
    /// Reported value, or null if unavailable.
    #[serde(deserialize_with = "required_nullable")]
    #[serde(serialize_with = "serialize_optional_number")]
    pub value: Option<f64>,
    /// Unit of measure.
    pub unit: String,
    /// State of the result.
    pub status: Status,
    /// Additional keys carried through from the source.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The metric with a limit.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct SecondaryMetric {
    /// Metric name.
    pub name: String,
    /// Reported value, or null if unavailable.
    #[serde(deserialize_with = "required_nullable")]
    #[serde(serialize_with = "serialize_optional_number")]
    pub value: Option<f64>,
    /// Unit of measure.
    pub unit: String,
    /// State of the result.
    pub status: Status,
    /// Comparison operator.
    pub operator: String,
    /// Threshold for the metric.
    #[serde(serialize_with = "serialize_number")]
    pub limit: f64,
    /// Whether the result passes, or null if unknown.
    #[serde(deserialize_with = "required_nullable")]
    pub meets_limit: Option<bool>,
    /// Event count for a rate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numerator: Option<u64>,
    /// Trial count for a rate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denominator: Option<u64>,
    /// Additional keys carried through from the source.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Decision evidence for an ad and scope.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct DecisionMetric {
    /// Ad variant ID.
    pub ad_variant_id: String,
    /// Placement measured.
    pub scope: Scope,
    /// Metric to optimize.
    pub primary: PrimaryMetric,
    /// Metric with a limit.
    pub secondary: SecondaryMetric,
    /// Spend behind the primary result.
    #[serde(serialize_with = "serialize_optional_number")]
    pub spend_usd: Option<f64>,
    /// Outcomes behind the primary result.
    pub qualifying_outcomes: Option<u64>,
    /// Additional keys carried through from the source.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A creative element to keep or change.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct CreativeRecommendation {
    /// Base ad ID, or null for a new idea.
    #[serde(deserialize_with = "required_nullable")]
    pub ad_variant_id: Option<String>,
    /// Part of the creative to keep or change.
    pub element: String,
    /// Recommended action.
    pub proposed_change: String,
    /// Timestamp, image detail, or copy reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// Additional keys carried through from the source.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Design fields shared by completed and proposed tests.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ComparisonDesign {
    /// Arms in the comparison.
    pub arms: Vec<String>,
    /// What differs between arms.
    pub varied: Vec<String>,
    /// What stays the same.
    pub held_fixed: Vec<String>,
    /// Total test cost in USD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(serialize_with = "serialize_optional_number")]
    pub estimated_cost_usd: Option<f64>,
    /// Budget left for the test in USD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(serialize_with = "serialize_optional_number")]
    pub available_for_test_usd: Option<f64>,
    /// Whether the test fits the budget.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fits_budget: Option<bool>,
    /// Whether results can settle by the deadline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fits_deadline: Option<bool>,
    /// Sample sizes when they affect feasibility.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_sizes: Option<Value>,
    /// Additional keys carried through from the source.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A record and the claim it supports.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct EvidenceRef {
    /// ID of the source record.
    pub source_id: String,
    /// Claim that the record supports.
    pub detail: String,
    /// Additional keys carried through from the source.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A completed or proposed comparison.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Comparison {
    /// A comparison with a recorded finding.
    Analyzed {
        /// Recorded comparison ID.
        comparison_id: String,
        /// What the test showed.
        finding: String,
        /// Test arms and conditions.
        #[serde(flatten)]
        design: ComparisonDesign,
    },
    /// A test proposal with a switch criterion.
    Proposed {
        /// A proposed test has no recorded ID. Serializes as null.
        comparison_id: (),
        /// Result that would justify switching.
        decision_rule: String,
        /// Test arms, conditions, and feasibility.
        #[serde(flatten)]
        design: ComparisonDesign,
    },
}

/// Reads a nullable value while requiring the key to be present.
fn required_nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::deserialize(deserializer)
}

/// Rounds a numeric field and writes integral values as JSON integers.
fn serialize_number<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    let rounded = ca_core::num::round2(*value);
    if rounded.fract() == 0.0 && rounded >= i64::MIN as f64 && rounded < i64::MAX as f64 {
        serializer.serialize_i64(rounded as i64)
    } else {
        serializer.serialize_f64(rounded)
    }
}

/// Writes a rounded numeric field or null.
fn serialize_optional_number<S: Serializer>(value: &Option<f64>, serializer: S) -> Result<S::Ok, S::Error> {
    match value {
        Some(number) => serialize_number(number, serializer),
        None => serializer.serialize_none(),
    }
}

//! Typed constraints for one request (`CaseSpec`).
//!
//! The engine reads a [`CaseSpec`] next to the case bundle. Task #10 adds rule parsers for the
//! request templates and limit notes; task #12 lets the decision model and the LLM propose facts.
//!
//! Exports: [`CaseSpec`], [`Mode`], [`SharedCap`], [`CohortBound`], [`Exclusion`],
//! [`TestPricing`], [`Requirement`], [`Fact`], and [`parse`] (rule parsers).

pub mod parse;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How the solver spends the budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Fill pairs in order of efficiency up to every cap.
    #[default]
    Greedy,
    /// Book at most one indivisible block at its signed price; pick the most projected outcomes.
    OneBlock,
    /// Full-budget reservations: pick the one with the highest positive projected net value.
    FullBudgetAlternative,
    /// Fixed booking options from a signed plan: book the legal combination with the most
    /// projected outcomes.
    FixedOptions,
}

/// One market buy inside a fixed booking option.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BookingLeg {
    /// The ad bought.
    pub ad_id: String,
    /// The market, as the request names it (matched to a scope region).
    pub region: String,
    /// Fixed price of the leg.
    pub amount_usd: f64,
    /// Projected qualifying outcomes.
    pub outcomes: i64,
    /// Projected installs, the secondary-rate denominator.
    pub installs: Option<i64>,
    /// Projected secondary events (for example uninstalls), the numerator.
    pub events: Option<i64>,
}

/// One fixed booking option: bought whole or not at all, at most once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BookingOption {
    /// The option's name in the request, for example "Seattle video".
    pub name: String,
    /// Its market buys.
    pub legs: Vec<BookingLeg>,
    /// True for a bundle that overlaps the standalone buys and cannot join them.
    pub bundle: bool,
}

/// A spend cap shared by several ads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedCap {
    /// Ads under the cap.
    pub ads: Vec<String>,
    /// Cap in USD.
    pub amount_usd: f64,
    /// Date the cap was published and took effect.
    pub effective_on: String,
}

/// Worst-case bound for a secondary rate with unresolved items.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CohortBound {
    /// Ad the bound applies to.
    pub ad_id: String,
    /// Events among the adjudicated items.
    pub known_events: i64,
    /// Unresolved items; each may add at most one event.
    pub unresolved: i64,
    /// Fixed denominator.
    pub denominator: i64,
}

/// A pair or ad the client may not fund, with the reason.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Exclusion {
    /// Ad ID.
    pub ad_id: String,
    /// Scope ID; `None` means every scope.
    pub scope_id: Option<String>,
    /// Why it is excluded.
    pub reason: String,
    /// Source record (limit ID, question, media path).
    pub source: String,
}

/// Prices and timing of a proposed test, from the request or a signed limit note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TestPricing {
    /// Media per arm.
    pub per_arm_usd: Option<f64>,
    /// Number of arms (default 2).
    pub arms: Option<u32>,
    /// One-time fee.
    pub setup_fee_usd: Option<f64>,
    /// Date both arms must report by (ISO).
    pub result_by: Option<String>,
    /// Date the test slot starts (ISO); day zero.
    pub slot_date: Option<String>,
    /// Recipients each arm must book.
    pub recipients_per_arm: Option<i64>,
    /// Recipients available per arm in total.
    pub available_per_arm: Option<i64>,
    /// Recipients assigned per arm per day.
    pub per_day: Option<i64>,
    /// Days after delivery for reports.
    pub review_days: Option<i64>,
    /// Source of the terms (`question` or a limit ID).
    pub source: String,
}

impl TestPricing {
    /// Returns arms times media per arm plus the setup fee, if a price is known.
    pub fn total_cost(&self) -> Option<f64> {
        self.per_arm_usd
            .map(|p| p * f64::from(self.arms.unwrap_or(2)) + self.setup_fee_usd.unwrap_or(0.0))
    }
}

/// A creative condition an ad must meet to be funded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Requirement {
    /// Ads it applies to; empty means every ad in the case.
    pub ads: Vec<String>,
    /// Scope it applies to, if limited.
    pub scope_id: Option<String>,
    /// The condition text.
    pub text: String,
    /// Source record (`question` or a limit ID).
    pub source: String,
}

/// One fact taken from the request or a limit note, with where it came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    /// Fact kind, for example `min_outcomes`.
    pub kind: String,
    /// The text it came from.
    pub text: String,
    /// `rules`, `decision_model` or `llm`.
    pub tier: String,
}

/// Constraints of one request beyond the structured CSV columns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CaseSpec {
    /// Solver mode.
    pub mode: Mode,
    /// Fixed booking options, for [`Mode::FixedOptions`].
    #[serde(default)]
    pub booking_options: Vec<BookingOption>,
    /// A secondary-rate cap that every funded market must meet on its own, in percent.
    #[serde(default)]
    pub market_limit_pct: Option<f64>,
    /// Minimum confirmed outcomes before a pair can be funded.
    pub min_outcomes: Option<i64>,
    /// Caps shared across ads.
    pub shared_caps: Vec<SharedCap>,
    /// Signed value per qualifying outcome by ad (overrides `outcome_value_usd`).
    pub value_per_outcome: BTreeMap<String, f64>,
    /// Incentive per outcome subtracted from the value.
    pub incentive_per_outcome: Option<f64>,
    /// Worst-case bounds for pending secondary rates.
    pub cohort_bounds: Vec<CohortBound>,
    /// Pairs or ads that may not be funded.
    pub exclusions: Vec<Exclusion>,
    /// Prices of a proposed test.
    pub test_pricing: Option<TestPricing>,
    /// Creative conditions to check against the media (task #14 turns them into exclusions).
    pub requirements: Vec<Requirement>,
    /// Ad for which a follow-up test is allowed only if its cohort has a settled count of zero.
    pub test_only_if_zero: Option<String>,
    /// Question sentences no rule consumed (sent to the decision model or the LLM).
    pub leftovers: Vec<String>,
    /// Facts behind the fields above.
    pub facts: Vec<Fact>,
}

impl CaseSpec {
    /// Tells whether an (ad, scope) pair is excluded, and why.
    pub fn exclusion(&self, ad_id: &str, scope_id: &str) -> Option<&Exclusion> {
        self.exclusions
            .iter()
            .find(|e| e.ad_id == ad_id && e.scope_id.as_deref().is_none_or(|s| s == scope_id))
    }
}

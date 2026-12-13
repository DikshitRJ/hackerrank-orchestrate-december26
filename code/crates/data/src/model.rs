//! Typed rows of the dataset, built from text rows so SQLite and Postgres give identical values.
//!
//! Exports: one struct per source table, [`Request`] with [`Objective`] and [`Op`], media index
//! rows, [`Row`] and [`FromRow`].

use serde::Serialize;
use std::collections::BTreeMap;

/// One source row: column name to text value (`None` for NULL).
pub type Row = BTreeMap<String, Option<String>>;

/// Errors while building a typed row.
#[derive(Debug, thiserror::Error)]
pub enum RowError {
    /// A required column is missing or NULL.
    #[error("{table}: column {column} is missing")]
    Missing {
        /// Table name.
        table: &'static str,
        /// Column name.
        column: String,
    },
    /// A value does not parse as the column type.
    #[error("{table}: column {column} has bad value {value:?}")]
    Bad {
        /// Table name.
        table: &'static str,
        /// Column name.
        column: String,
        /// The text value.
        value: String,
    },
}

/// Reads typed values out of a [`Row`].
struct Cols<'a> {
    table: &'static str,
    row: &'a Row,
}

impl Cols<'_> {
    /// The column's value, or `None` when it is null or absent.
    fn opt(&self, c: &str) -> Option<String> {
        self.row.get(c).cloned().flatten()
    }
    /// The column's value.
    ///
    /// # Errors
    /// `RowError::Missing` when it is null or absent.
    fn req(&self, c: &str) -> Result<String, RowError> {
        self.opt(c).ok_or_else(|| RowError::Missing {
            table: self.table,
            column: c.to_owned(),
        })
    }
    /// The column's value, or `None` when it is null, absent or blank.
    fn opt_nonempty(&self, c: &str) -> Option<String> {
        self.opt(c).filter(|v| !v.trim().is_empty())
    }
    /// Parses a column value.
    ///
    /// # Errors
    /// `RowError::Bad` when the value does not parse.
    fn parse<T: std::str::FromStr>(&self, c: &str, v: &str) -> Result<T, RowError> {
        v.trim().parse().map_err(|_| RowError::Bad {
            table: self.table,
            column: c.to_owned(),
            value: v.to_owned(),
        })
    }
    /// The column as a number, or `None` when blank.
    ///
    /// # Errors
    /// When the value is not a number.
    fn f64_opt(&self, c: &str) -> Result<Option<f64>, RowError> {
        self.opt_nonempty(c).map(|v| self.parse(c, &v)).transpose()
    }
    /// The column as a number.
    ///
    /// # Errors
    /// When it is blank or not a number.
    fn f64_req(&self, c: &str) -> Result<f64, RowError> {
        self.f64_opt(c)?.ok_or_else(|| RowError::Missing {
            table: self.table,
            column: c.to_owned(),
        })
    }
    /// The column as a whole number, or `None` when blank.
    ///
    /// # Errors
    /// When the value is not a number.
    fn i64_opt(&self, c: &str) -> Result<Option<i64>, RowError> {
        // Postgres may give "12" or "12.0" for a whole number stored as REAL.
        self.f64_opt(c).map(|v| v.map(|f| f as i64))
    }
    /// The column as a flag: "1", "1.0", "true" or "t" is true, and anything else is false.
    ///
    /// # Errors
    /// Never in practice; the `Result` keeps the accessors uniform.
    fn bool(&self, c: &str) -> Result<bool, RowError> {
        Ok(matches!(
            self.opt(c).as_deref().map(str::trim),
            Some("1") | Some("true") | Some("t") | Some("1.0")
        ))
    }
}

/// Builds a typed row from a text [`Row`].
pub trait FromRow: Sized {
    /// Source table name.
    const TABLE: &'static str;
    /// Converts one row.
    ///
    /// # Errors
    /// [`RowError`] when a required column is missing or a value does not parse.
    fn from_row(row: &Row) -> Result<Self, RowError>;
}

/// What the client optimizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Objective {
    /// Lowest spend per qualifying outcome.
    CostPerOutcome,
    /// Highest outcome value minus spend.
    NetValue,
    /// Most qualifying outcomes.
    MaxConfirmedOutcomes,
}

/// Secondary limit operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Op {
    /// The rate must be at or below the limit.
    #[serde(rename = "<=")]
    Le,
    /// The rate must be at or above the limit.
    #[serde(rename = ">=")]
    Ge,
}

impl Op {
    /// Returns `<=` or `>=`.
    pub fn as_str(self) -> &'static str {
        match self {
            Op::Le => "<=",
            Op::Ge => ">=",
        }
    }
    /// Tells whether `value` passes `limit`; the boundary passes.
    pub fn passes(self, value: f64, limit: f64) -> bool {
        match self {
            Op::Le => value <= limit + 1e-9,
            Op::Ge => value >= limit - 1e-9,
        }
    }
}

/// One marketing request (scored or sample).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Request {
    /// Case ID.
    pub case_id: String,
    /// Campaign ID; links the brief.
    pub campaign_id: String,
    /// Free-text question with request terms.
    pub question: String,
    /// Evidence cutoff date (inclusive), ISO format.
    pub as_of: String,
    /// Date the decision is needed, if given.
    pub decision_deadline: Option<String>,
    /// Budget to allocate.
    pub budget_usd: f64,
    /// Primary objective.
    pub objective: Objective,
    /// Event name of the qualifying outcome.
    pub success_event: String,
    /// Value per outcome for net value, if given.
    pub outcome_value_usd: Option<f64>,
    /// Incentive per outcome, if given.
    pub incentive_cost_usd: Option<f64>,
    /// Secondary metric name.
    pub secondary_metric: String,
    /// Secondary operator.
    pub secondary_operator: Op,
    /// Secondary limit in percent.
    pub secondary_limit_pct: f64,
}

impl FromRow for Request {
    const TABLE: &'static str = "marketing_requests";
    fn from_row(row: &Row) -> Result<Self, RowError> {
        let c = Cols {
            table: Self::TABLE,
            row,
        };
        let objective = match c.req("objective")?.trim() {
            "cost_per_outcome" => Objective::CostPerOutcome,
            "net_value" => Objective::NetValue,
            "max_confirmed_outcomes" => Objective::MaxConfirmedOutcomes,
            other => {
                return Err(RowError::Bad {
                    table: Self::TABLE,
                    column: "objective".into(),
                    value: other.into(),
                });
            }
        };
        let secondary_operator = match c.req("secondary_operator")?.trim() {
            "<=" => Op::Le,
            ">=" => Op::Ge,
            other => {
                return Err(RowError::Bad {
                    table: Self::TABLE,
                    column: "secondary_operator".into(),
                    value: other.into(),
                });
            }
        };
        Ok(Self {
            case_id: c.req("case_id")?,
            campaign_id: c.req("campaign_id")?,
            question: c.req("question")?,
            as_of: c.req("as_of")?,
            decision_deadline: c.opt_nonempty("decision_deadline"),
            budget_usd: c.f64_req("budget_usd")?,
            objective,
            success_event: c.req("success_event")?,
            outcome_value_usd: c.f64_opt("outcome_value_usd")?,
            incentive_cost_usd: c.f64_opt("incentive_cost_usd")?,
            secondary_metric: c.req("secondary_metric")?,
            secondary_operator,
            secondary_limit_pct: c.f64_req("secondary_limit_pct")?,
        })
    }
}

/// A market, audience and placement; client scopes carry eligibility and a spend cap.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scope {
    /// Scope ID.
    pub scope_id: String,
    /// Owning case; `None` for peer scopes.
    pub case_id: Option<String>,
    /// Country.
    pub country: Option<String>,
    /// Region.
    pub region: Option<String>,
    /// Audience description.
    pub audience: Option<String>,
    /// Platform.
    pub platform: Option<String>,
    /// Channel or placement.
    pub channel: Option<String>,
    /// Device.
    pub device: Option<String>,
    /// Operating system.
    pub os: Option<String>,
    /// Audience language setting.
    pub language: Option<String>,
    /// Age band.
    pub age_band: Option<String>,
    /// Whether the client may fund it.
    pub eligible: bool,
    /// Scope spend cap; `None` means no cap.
    pub max_spend_usd: Option<f64>,
}

impl FromRow for Scope {
    const TABLE: &'static str = "case_scopes";
    fn from_row(row: &Row) -> Result<Self, RowError> {
        let c = Cols {
            table: Self::TABLE,
            row,
        };
        Ok(Self {
            scope_id: c.req("scope_id")?,
            case_id: c.opt_nonempty("case_id"),
            country: c.opt("country"),
            region: c.opt("region"),
            audience: c.opt("audience"),
            platform: c.opt("platform"),
            channel: c.opt("channel"),
            device: c.opt("device"),
            os: c.opt("os"),
            language: c.opt("language"),
            age_band: c.opt("age_band"),
            eligible: c.bool("eligible")?,
            max_spend_usd: c.f64_opt("max_spend_usd")?,
        })
    }
}

/// One ad variant (client or peer).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ad {
    /// Ad ID.
    pub ad_id: String,
    /// Campaign ID.
    pub campaign_id: String,
    /// Ad copy.
    pub ad_copy: Option<String>,
    /// Call to action label.
    pub cta: Option<String>,
    /// Media path as `media/<brand>/<file>`; `None` for text-only ads.
    pub media_path: Option<String>,
    /// `campaign` or `peer`.
    pub ad_source: String,
    /// Brand.
    pub brand: Option<String>,
}

impl FromRow for Ad {
    const TABLE: &'static str = "ads";
    fn from_row(row: &Row) -> Result<Self, RowError> {
        let c = Cols {
            table: Self::TABLE,
            row,
        };
        Ok(Self {
            ad_id: c.req("ad_id")?,
            campaign_id: c.req("campaign_id")?,
            ad_copy: c.opt("ad_copy"),
            cta: c.opt("cta"),
            media_path: c.opt_nonempty("media_path"),
            ad_source: c.req("ad_source")?,
            brand: c.opt("brand"),
        })
    }
}

/// One delivery segment of an ad in a scope.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Delivery {
    /// Delivery ID.
    pub delivery_id: String,
    /// Scope ID.
    pub scope_id: String,
    /// Delivery date.
    pub delivery_date: Option<String>,
    /// Impressions.
    pub impressions: Option<i64>,
    /// Clicks.
    pub clicks: Option<i64>,
    /// Interactions.
    pub interactions: Option<i64>,
    /// Video starts.
    pub video_starts: Option<i64>,
    /// Spend in USD.
    pub spend_usd: f64,
    /// Ad ID.
    pub ad_id: String,
}

impl FromRow for Delivery {
    const TABLE: &'static str = "delivery_report";
    fn from_row(row: &Row) -> Result<Self, RowError> {
        let c = Cols {
            table: Self::TABLE,
            row,
        };
        Ok(Self {
            delivery_id: c.req("delivery_id")?,
            scope_id: c.req("scope_id")?,
            delivery_date: c.opt("delivery_date"),
            impressions: c.i64_opt("impressions")?,
            clicks: c.i64_opt("clicks")?,
            interactions: c.i64_opt("interactions")?,
            video_starts: c.i64_opt("video_starts")?,
            spend_usd: c.f64_opt("spend_usd")?.unwrap_or(0.0),
            ad_id: c.req("ad_id")?,
        })
    }
}

/// One funnel or outcome snapshot of a delivery.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutcomeReport {
    /// Report ID.
    pub report_id: String,
    /// Delivery ID.
    pub delivery_id: String,
    /// Event name.
    pub event: String,
    /// `funnel` or `outcome`.
    pub stage: String,
    /// Count; `None` while pending.
    pub count: Option<i64>,
    /// Publication date.
    pub reported_on: String,
    /// Date a pending count settles.
    pub settles_on: Option<String>,
    /// Measurement definition or note.
    pub measurement_definition: Option<String>,
}

impl FromRow for OutcomeReport {
    const TABLE: &'static str = "outcome_reports";
    fn from_row(row: &Row) -> Result<Self, RowError> {
        let c = Cols {
            table: Self::TABLE,
            row,
        };
        Ok(Self {
            report_id: c.req("report_id")?,
            delivery_id: c.req("delivery_id")?,
            event: c.req("event")?,
            stage: c.req("stage")?,
            count: c.i64_opt("count")?,
            reported_on: c.req("reported_on")?,
            settles_on: c.opt_nonempty("settles_on"),
            measurement_definition: c.opt_nonempty("measurement_definition"),
        })
    }
}

/// One secondary metric report of a delivery.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SecondaryReport {
    /// Report ID.
    pub report_id: String,
    /// Delivery ID.
    pub delivery_id: String,
    /// Metric name.
    pub metric: String,
    /// Numerator; `None` while pending.
    pub numerator: Option<i64>,
    /// Denominator.
    pub denominator: Option<i64>,
    /// Review window in days.
    pub window_days: Option<i64>,
    /// Publication date.
    pub reported_on: String,
    /// Date a pending value settles.
    pub settles_on: Option<String>,
}

impl FromRow for SecondaryReport {
    const TABLE: &'static str = "secondary_reports";
    fn from_row(row: &Row) -> Result<Self, RowError> {
        let c = Cols {
            table: Self::TABLE,
            row,
        };
        Ok(Self {
            report_id: c.req("report_id")?,
            delivery_id: c.req("delivery_id")?,
            metric: c.req("metric")?,
            numerator: c.i64_opt("numerator")?,
            denominator: c.i64_opt("denominator")?,
            window_days: c.i64_opt("window_days")?,
            reported_on: c.req("reported_on")?,
            settles_on: c.opt_nonempty("settles_on"),
        })
    }
}

/// One ad-specific spend or capacity limit.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AdLimit {
    /// Limit ID.
    pub limit_id: String,
    /// Scope ID.
    pub scope_id: String,
    /// Ad ID.
    pub ad_id: String,
    /// Spend limit.
    pub max_spend_usd: Option<f64>,
    /// Remaining fulfillment capacity.
    pub remaining_capacity: Option<i64>,
    /// Date the limit takes effect.
    pub effective_on: String,
    /// Publication date.
    pub reported_on: String,
    /// Reason text; may carry creative requirements or contribution terms.
    pub reason: Option<String>,
}

impl FromRow for AdLimit {
    const TABLE: &'static str = "ad_limits";
    fn from_row(row: &Row) -> Result<Self, RowError> {
        let c = Cols {
            table: Self::TABLE,
            row,
        };
        Ok(Self {
            limit_id: c.req("limit_id")?,
            scope_id: c.req("scope_id")?,
            ad_id: c.req("ad_id")?,
            max_spend_usd: c.f64_opt("max_spend_usd")?,
            remaining_capacity: c.i64_opt("remaining_capacity")?,
            effective_on: c.req("effective_on")?,
            reported_on: c.req("reported_on")?,
            reason: c.opt_nonempty("reason"),
        })
    }
}

/// One arm assignment of a completed comparison.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AbTestRow {
    /// Comparison ID.
    pub comparison_id: String,
    /// Arm ID.
    pub arm_id: String,
    /// Delivery ID assigned to the arm.
    pub delivery_id: String,
    /// Assignment method.
    pub assignment_method: Option<String>,
    /// What changed between arms.
    pub changed_element: Option<String>,
    /// What was held fixed.
    pub held_fixed: Option<String>,
    /// Publication date.
    pub reported_on: String,
}

impl FromRow for AbTestRow {
    const TABLE: &'static str = "ab_tests";
    fn from_row(row: &Row) -> Result<Self, RowError> {
        let c = Cols {
            table: Self::TABLE,
            row,
        };
        Ok(Self {
            comparison_id: c.req("comparison_id")?,
            arm_id: c.req("arm_id")?,
            delivery_id: c.req("delivery_id")?,
            assignment_method: c.opt("assignment_method"),
            changed_element: c.opt("changed_element"),
            held_fixed: c.opt("held_fixed"),
            reported_on: c.req("reported_on")?,
        })
    }
}

/// Engagement of one video segment in one delivery.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VideoSegment {
    /// Report ID.
    pub segment_report_id: String,
    /// Delivery ID.
    pub delivery_id: String,
    /// Segment start in ms from the start of the original video.
    pub segment_start_ms: i64,
    /// Segment end in ms.
    pub segment_end_ms: i64,
    /// Playbacks at the start.
    pub playbacks_at_start: Option<i64>,
    /// Playbacks at the end.
    pub playbacks_at_end: Option<i64>,
    /// CTA clicks in the segment.
    pub cta_clicks: Option<i64>,
    /// Publication date.
    pub reported_on: String,
}

impl FromRow for VideoSegment {
    const TABLE: &'static str = "video_segment_metrics";
    fn from_row(row: &Row) -> Result<Self, RowError> {
        let c = Cols {
            table: Self::TABLE,
            row,
        };
        Ok(Self {
            segment_report_id: c.req("segment_report_id")?,
            delivery_id: c.req("delivery_id")?,
            segment_start_ms: c.i64_opt("segment_start_ms")?.unwrap_or(0),
            segment_end_ms: c.i64_opt("segment_end_ms")?.unwrap_or(0),
            playbacks_at_start: c.i64_opt("playbacks_at_start")?,
            playbacks_at_end: c.i64_opt("playbacks_at_end")?,
            cta_clicks: c.i64_opt("cta_clicks")?,
            reported_on: c.req("reported_on")?,
        })
    }
}

/// One campaign brief.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Brief {
    /// File name, for example `starbucks.md`.
    pub file: String,
    /// Campaign ID found in the brief, if any.
    pub campaign_id: Option<String>,
    /// Markdown text.
    pub content: String,
}

impl FromRow for Brief {
    const TABLE: &'static str = "campaign_briefs";
    fn from_row(row: &Row) -> Result<Self, RowError> {
        let c = Cols {
            table: Self::TABLE,
            row,
        };
        let content = c.req("content")?;
        let campaign_id = content
            .split('`')
            .find(|s| s.starts_with("campaign_") && s.len() < 20)
            .map(str::to_owned);
        Ok(Self {
            file: c.req("file")?,
            campaign_id,
            content,
        })
    }
}

/// Vision facts for one image or video (from the media index).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MediaAsset {
    /// Path as `ads.media_path` stores it.
    pub media_path: String,
    /// `image` or `video`.
    pub kind: String,
    /// Video length in ms.
    pub duration_ms: Option<i64>,
    /// One-line summary (images).
    pub summary: Option<String>,
    /// Facts JSON (images).
    pub facts: Option<serde_json::Value>,
    /// Vision model.
    pub model: String,
}

impl FromRow for MediaAsset {
    const TABLE: &'static str = "media_assets";
    fn from_row(row: &Row) -> Result<Self, RowError> {
        let c = Cols {
            table: Self::TABLE,
            row,
        };
        Ok(Self {
            media_path: c.req("media_path")?,
            kind: c.req("kind")?,
            duration_ms: c.i64_opt("duration_ms")?,
            summary: c.opt("summary"),
            facts: c.opt("facts_json").and_then(|t| serde_json::from_str(&t).ok()),
            model: c.req("model")?,
        })
    }
}

/// Vision facts for one video frame.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MediaFrame {
    /// Video path.
    pub media_path: String,
    /// Timestamp in ms.
    pub t_ms: i64,
    /// Why the frame was described.
    pub reasons: String,
    /// One-line summary.
    pub summary: Option<String>,
    /// Facts JSON.
    pub facts: Option<serde_json::Value>,
}

impl FromRow for MediaFrame {
    const TABLE: &'static str = "media_frames";
    fn from_row(row: &Row) -> Result<Self, RowError> {
        let c = Cols {
            table: Self::TABLE,
            row,
        };
        Ok(Self {
            media_path: c.req("media_path")?,
            t_ms: c.i64_opt("t_ms")?.unwrap_or(0),
            reasons: c.req("reasons")?,
            summary: c.opt("summary"),
            facts: c.opt("facts_json").and_then(|t| serde_json::from_str(&t).ok()),
        })
    }
}

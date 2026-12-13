//! Loads the whole dataset into memory from the SQLite files or from Postgres.
//!
//! Both loaders read every value as text and build the same typed rows, so a [`Dataset`] is
//! identical whichever source it came from.

use crate::model::*;
use crate::read::{Cell, read_briefs, read_csv, read_sqlite};
use std::path::Path;

/// Errors while loading.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// A source could not be read.
    #[error("read: {0}")]
    Read(#[from] crate::read::ReadError),
    /// A row did not convert.
    #[error("row: {0}")]
    Row(#[from] RowError),
    /// Postgres failure.
    #[error("postgres: {0}")]
    Postgres(#[from] sqlx::Error),
}

/// Every table of the dataset, plus the media index when present.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dataset {
    /// Scored requests (`marketing_requests.csv`).
    pub requests: Vec<Request>,
    /// Sample requests (`sample_marketing_requests.csv`).
    pub sample_requests: Vec<Request>,
    /// Case and peer scopes.
    pub scopes: Vec<Scope>,
    /// Ad catalog.
    pub ads: Vec<Ad>,
    /// Delivery report.
    pub deliveries: Vec<Delivery>,
    /// Outcome and funnel reports.
    pub outcomes: Vec<OutcomeReport>,
    /// Secondary reports.
    pub secondaries: Vec<SecondaryReport>,
    /// Ad limits.
    pub limits: Vec<AdLimit>,
    /// Completed comparison arms.
    pub ab_tests: Vec<AbTestRow>,
    /// Video segment metrics.
    pub segments: Vec<VideoSegment>,
    /// Campaign briefs.
    pub briefs: Vec<Brief>,
    /// Media index assets.
    pub media: Vec<MediaAsset>,
    /// Media index frames.
    pub frames: Vec<MediaFrame>,
}

/// Renders a typed cell as text; a SQL null becomes `None`.
fn cell_text(cell: &Cell) -> Option<String> {
    match cell {
        Cell::Int(v) => v.map(|i| i.to_string()),
        Cell::Real(v) => v.map(|f| f.to_string()),
        Cell::Text(v) => v.clone(),
        Cell::Json(v) => v.as_ref().map(|j| j.to_string()),
    }
}

/// Turns a read table into rows keyed by column name.
fn rows_of(table: &crate::read::Table) -> Vec<Row> {
    table
        .rows
        .iter()
        .map(|r| {
            table
                .columns
                .iter()
                .zip(r)
                .map(|((n, _), c)| (n.clone(), cell_text(c)))
                .collect()
        })
        .collect()
}

/// Parses rows into typed records.
///
/// # Errors
/// On the first row with a missing or malformed column.
fn typed<T: FromRow>(rows: &[Row]) -> Result<Vec<T>, RowError> {
    rows.iter().map(T::from_row).collect()
}

/// Reads one table from the dataset's SQLite file that holds it.
///
/// # Errors
/// When no file has the table or the file cannot be read.
fn sqlite_table(dataset_dir: &Path, table: &str) -> Result<Vec<Row>, LoadError> {
    let tables = read_sqlite(&crate::sqlite_path(dataset_dir, table))?;
    Ok(tables
        .iter()
        .find(|t| t.name == table)
        .map(rows_of)
        .unwrap_or_default())
}

/// Loads the dataset from the SQLite and CSV files.
///
/// # Arguments
/// * `dataset_dir` - the dataset folder.
/// * `media_index` - path of `media_index.sqlite`; skipped when missing.
///
/// # Errors
/// [`LoadError`] when a file cannot be read or a row does not convert.
pub fn load_files(dataset_dir: &Path, media_index: &Path) -> Result<Dataset, LoadError> {
    let csv_rows = |file: &str, table: &str| -> Result<Vec<Row>, LoadError> {
        Ok(rows_of(&read_csv(&dataset_dir.join(file), table)?))
    };
    let mut ds = Dataset {
        requests: typed(&csv_rows("marketing_requests.csv", "marketing_requests")?)?,
        sample_requests: typed(&csv_rows(
            "sample_marketing_requests.csv",
            "sample_marketing_requests",
        )?)?,
        scopes: typed(&sqlite_table(dataset_dir, "case_scopes")?)?,
        ads: typed(&sqlite_table(dataset_dir, "ads")?)?,
        deliveries: typed(&sqlite_table(dataset_dir, "delivery_report")?)?,
        outcomes: typed(&sqlite_table(dataset_dir, "outcome_reports")?)?,
        secondaries: typed(&sqlite_table(dataset_dir, "secondary_reports")?)?,
        limits: typed(&sqlite_table(dataset_dir, "ad_limits")?)?,
        ab_tests: typed(&sqlite_table(dataset_dir, "ab_tests")?)?,
        segments: typed(&sqlite_table(dataset_dir, "video_segment_metrics")?)?,
        briefs: typed(&rows_of(&read_briefs(&dataset_dir.join("campaign_briefs"))?))?,
        ..Dataset::default()
    };
    if media_index.is_file() {
        for t in read_sqlite(media_index)? {
            match t.name.as_str() {
                "media_assets" => ds.media = typed(&rows_of(&t))?,
                "media_frames" => ds.frames = typed(&rows_of(&t))?,
                _ => {}
            }
        }
    }
    ds.sort();
    Ok(ds)
}

/// Reads one table from a Postgres schema, with every column cast to text.
///
/// # Errors
/// When the query fails.
async fn pg_table(pool: &sqlx::PgPool, schema: &str, table: &str) -> Result<Vec<Row>, LoadError> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = $1 AND table_name = $2)",
    )
    .bind(schema)
    .bind(table)
    .fetch_one(pool)
    .await?;
    if !exists {
        return Ok(Vec::new());
    }
    let q = format!("SELECT to_jsonb(t) FROM \"{schema}\".\"{table}\" t");
    let values: Vec<serde_json::Value> = sqlx::query_scalar(sqlx::AssertSqlSafe(q)).fetch_all(pool).await?;
    Ok(values
        .into_iter()
        .map(|v| match v {
            serde_json::Value::Object(m) => m
                .into_iter()
                .map(|(k, v)| {
                    let text = match v {
                        serde_json::Value::Null => None,
                        serde_json::Value::String(s) => Some(s),
                        other => Some(other.to_string()),
                    };
                    (k, text)
                })
                .collect(),
            _ => Row::new(),
        })
        .collect())
}

/// Loads the dataset from a seeded Postgres schema.
///
/// # Arguments
/// * `pool` - Postgres pool with read access to `schema`.
/// * `schema` - the seeded schema, normally `dataset`. Callers pass a trusted constant.
///
/// # Errors
/// [`LoadError`] on a Postgres failure or a row that does not convert.
pub async fn load_postgres(pool: &sqlx::PgPool, schema: &str) -> Result<Dataset, LoadError> {
    let mut ds = Dataset {
        requests: typed(&pg_table(pool, schema, "marketing_requests").await?)?,
        sample_requests: typed(&pg_table(pool, schema, "sample_marketing_requests").await?)?,
        scopes: typed(&pg_table(pool, schema, "case_scopes").await?)?,
        ads: typed(&pg_table(pool, schema, "ads").await?)?,
        deliveries: typed(&pg_table(pool, schema, "delivery_report").await?)?,
        outcomes: typed(&pg_table(pool, schema, "outcome_reports").await?)?,
        secondaries: typed(&pg_table(pool, schema, "secondary_reports").await?)?,
        limits: typed(&pg_table(pool, schema, "ad_limits").await?)?,
        ab_tests: typed(&pg_table(pool, schema, "ab_tests").await?)?,
        segments: typed(&pg_table(pool, schema, "video_segment_metrics").await?)?,
        briefs: typed(&pg_table(pool, schema, "campaign_briefs").await?)?,
        media: typed(&pg_table(pool, schema, "media_assets").await?)?,
        frames: typed(&pg_table(pool, schema, "media_frames").await?)?,
    };
    ds.sort();
    Ok(ds)
}

impl Dataset {
    /// Sorts every table by its key so both loaders give the same order.
    fn sort(&mut self) {
        self.requests.sort_by(|a, b| a.case_id.cmp(&b.case_id));
        self.sample_requests.sort_by(|a, b| a.case_id.cmp(&b.case_id));
        self.scopes.sort_by(|a, b| a.scope_id.cmp(&b.scope_id));
        self.ads.sort_by(|a, b| a.ad_id.cmp(&b.ad_id));
        self.deliveries.sort_by(|a, b| a.delivery_id.cmp(&b.delivery_id));
        self.outcomes.sort_by(|a, b| a.report_id.cmp(&b.report_id));
        self.secondaries.sort_by(|a, b| a.report_id.cmp(&b.report_id));
        self.limits.sort_by(|a, b| a.limit_id.cmp(&b.limit_id));
        self.ab_tests.sort_by(|a, b| {
            (&a.comparison_id, &a.arm_id, &a.delivery_id).cmp(&(&b.comparison_id, &b.arm_id, &b.delivery_id))
        });
        self.segments
            .sort_by(|a, b| a.segment_report_id.cmp(&b.segment_report_id));
        self.briefs.sort_by(|a, b| a.file.cmp(&b.file));
        self.media.sort_by(|a, b| a.media_path.cmp(&b.media_path));
        self.frames
            .sort_by(|a, b| (&a.media_path, a.t_ms).cmp(&(&b.media_path, b.t_ms)));
    }

    /// Finds a request by case ID among scored and sample requests.
    pub fn request(&self, case_id: &str) -> Option<&Request> {
        self.requests
            .iter()
            .chain(&self.sample_requests)
            .find(|r| r.case_id == case_id)
    }
}

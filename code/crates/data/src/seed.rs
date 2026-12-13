//! Copies dataset sources into a Postgres schema, one transaction per source.
//!
//! The table `<schema>.source_files` records each source's SHA-256 and row count. A source whose
//! hash is unchanged is skipped, so a second run changes nothing.

use crate::read::{Cell, ReadError, Table, read_briefs, read_csv, read_sqlite};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, QueryBuilder};
use std::path::{Path, PathBuf};

/// Postgres accepts at most 65535 bind parameters per statement.
const MAX_BINDS: usize = 60_000;

/// What a source is and how to read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceKind {
    /// A SQLite file; every user table is copied.
    Sqlite,
    /// A CSV file copied to one TEXT table of this name.
    Csv(String),
    /// The campaign briefs folder.
    Briefs,
}

/// One source to seed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Name recorded in `source_files`, for example `ads.sqlite`.
    pub name: String,
    /// File or folder on disk.
    pub path: PathBuf,
    /// How to read it.
    pub kind: SourceKind,
}

/// Errors while seeding.
#[derive(Debug, thiserror::Error)]
pub enum SeedError {
    /// A source could not be read.
    #[error("read {source_name}: {error}")]
    Read {
        /// Source name.
        source_name: String,
        /// Underlying error.
        error: ReadError,
    },
    /// File system failure while hashing.
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    /// Postgres failure.
    #[error("postgres: {0}")]
    Postgres(#[from] sqlx::Error),
    /// A schema name with characters other than lowercase letters, digits and `_`.
    #[error("invalid schema name {0:?}")]
    Schema(String),
}

/// Result of one seeding run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Sources copied in this run, with their row counts.
    pub loaded: Vec<(String, u64)>,
    /// Sources skipped because their hash was unchanged.
    pub skipped: Vec<String>,
}

/// Lists every source of the dataset, plus the media index when its file exists.
///
/// # Arguments
/// * `dataset_dir` - the dataset folder.
/// * `media_index` - path of `media_index.sqlite`; skipped when missing.
///
/// # Returns
/// The 8 SQLite sources, 3 CSV files, the briefs and the media index, in that order.
pub fn sources(dataset_dir: &Path, media_index: &Path) -> Vec<Source> {
    let mut out: Vec<Source> = crate::SQLITE_SOURCES
        .iter()
        .map(|t| Source {
            name: format!("{t}.sqlite"),
            path: crate::sqlite_path(dataset_dir, t),
            kind: SourceKind::Sqlite,
        })
        .collect();
    for table in ["marketing_requests", "sample_marketing_requests", "sample_output"] {
        out.push(Source {
            name: format!("{table}.csv"),
            path: dataset_dir.join(format!("{table}.csv")),
            kind: SourceKind::Csv(table.to_owned()),
        });
    }
    out.push(Source {
        name: "campaign_briefs".to_owned(),
        path: dataset_dir.join("campaign_briefs"),
        kind: SourceKind::Briefs,
    });
    if media_index.is_file() {
        out.push(Source {
            name: "media_index.sqlite".to_owned(),
            path: media_index.to_owned(),
            kind: SourceKind::Sqlite,
        });
    }
    out
}

/// Hashes a file, or every file of a folder in name order (names and bytes).
///
/// # Errors
/// [`SeedError::Io`] when a file cannot be read.
pub fn source_hash(path: &Path) -> Result<String, SeedError> {
    let mut hasher = Sha256::new();
    if path.is_dir() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(path)?
            .map(|e| e.map(|e| e.path()))
            .collect::<Result<_, _>>()?;
        files.sort();
        for f in files.iter().filter(|f| f.is_file()) {
            hasher.update(
                f.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            );
            hasher.update(std::fs::read(f)?);
        }
    } else {
        hasher.update(std::fs::read(path)?);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Reads every table of one seed source.
///
/// # Errors
/// `SeedError::Read` when the source cannot be opened or read.
fn read(source: &Source) -> Result<Vec<Table>, SeedError> {
    let wrap = |error| SeedError::Read {
        source_name: source.name.clone(),
        error,
    };
    match &source.kind {
        SourceKind::Sqlite => read_sqlite(&source.path).map_err(wrap),
        SourceKind::Csv(table) => read_csv(&source.path, table).map(|t| vec![t]).map_err(wrap),
        SourceKind::Briefs => read_briefs(&source.path).map(|t| vec![t]).map_err(wrap),
    }
}

/// Formats a SQL string and marks it as audited. Every identifier in it went through [`ident`]
/// and the schema name through [`check_schema`]; values are always bound, never formatted in.
macro_rules! sql {
    ($($arg:tt)*) => {
        sqlx::AssertSqlSafe(format!($($arg)*))
    };
}

/// Quotes a name as a Postgres identifier.
fn ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Accepts only a schema name of lowercase letters, digits and underscores, because the name goes into SQL text.
///
/// # Errors
/// `SeedError` for any other name.
fn check_schema(schema: &str) -> Result<(), SeedError> {
    let ok = !schema.is_empty()
        && schema
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if ok {
        Ok(())
    } else {
        Err(SeedError::Schema(schema.to_owned()))
    }
}

/// Creates one table in the schema and copies its rows in.
///
/// # Errors
/// When a statement fails.
async fn copy_table(tx: &mut sqlx::PgConnection, schema: &str, table: &Table) -> Result<(), SeedError> {
    let full = format!("{}.{}", ident(schema), ident(&table.name));
    sqlx::query(sql!("DROP TABLE IF EXISTS {full}"))
        .execute(&mut *tx)
        .await?;
    let cols: Vec<String> = table
        .columns
        .iter()
        .map(|(n, t)| format!("{} {}", ident(n), t.sql()))
        .collect();
    sqlx::query(sql!("CREATE TABLE {full} ({})", cols.join(", ")))
        .execute(&mut *tx)
        .await?;
    let names: Vec<String> = table.columns.iter().map(|(n, _)| ident(n)).collect();
    let per_batch = (MAX_BINDS / table.columns.len().max(1)).max(1);
    for chunk in table.rows.chunks(per_batch) {
        let mut qb: QueryBuilder<Postgres> =
            QueryBuilder::new(format!("INSERT INTO {full} ({}) ", names.join(", ")));
        qb.push_values(chunk, |mut b, row| {
            for cell in row {
                match cell {
                    Cell::Int(v) => b.push_bind(*v),
                    Cell::Real(v) => b.push_bind(*v),
                    Cell::Text(v) => b.push_bind(v.clone()),
                    Cell::Json(v) => b.push_bind(v.clone()),
                };
            }
        });
        qb.build().execute(&mut *tx).await?;
    }
    Ok(())
}

/// Seeds every source into a schema.
///
/// # Arguments
/// * `pool` - Postgres pool of a role that may create tables in `schema`.
/// * `schema` - target schema, created when missing (`dataset` in production).
/// * `sources` - from [`sources`].
/// * `force` - copy sources even when their hash is unchanged.
///
/// # Returns
/// The sources loaded and skipped.
///
/// # Errors
/// The first read or Postgres failure; the failing source's transaction rolls back.
pub async fn seed(pool: &PgPool, schema: &str, sources: &[Source], force: bool) -> Result<Report, SeedError> {
    check_schema(schema)?;
    let s = ident(schema);
    sqlx::query(sql!("CREATE SCHEMA IF NOT EXISTS {s}"))
        .execute(pool)
        .await?;
    sqlx::query(sql!(
        "CREATE TABLE IF NOT EXISTS {s}.source_files (source TEXT PRIMARY KEY, sha256 TEXT NOT NULL, \
         tables TEXT[] NOT NULL, row_count BIGINT NOT NULL, loaded_at TIMESTAMPTZ NOT NULL DEFAULT now())"
    ))
    .execute(pool)
    .await?;
    let mut report = Report::default();
    for source in sources {
        let hash = source_hash(&source.path)?;
        let stored: Option<String> =
            sqlx::query_scalar(sql!("SELECT sha256 FROM {s}.source_files WHERE source = $1"))
                .bind(&source.name)
                .fetch_optional(pool)
                .await?;
        if !force && stored.as_deref() == Some(hash.as_str()) {
            report.skipped.push(source.name.clone());
            continue;
        }
        let tables = read(source)?;
        let rows: u64 = tables.iter().map(|t| t.rows.len() as u64).sum();
        let mut tx = pool.begin().await?;
        for table in &tables {
            copy_table(&mut tx, schema, table).await?;
        }
        let names: Vec<String> = tables.iter().map(|t| t.name.clone()).collect();
        sqlx::query(sql!(
            "INSERT INTO {s}.source_files (source, sha256, tables, row_count) VALUES ($1, $2, $3, $4) \
             ON CONFLICT (source) DO UPDATE SET sha256 = EXCLUDED.sha256, tables = EXCLUDED.tables, \
             row_count = EXCLUDED.row_count, loaded_at = now()"
        ))
        .bind(&source.name)
        .bind(&hash)
        .bind(&names)
        .bind(rows as i64)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        tracing::info!(source = %source.name, rows, "seeded");
        report.loaded.push((source.name.clone(), rows));
    }
    Ok(report)
}

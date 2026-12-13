//! Reads dataset sources into typed in-memory tables.
//!
//! Column types come from the data, not the declared SQLite types: all integers give BIGINT, all
//! numbers give DOUBLE PRECISION, a `*_json` column whose text all parses gives JSONB, anything
//! else gives TEXT. CSV columns stay TEXT so every value keeps its exact text.

use rusqlite::types::Value as SqlValue;
use serde_json::Value as JsonValue;
use std::path::Path;

/// Postgres column type of a seeded column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColType {
    /// BIGINT.
    Int,
    /// DOUBLE PRECISION.
    Real,
    /// TEXT.
    Text,
    /// JSONB.
    Json,
}

impl ColType {
    /// Returns the Postgres type name.
    pub fn sql(self) -> &'static str {
        match self {
            ColType::Int => "BIGINT",
            ColType::Real => "DOUBLE PRECISION",
            ColType::Text => "TEXT",
            ColType::Json => "JSONB",
        }
    }
}

/// One value, already converted to its column type.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    /// BIGINT value.
    Int(Option<i64>),
    /// DOUBLE PRECISION value.
    Real(Option<f64>),
    /// TEXT value.
    Text(Option<String>),
    /// JSONB value.
    Json(Option<JsonValue>),
}

/// One table to seed.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    /// Table name in Postgres.
    pub name: String,
    /// Column names and types, in source order.
    pub columns: Vec<(String, ColType)>,
    /// Rows; each has one cell per column.
    pub rows: Vec<Vec<Cell>>,
}

/// Errors while reading a source.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    /// File system failure.
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    /// SQLite failure.
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// CSV failure.
    #[error("csv: {0}")]
    Csv(#[from] csv::Error),
}

/// Picks a column type from its non-null values; a `*_json` column whose values all parse becomes JSON.
fn infer(name: &str, values: &[&SqlValue]) -> ColType {
    let non_null: Vec<&&SqlValue> = values.iter().filter(|v| !matches!(v, SqlValue::Null)).collect();
    if non_null.iter().all(|v| matches!(v, SqlValue::Integer(_))) && !non_null.is_empty() {
        return ColType::Int;
    }
    if non_null
        .iter()
        .all(|v| matches!(v, SqlValue::Integer(_) | SqlValue::Real(_)))
        && !non_null.is_empty()
    {
        return ColType::Real;
    }
    let json_text = |v: &&&SqlValue| match v {
        SqlValue::Text(t) => serde_json::from_str::<JsonValue>(t).is_ok(),
        _ => false,
    };
    if name.ends_with("_json") && !non_null.is_empty() && non_null.iter().all(json_text) {
        return ColType::Json;
    }
    ColType::Text
}

/// Converts one SQLite value to a cell of the column's type.
fn convert(ty: ColType, v: &SqlValue) -> Cell {
    let text = || match v {
        SqlValue::Null => None,
        SqlValue::Integer(i) => Some(i.to_string()),
        SqlValue::Real(r) => Some(r.to_string()),
        SqlValue::Text(t) => Some(t.clone()),
        SqlValue::Blob(b) => Some(String::from_utf8_lossy(b).into_owned()),
    };
    match ty {
        ColType::Int => Cell::Int(match v {
            SqlValue::Integer(i) => Some(*i),
            _ => None,
        }),
        ColType::Real => Cell::Real(match v {
            SqlValue::Integer(i) => Some(*i as f64),
            SqlValue::Real(r) => Some(*r),
            _ => None,
        }),
        ColType::Text => Cell::Text(text()),
        ColType::Json => Cell::Json(text().and_then(|t| serde_json::from_str(&t).ok())),
    }
}

/// Reads every user table of a SQLite file.
///
/// # Arguments
/// * `path` - the SQLite file, opened read-only.
///
/// # Returns
/// Tables sorted by name, rows in rowid order.
///
/// # Errors
/// [`ReadError::Sqlite`] when the file or a table cannot be read.
pub fn read_sqlite(path: &Path) -> Result<Vec<Table>, ReadError> {
    let conn = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut names_stmt = conn.prepare(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )?;
    let names: Vec<String> = names_stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut tables = Vec::new();
    for name in names {
        let quoted = name.replace('"', "\"\"");
        let mut stmt = conn.prepare(&format!("SELECT * FROM \"{quoted}\""))?;
        let col_names: Vec<String> = stmt.column_names().map(str::to_owned).collect();
        let n = col_names.len();
        let raw: Vec<Vec<SqlValue>> = stmt
            .query_map([], |r| (0..n).map(|i| r.get::<_, SqlValue>(i)).collect())?
            .collect::<Result<_, _>>()?;
        let types: Vec<ColType> = (0..n)
            .map(|i| infer(&col_names[i], &raw.iter().map(|row| &row[i]).collect::<Vec<_>>()))
            .collect();
        let rows = raw
            .iter()
            .map(|row| row.iter().zip(&types).map(|(v, t)| convert(*t, v)).collect())
            .collect();
        tables.push(Table {
            name,
            columns: col_names.into_iter().zip(types).collect(),
            rows,
        });
    }
    Ok(tables)
}

/// Reads a CSV file with a header into one TEXT table.
///
/// # Arguments
/// * `path` - the CSV file.
/// * `table` - the Postgres table name.
///
/// # Errors
/// [`ReadError::Csv`] when the file cannot be parsed.
pub fn read_csv(path: &Path, table: &str) -> Result<Table, ReadError> {
    let mut reader = csv::Reader::from_path(path)?;
    let columns = reader
        .headers()?
        .iter()
        .map(|h| (h.to_owned(), ColType::Text))
        .collect();
    let mut rows = Vec::new();
    for record in reader.records() {
        rows.push(record?.iter().map(|v| Cell::Text(Some(v.to_owned()))).collect());
    }
    Ok(Table {
        name: table.to_owned(),
        columns,
        rows,
    })
}

/// Reads the Markdown campaign briefs into the table `campaign_briefs (file, brand, content)`.
///
/// # Arguments
/// * `dir` - the `campaign_briefs` folder.
///
/// # Errors
/// [`ReadError::Io`] when a file cannot be read.
pub fn read_briefs(dir: &Path) -> Result<Table, ReadError> {
    let mut files: Vec<_> = std::fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    files.retain(|p| p.extension().is_some_and(|e| e == "md"));
    files.sort();
    let mut rows = Vec::new();
    for file in files {
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let brand = name.trim_end_matches(".md").to_owned();
        rows.push(vec![
            Cell::Text(Some(name)),
            Cell::Text(Some(brand)),
            Cell::Text(Some(std::fs::read_to_string(&file)?)),
        ]);
    }
    let columns = ["file", "brand", "content"]
        .iter()
        .map(|c| ((*c).to_owned(), ColType::Text))
        .collect();
    Ok(Table {
        name: "campaign_briefs".to_owned(),
        columns,
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_types_from_values() {
        let (i, r, t, n) = (
            SqlValue::Integer(3),
            SqlValue::Real(1.5),
            SqlValue::Text("[1]".into()),
            SqlValue::Null,
        );
        assert_eq!(infer("a", &[&i, &n]), ColType::Int);
        assert_eq!(infer("a", &[&i, &r]), ColType::Real);
        assert_eq!(infer("a", &[&i, &t]), ColType::Text);
        assert_eq!(infer("facts_json", &[&t, &n]), ColType::Json);
        assert_eq!(infer("facts", &[&t]), ColType::Text);
        assert_eq!(infer("a", &[&n]), ColType::Text);
    }
}

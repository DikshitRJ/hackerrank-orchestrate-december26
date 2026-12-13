//! Integration tests of the media watcher.
//!
//! Imports: `ca_ops`, `rusqlite`, `sha2`, `tempfile`. Functions: `fixture`,
//! `a_changed_byte_is_detected`, `an_unchanged_asset_is_not_queued`,
//! `a_missing_tool_is_not_found`, `segments_keep_their_start_time`.
//! The queue test needs `DATABASE_URL` and skips without it.

use std::path::{Path, PathBuf};

use ca_ops::media::{self, Change};
use sha2::{Digest, Sha256};

/// Makes `media/<brand>/{a,b}.jpg` and an index that holds both hashes.
fn fixture(root: &Path, brand: &str) -> anyhow::Result<(PathBuf, PathBuf)> {
    let dir = root.join("media");
    std::fs::create_dir_all(dir.join(brand))?;
    let index = root.join("index.sqlite");
    let db = rusqlite::Connection::open(&index)?;
    db.execute_batch("CREATE TABLE media_assets (media_path TEXT PRIMARY KEY, sha256 TEXT)")?;
    for name in ["a", "b"] {
        let path = format!("media/{brand}/{name}.jpg");
        let bytes = format!("image {name}");
        std::fs::write(root.join(&path), &bytes)?;
        db.execute(
            "INSERT INTO media_assets VALUES (?1, ?2)",
            [path, hex::encode(Sha256::digest(bytes.as_bytes()))],
        )?;
    }
    Ok((dir, index))
}

/// A changed byte gives `Changed`, a new file gives `New`, the rest stay `Unchanged`.
#[test]
fn a_changed_byte_is_detected() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let (dir, index) = fixture(tmp.path(), "x")?;
    std::fs::write(dir.join("x/a.jpg"), "image A")?;
    std::fs::write(dir.join("x/c.mp4"), "video")?;
    std::fs::write(dir.join("x/notes.txt"), "not media")?;
    let scan = media::scan(&dir, &index)?;
    let got: Vec<(&str, &str)> = scan
        .changes
        .iter()
        .map(|c| match c {
            Change::New { path, .. } => ("new", path.as_str()),
            Change::Changed { path, .. } => ("changed", path.as_str()),
            Change::Unchanged { path, .. } => ("unchanged", path.as_str()),
        })
        .collect();
    assert_eq!(
        got,
        [
            ("changed", "media/x/a.jpg"),
            ("unchanged", "media/x/b.jpg"),
            ("new", "media/x/c.mp4"),
        ]
    );
    Ok(())
}

/// Spec: an unchanged asset is not queued. A changed one is queued once.
#[tokio::test]
async fn an_unchanged_asset_is_not_queued() -> anyhow::Result<()> {
    if std::env::var("DATABASE_URL").is_err() {
        eprintln!("skipped: DATABASE_URL is not set");
        return Ok(());
    }
    let pool = ca_ops::db::connect().await?;
    ca_ops::db::migrate(&pool).await?;
    let brand = format!(
        "media-test-{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    );
    let tmp = tempfile::tempdir()?;
    let (dir, index) = fixture(tmp.path(), &brand)?;

    let scan = media::scan(&dir, &index)?;
    assert_eq!(media::enqueue_changes(&pool, &scan.changes).await?, 0);

    std::fs::write(dir.join(&brand).join("a.jpg"), "image A")?;
    let scan = media::scan(&dir, &index)?;
    assert_eq!(media::enqueue_changes(&pool, &scan.changes).await?, 1);
    assert_eq!(media::enqueue_changes(&pool, &scan.changes).await?, 0);
    let keys: Vec<String> =
        sqlx::query_scalar("SELECT idem_key FROM ops.jobs WHERE kind = 'index_media' AND idem_key LIKE $1")
            .bind(format!("media/{brand}/%"))
            .fetch_all(&pool)
            .await?;
    assert_eq!(keys.len(), 1);
    assert!(keys[0].starts_with(&format!("media/{brand}/a.jpg:")));
    sqlx::query("DELETE FROM ops.jobs WHERE idem_key LIKE $1")
        .bind(format!("media/{brand}/%"))
        .execute(&pool)
        .await?;
    Ok(())
}

/// A tool that is not on the search path is not found.
#[test]
fn a_missing_tool_is_not_found() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().as_os_str();
    assert!(media::find_in(path, &["tesseract"]).is_none());
    std::fs::write(tmp.path().join("tesseract"), "")?;
    assert!(media::find_in(path, &["whisper", "tesseract"]).is_some());
    Ok(())
}

/// Both whisper tools print `[start --> end] text`; the start time is kept.
#[test]
fn segments_keep_their_start_time() {
    let out = "Detecting language\n[00:00.000 --> 00:04.000]  Hello\n[01:00:02.500 --> 01:00:03.000] Bye\n";
    assert_eq!(
        media::segments(out),
        [(0, "Hello".to_owned()), (3_602_500, "Bye".to_owned())]
    );
}

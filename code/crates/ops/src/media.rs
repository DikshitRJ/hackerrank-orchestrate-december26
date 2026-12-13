//! Content-hash media watcher, optional OCR and speech-to-text.
//!
//! The watcher compares the sha256 of each media file with the media index and queues an
//! `index_media` job only for a new or changed file. OCR and speech-to-text use local tools
//! when they are on `PATH`.
//!
//! Imports: `rusqlite` (the index, read only), `sha2`, `sqlx` (`ops.media_text`),
//! [`crate::queue`], [`crate::db`].
//! Exports: `Change`, `Scan`, `diff`, `scan`, `enqueue_changes`, `find_in`, `segments`, `cli`.
//! Functions: the exports, `collect`, `index_path`, `run`, `require`, `store`, `ocr`,
//! `transcribe`, `scan_command`, `flag`.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

/// File extensions that count as media.
const EXTENSIONS: [&str; 8] = ["jpg", "jpeg", "png", "webp", "gif", "mp4", "mov", "webm"];

/// Cost of the one-time media index build (`code/evaluation/usage_report.md`).
const INDEX_BUILD_USD: f64 = 0.0630;

/// How one media file compares with its index row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The index has no row for the path.
    New {
        /// Path as the index stores it.
        path: String,
        /// Hash of the file.
        sha256: String,
    },
    /// The index row has another hash.
    Changed {
        /// Path as the index stores it.
        path: String,
        /// Hash of the file.
        sha256: String,
    },
    /// The index row has the same hash.
    Unchanged {
        /// Path as the index stores it.
        path: String,
        /// Hash of the file.
        sha256: String,
    },
}

/// The result of one scan of the media folder.
#[derive(Debug)]
pub struct Scan {
    /// One entry per media file, in path order.
    pub changes: Vec<Change>,
    /// Bytes hashed.
    pub bytes: u64,
    /// Rows in the media index.
    pub indexed: usize,
}

/// Compares file hashes with the index.
///
/// `files` holds `(path, sha256)` pairs and `index` maps a path to its indexed hash.
/// Returns one [`Change`] per file, in the order of `files`.
#[must_use]
pub fn diff(files: &[(String, String)], index: &HashMap<String, String>) -> Vec<Change> {
    files
        .iter()
        .map(|(path, sha256)| {
            let (path, sha256) = (path.clone(), sha256.clone());
            match index.get(&path) {
                None => Change::New { path, sha256 },
                Some(old) if *old == sha256 => Change::Unchanged { path, sha256 },
                Some(_) => Change::Changed { path, sha256 },
            }
        })
        .collect()
}

/// Adds every media file below `dir` to `out`.
///
/// # Errors
/// When a folder cannot be read.
fn collect(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            collect(&path, out)?;
        } else if path
            .extension()
            .and_then(OsStr::to_str)
            .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        {
            out.push(path);
        }
    }
    Ok(())
}

/// Hashes every file in `media_dir` and compares it with the `media_assets` table of `index`.
///
/// The index stores paths as `media/<brand>/<file>`, so a file path is `media/` plus its path
/// below `media_dir`.
///
/// # Errors
/// When a file or the index cannot be read.
pub fn scan(media_dir: &Path, index: &Path) -> Result<Scan> {
    let db = rusqlite::Connection::open_with_flags(index, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("cannot open {}", index.display()))?;
    let known: HashMap<String, String> = db
        .prepare("SELECT media_path, sha256 FROM media_assets")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut paths = Vec::new();
    collect(media_dir, &mut paths)?;
    paths.sort();
    let mut files = Vec::with_capacity(paths.len());
    let mut bytes = 0;
    for path in paths {
        let data = std::fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
        bytes += data.len() as u64;
        let below = path.strip_prefix(media_dir)?.to_string_lossy();
        files.push((format!("media/{below}"), hex::encode(Sha256::digest(&data))));
    }
    Ok(Scan {
        changes: diff(&files, &known),
        bytes,
        indexed: known.len(),
    })
}

/// Queues one `index_media` job for each new or changed file.
///
/// The job key is `<path>:<sha256>`, so an open job for the same content is not queued twice.
/// Returns the number of jobs queued.
///
/// # Errors
/// When an insert fails.
pub async fn enqueue_changes(pool: &PgPool, changes: &[Change]) -> Result<usize> {
    let mut queued = 0;
    for change in changes {
        let (path, sha256) = match change {
            Change::New { path, sha256 } | Change::Changed { path, sha256 } => (path, sha256),
            Change::Unchanged { .. } => continue,
        };
        let payload = serde_json::json!({ "media_path": path, "sha256": sha256 });
        let key = format!("{path}:{sha256}");
        if crate::queue::enqueue(pool, "index_media", &key, &payload)
            .await?
            .is_some()
        {
            queued += 1;
        }
    }
    Ok(queued)
}

/// Returns the first of `names` that is a file in a folder of the search path `path`.
#[must_use]
pub fn find_in(path: &OsStr, names: &[&str]) -> Option<PathBuf> {
    names.iter().find_map(|name| {
        std::env::split_paths(path)
            .map(|dir| dir.join(name))
            .find(|p| p.is_file())
    })
}

/// Finds a tool on `PATH`.
///
/// # Errors
/// When none of `names` is on `PATH`.
fn require(names: &[&str]) -> Result<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    find_in(&path, names).with_context(|| {
        format!(
            "{} is not on PATH; install it to use this command",
            names.join(" or ")
        )
    })
}

/// Runs a tool and returns its standard output.
///
/// # Errors
/// When the tool does not start or exits with an error.
fn run(command: &mut Command) -> Result<String> {
    let out = command
        .output()
        .with_context(|| format!("cannot run {command:?}"))?;
    anyhow::ensure!(
        out.status.success(),
        "{command:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Parses `[start --> end] text` lines into `(start in ms, text)` pairs.
///
/// Both `whisper` and `whisper-cli` print this format. Other lines are ignored.
#[must_use]
pub fn segments(output: &str) -> Vec<(i64, String)> {
    output
        .lines()
        .filter_map(|line| {
            let (times, text) = line.trim().strip_prefix('[')?.split_once(']')?;
            let start = times.split_once("-->")?.0.trim();
            let seconds = start
                .split(':')
                .try_fold(0.0, |sum, part| part.parse::<f64>().ok().map(|v| sum * 60.0 + v))?;
            // A media time in ms is far below the i64 limit.
            #[allow(clippy::cast_possible_truncation)]
            let ms = (seconds * 1000.0).round() as i64;
            Some((ms, text.trim().to_owned()))
        })
        .filter(|(_, text)| !text.is_empty())
        .collect()
}

/// The path from the last `media/` part on, as the index stores it.
fn index_path(file: &Path) -> String {
    let text = file.to_string_lossy();
    text.rfind("media/")
        .map_or_else(|| text.to_string(), |at| text[at..].to_owned())
}

/// Prints the text and, when `DATABASE_URL` is set, saves it in `ops.media_text`.
///
/// # Errors
/// When the file cannot be read or the database write fails.
async fn store(file: &Path, source: &str, rows: &[(i64, String)]) -> Result<()> {
    for (t_ms, text) in rows {
        println!("{t_ms}\t{text}");
    }
    if std::env::var_os("DATABASE_URL").is_none() {
        println!("not saved: DATABASE_URL is not set");
        return Ok(());
    }
    let sha256 = hex::encode(Sha256::digest(std::fs::read(file)?));
    let pool = crate::db::connect().await?;
    crate::db::migrate(&pool).await?;
    for (t_ms, text) in rows {
        sqlx::query(
            "INSERT INTO ops.media_text (media_path, sha256, t_ms, source, text)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (media_path, sha256, t_ms, source) DO UPDATE SET text = EXCLUDED.text",
        )
        .bind(index_path(file))
        .bind(&sha256)
        .bind(t_ms)
        .bind(source)
        .bind(text)
        .execute(&pool)
        .await?;
    }
    println!("saved {} row(s) in ops.media_text", rows.len());
    Ok(())
}

/// Reads the text in an image or a video frame with `tesseract`.
///
/// # Errors
/// When `tesseract` is missing or fails.
async fn ocr(file: &Path) -> Result<()> {
    let tool = require(&["tesseract"])?;
    let text = run(Command::new(tool).arg(file).arg("stdout"))?;
    let text = text.trim();
    let rows: Vec<(i64, String)> = (!text.is_empty())
        .then(|| (0, text.to_owned()))
        .into_iter()
        .collect();
    store(file, "ocr", &rows).await
}

/// Transcribes the speech of a video with `whisper` or `whisper-cli`.
///
/// `whisper-cli` reads WAV only, so `ffmpeg` converts the audio first, and `WHISPER_MODEL`
/// names its model file.
///
/// # Errors
/// When a tool or the model is missing, or a tool fails.
async fn transcribe(file: &Path) -> Result<()> {
    let tool = require(&["whisper", "whisper-cli"])?;
    let work = std::env::temp_dir().join(format!("ca-ops-asr-{}", std::process::id()));
    std::fs::create_dir_all(&work)?;
    let output = if tool.ends_with("whisper") {
        run(Command::new(tool).arg(file).arg("--output_dir").arg(&work))
    } else {
        let model =
            std::env::var("WHISPER_MODEL").context("set WHISPER_MODEL to the model file for whisper-cli")?;
        let wav = work.join("audio.wav");
        run(Command::new(require(&["ffmpeg"])?)
            .args(["-y", "-i"])
            .arg(file)
            .args(["-ar", "16000", "-ac", "1"])
            .arg(&wav))
        .and_then(|_| run(Command::new(tool).args(["-m", &model, "-f"]).arg(&wav)))
    };
    std::fs::remove_dir_all(&work)?;
    store(file, "asr", &segments(&output?)).await
}

/// Returns the value after the option `name`.
///
/// # Errors
/// When the option or its value is missing.
fn flag<'a>(args: &'a [String], name: &str) -> Result<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|at| args.get(at + 1))
        .map(String::as_str)
        .with_context(|| format!("missing {name} <value>"))
}

/// Runs `media scan`: prints the changes and counts, and queues jobs with `--enqueue`.
///
/// # Errors
/// When the scan or the queue fails.
async fn scan_command(args: &[String]) -> Result<()> {
    let start = Instant::now();
    let scan = scan(
        Path::new(flag(args, "--media-dir")?),
        Path::new(flag(args, "--index")?),
    )?;
    let elapsed = start.elapsed();
    let (mut new, mut changed, mut unchanged) = (0_u32, 0_u32, 0_u32);
    for change in &scan.changes {
        match change {
            Change::New { path, .. } => {
                new += 1;
                println!("new      {path}");
            }
            Change::Changed { path, .. } => {
                changed += 1;
                println!("changed  {path}");
            }
            Change::Unchanged { .. } => unchanged += 1,
        }
    }
    println!(
        "scanned {} files, {} bytes, in {} ms",
        scan.changes.len(),
        scan.bytes,
        elapsed.as_millis()
    );
    println!("new {new}, changed {changed}, unchanged {unchanged}");
    if scan.indexed > 0 {
        // The index holds far fewer rows than 2^32.
        #[allow(clippy::cast_precision_loss)]
        let each = INDEX_BUILD_USD / scan.indexed as f64;
        println!(
            "vision cost avoided: ${:.4} ({unchanged} skipped x ${each:.6} per asset)",
            f64::from(unchanged) * each
        );
    }
    if args.iter().any(|a| a == "--enqueue") {
        let pool = crate::db::connect().await?;
        crate::db::migrate(&pool).await?;
        let queued = enqueue_changes(&pool, &scan.changes).await?;
        println!("queued {queued} job(s)");
    }
    Ok(())
}

/// Runs a `campaign-ops media` command.
///
/// Commands: `scan --media-dir <dir> --index <sqlite> [--enqueue]`, `ocr <image>`,
/// `transcribe <video>`.
///
/// # Errors
/// On an unknown command, or when the command fails.
pub async fn cli(args: Vec<String>) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("scan") => scan_command(&args).await,
        Some("ocr") => ocr(Path::new(args.get(1).context("usage: media ocr <image>")?)).await,
        Some("transcribe") => {
            transcribe(Path::new(args.get(1).context("usage: media transcribe <video>")?)).await
        }
        _ => anyhow::bail!("usage: campaign-ops media <scan|ocr|transcribe> [args...]"),
    }
}

//! The indexing loop: scan, plan, extract, describe and store.

use crate::plan::{FramePlan, plan_frames};
use crate::scan::{Asset, Kind, scan};
use crate::store::{AssetRow, FrameRow, Store};
use crate::vision::{Describer, FRAME_PROMPT, IMAGE_PROMPT};
use crate::{PROMPT_VERSION, Result, ffmpeg};
use std::collections::BTreeMap;
use std::path::Path;

/// Options for one indexing run.
#[derive(Debug, Clone)]
pub struct Options {
    /// Re-describe assets even when they are current.
    pub force: bool,
    /// Index only assets whose media path contains this text.
    pub only: Option<String>,
    /// Stop after this many assets that needed work.
    pub limit: Option<usize>,
    /// Index only this kind of asset.
    pub kind: Option<Kind>,
    /// Spacing of regular video frames in milliseconds.
    pub step_ms: u64,
    /// Widest frame sent to the model, in pixels.
    pub frame_width: u32,
    /// Widest still image sent to the model, in pixels.
    pub image_width: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            force: false,
            only: None,
            limit: None,
            kind: None,
            step_ms: 1_000,
            frame_width: 512,
            image_width: 1_024,
        }
    }
}

/// Totals of one run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    /// Assets found by the scan (after the `only` filter).
    pub assets: usize,
    /// Assets skipped because they were current.
    pub skipped: usize,
    /// Assets described in this run.
    pub indexed: usize,
    /// Model calls made in this run.
    pub calls: usize,
    /// Model calls that failed twice; the asset or frame stays unindexed for the next run.
    pub failed: usize,
}

/// Receives progress of a run; [`NoProgress`] ignores it.
pub trait Progress {
    /// Called once with the number of model calls the run needs.
    fn start(&self, total_calls: u64);
    /// Called after each finished model call, with the asset or frame it described.
    fn advance(&self, label: &str);
    /// Called once when the run ends without error.
    fn finish(&self);
}

/// A [`Progress`] that reports nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoProgress;

impl Progress for NoProgress {
    fn start(&self, _total_calls: u64) {}
    fn advance(&self, _label: &str) {}
    fn finish(&self) {}
}

/// Reads video segment bounds per media path from the dataset.
///
/// # Arguments
/// * `dataset_dir` - the dataset folder with the SQLite sources.
///
/// # Returns
/// Map from `ads.media_path` to its distinct `(start_ms, end_ms)` pairs.
///
/// # Errors
/// [`crate::MediaError::Sqlite`] when a source cannot be read.
pub fn segment_bounds(dataset_dir: &Path) -> Result<BTreeMap<String, Vec<(u64, u64)>>> {
    let conn = rusqlite::Connection::open_with_flags(
        ca_data::sqlite_path(dataset_dir, "video_segment_metrics"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    for t in ["delivery_report", "ads"] {
        let file = ca_data::sqlite_path(dataset_dir, t);
        conn.execute(&format!("ATTACH DATABASE ?1 AS {t}_db"), [file.to_string_lossy()])?;
    }
    let mut stmt = conn.prepare(
        "SELECT DISTINCT a.media_path, v.segment_start_ms, v.segment_end_ms
         FROM video_segment_metrics v
         JOIN delivery_report_db.delivery_report d ON d.delivery_id = v.delivery_id
         JOIN ads_db.ads a ON a.ad_id = d.ad_id
         WHERE a.media_path IS NOT NULL AND a.media_path <> ''
         ORDER BY 1, 2, 3",
    )?;
    let mut out: BTreeMap<String, Vec<(u64, u64)>> = BTreeMap::new();
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
    })?;
    for row in rows {
        let (path, start, end) = row?;
        out.entry(path)
            .or_default()
            .push((start.max(0) as u64, end.max(0) as u64));
    }
    Ok(out)
}

/// The brand folder of a media path such as `media/<brand>/file`.
fn brand_dir(media_path: &str) -> &str {
    media_path.split('/').nth(1).unwrap_or("")
}

/// Joins a frame's selection reasons with commas, for storage.
fn reasons_text(f: &FramePlan) -> String {
    f.reasons.iter().map(|r| r.as_str()).collect::<Vec<_>>().join(",")
}

/// Indexes every asset under `<dataset_dir>/media` into the store.
///
/// # Arguments
/// * `dataset_dir` - the dataset folder.
/// * `store` - the open media index.
/// * `describer` - the vision model.
/// * `opts` - run options.
/// * `progress` - receives the planned model calls and one tick per finished call.
///
/// # Returns
/// Run totals.
///
/// # Errors
/// The first scan, ffmpeg, model or SQLite failure. Finished frames stay stored, so a rerun resumes.
pub async fn build<D: Describer>(
    dataset_dir: &Path,
    store: &Store,
    describer: &D,
    opts: &Options,
    progress: &impl Progress,
) -> Result<Summary> {
    let model = describer.model().to_owned();
    store.put_meta("model", &model)?;
    store.put_meta("prompt_version", PROMPT_VERSION)?;
    store.put_meta("frame_step_ms", &opts.step_ms.to_string())?;
    store.put_meta("frame_width", &opts.frame_width.to_string())?;
    store.put_meta("image_width", &opts.image_width.to_string())?;
    let segments = segment_bounds(dataset_dir)?;
    let assets: Vec<Asset> = scan(dataset_dir)?
        .into_iter()
        .filter(|a| opts.only.as_deref().is_none_or(|o| a.media_path.contains(o)))
        .filter(|a| opts.kind.is_none_or(|k| a.kind == k))
        .collect();
    let mut sum = Summary {
        assets: assets.len(),
        ..Summary::default()
    };
    // Pre-pass: find the assets that need work and count the model calls they need.
    let mut pending: Vec<(&Asset, ffmpeg::Probe, Vec<FramePlan>)> = Vec::new();
    let mut total_calls = 0u64;
    for asset in &assets {
        if !opts.force && store.is_current(&asset.media_path, &asset.sha256, &model, PROMPT_VERSION)? {
            sum.skipped += 1;
            continue;
        }
        if opts.limit.is_some_and(|l| pending.len() >= l) {
            break;
        }
        let probe = ffmpeg::probe(&asset.file).await?;
        let frames = match asset.kind {
            Kind::Image => {
                total_calls += 1;
                Vec::new()
            }
            Kind::Video => {
                let bounds = segments.get(&asset.media_path).map(Vec::as_slice).unwrap_or(&[]);
                let frames = plan_frames(probe.duration_ms.unwrap_or(0), opts.step_ms, bounds);
                for f in &frames {
                    let stored = !opts.force
                        && store.has_frame(
                            &asset.media_path,
                            f.t_ms,
                            &asset.sha256,
                            &model,
                            PROMPT_VERSION,
                        )?;
                    total_calls += u64::from(!stored);
                }
                frames
            }
        };
        pending.push((asset, probe, frames));
    }
    progress.start(total_calls);
    for (asset, probe, frames) in pending {
        let mut row = AssetRow {
            media_path: &asset.media_path,
            brand_dir: brand_dir(&asset.media_path),
            kind: asset.kind.as_str(),
            sha256: &asset.sha256,
            bytes: asset.bytes,
            width: probe.width,
            height: probe.height,
            duration_ms: None,
            frame_count: 0,
            model: &model,
            prompt_version: PROMPT_VERSION,
            summary: None,
            facts_json: None,
            input_tokens: 0,
            output_tokens: 0,
        };
        let facts_text;
        let summary_text;
        match asset.kind {
            Kind::Image => {
                let jpeg = ffmpeg::frame_jpeg(&asset.file, None, opts.image_width).await?;
                let d = match describer.describe(&jpeg, IMAGE_PROMPT).await {
                    Ok(d) => d,
                    Err(e) => {
                        tracing::warn!(path = %asset.media_path, error = %e, "image skipped; rerun to retry");
                        sum.failed += 1;
                        progress.advance(&asset.media_path);
                        continue;
                    }
                };
                sum.calls += 1;
                progress.advance(&asset.media_path);
                facts_text = serde_json::to_string(&d.facts)?;
                summary_text = d.facts["summary"].as_str().map(str::to_owned);
                row.facts_json = Some(&facts_text);
                row.summary = summary_text.as_deref();
                row.input_tokens = d.input_tokens;
                row.output_tokens = d.output_tokens;
                tracing::debug!(path = %asset.media_path, "image indexed");
            }
            Kind::Video => {
                row.duration_ms = Some(probe.duration_ms.unwrap_or(0));
                if opts.force {
                    store.drop_stale_frames(&asset.media_path, "", "", "")?;
                } else {
                    store.drop_stale_frames(&asset.media_path, &asset.sha256, &model, PROMPT_VERSION)?;
                }
                for f in &frames {
                    if store.has_frame(&asset.media_path, f.t_ms, &asset.sha256, &model, PROMPT_VERSION)? {
                        continue;
                    }
                    let jpeg = ffmpeg::frame_jpeg(&asset.file, Some(f.t_ms), opts.frame_width).await?;
                    let d = match describer.describe(&jpeg, FRAME_PROMPT).await {
                        Ok(d) => d,
                        Err(e) => {
                            tracing::warn!(path = %asset.media_path, t_ms = f.t_ms, error = %e, "frame skipped; rerun to retry");
                            sum.failed += 1;
                            progress.advance(&asset.media_path);
                            continue;
                        }
                    };
                    sum.calls += 1;
                    progress.advance(&format!("{} @ {} ms", asset.media_path, f.t_ms));
                    let facts = serde_json::to_string(&d.facts)?;
                    let text = d
                        .facts
                        .get("on_screen_text")
                        .map(serde_json::to_string)
                        .transpose()?;
                    store.put_frame(&FrameRow {
                        media_path: &asset.media_path,
                        t_ms: f.t_ms,
                        reasons: &reasons_text(f),
                        sha256: &asset.sha256,
                        summary: d.facts["summary"].as_str(),
                        on_screen_text_json: text.as_deref(),
                        facts_json: &facts,
                        model: &model,
                        prompt_version: PROMPT_VERSION,
                        input_tokens: d.input_tokens,
                        output_tokens: d.output_tokens,
                    })?;
                }
                let (i, o) = store.frame_tokens(&asset.media_path)?;
                row.frame_count = frames.len();
                row.input_tokens = i;
                row.output_tokens = o;
                tracing::debug!(path = %asset.media_path, frames = frames.len(), "video indexed");
            }
        }
        store.put_asset(&row)?;
        sum.indexed += 1;
    }
    progress.finish();
    Ok(sum)
}

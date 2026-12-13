//! Probes media with ffprobe and extracts JPEG frames with ffmpeg.

use crate::{MediaError, Result};
use std::path::Path;
use tokio::process::Command;

/// Size and length of one media file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Length in milliseconds; `None` for still images.
    pub duration_ms: Option<u64>,
}

/// Reads the size and length of a media file.
///
/// # Arguments
/// * `file` - image or video path.
///
/// # Errors
/// [`MediaError::Ffmpeg`] when ffprobe fails or its output has no video stream.
pub async fn probe(file: &Path) -> Result<Probe> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,duration:format=duration",
        ])
        .args(["-of", "json"])
        .arg(file)
        .output()
        .await?;
    if !out.status.success() {
        return Err(MediaError::Ffmpeg(
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    let stream = &v["streams"][0];
    let dim = |k: &str| stream[k].as_u64().map(|n| n as u32);
    let (Some(width), Some(height)) = (dim("width"), dim("height")) else {
        return Err(MediaError::Ffmpeg(format!(
            "no video stream in {}",
            file.display()
        )));
    };
    let duration_ms = stream["duration"]
        .as_str()
        .or_else(|| v["format"]["duration"].as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|d| *d > 0.0)
        .map(|d| (d * 1000.0).round() as u64);
    Ok(Probe {
        width,
        height,
        duration_ms,
    })
}

/// Extracts one frame as JPEG bytes, scaled down to `max_width` pixels at most.
///
/// # Arguments
/// * `file` - image or video path.
/// * `t_ms` - timestamp for videos; `None` for still images.
/// * `max_width` - widest output in pixels; the aspect ratio stays.
///
/// # Errors
/// [`MediaError::Ffmpeg`] when ffmpeg fails or writes no bytes.
pub async fn frame_jpeg(file: &Path, t_ms: Option<u64>, max_width: u32) -> Result<Vec<u8>> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-v", "error", "-nostdin"]);
    if let Some(t) = t_ms {
        cmd.args(["-ss", &format!("{:.3}", t as f64 / 1000.0)]);
    }
    cmd.arg("-i").arg(file);
    cmd.args([
        "-frames:v",
        "1",
        "-vf",
        &format!("scale='min({max_width},iw)':-2,format=yuvj420p"),
    ]);
    cmd.args(["-f", "image2pipe", "-vcodec", "mjpeg", "-q:v", "3", "-"]);
    let out = cmd.output().await?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(MediaError::Ffmpeg(format!(
            "frame at {t_ms:?} ms of {}: {}",
            file.display(),
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    Ok(out.stdout)
}

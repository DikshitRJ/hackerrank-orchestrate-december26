//! Finds the media assets under `dataset/media` and hashes them.

use crate::Result;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Kind of media asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A still image (jpg, jpeg, png, webp).
    Image,
    /// A video (mp4, mov, webm).
    Video,
}

impl Kind {
    /// Returns the name stored in the index (`image` or `video`).
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Image => "image",
            Kind::Video => "video",
        }
    }

    /// Parses `image` or `video`.
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "image" => Some(Kind::Image),
            "video" => Some(Kind::Video),
            _ => None,
        }
    }

    /// The asset kind for a file extension, or `None` for other files.
    fn from_path(path: &Path) -> Option<Kind> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "jpg" | "jpeg" | "png" | "webp" => Some(Kind::Image),
            "mp4" | "mov" | "webm" => Some(Kind::Video),
            _ => None,
        }
    }
}

/// One media file.
#[derive(Debug, Clone)]
pub struct Asset {
    /// Path as `ads.media_path` stores it, for example `media/nike/x.jpg`.
    pub media_path: String,
    /// Absolute or dataset-relative path on disk.
    pub file: PathBuf,
    /// Image or video.
    pub kind: Kind,
    /// Lowercase hex SHA-256 of the file bytes.
    pub sha256: String,
    /// File size in bytes.
    pub bytes: u64,
}

/// Lists every image and video under `<dataset_dir>/media`, sorted by media path.
///
/// # Arguments
/// * `dataset_dir` - the dataset folder.
///
/// # Returns
/// The assets with their hashes. Other files are ignored.
///
/// # Errors
/// [`crate::MediaError::Io`] when a folder or file cannot be read.
pub fn scan(dataset_dir: &Path) -> Result<Vec<Asset>> {
    let mut files = Vec::new();
    walk(&dataset_dir.join("media"), &mut files)?;
    let mut assets = Vec::new();
    for file in files {
        let Some(kind) = Kind::from_path(&file) else {
            continue;
        };
        let rel = file.strip_prefix(dataset_dir).unwrap_or(&file);
        let media_path = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        let data = std::fs::read(&file)?;
        let sha256 = hex::encode(Sha256::digest(&data));
        assets.push(Asset {
            media_path,
            file,
            kind,
            sha256,
            bytes: data.len() as u64,
        });
    }
    assets.sort_by(|a, b| a.media_path.cmp(&b.media_path));
    Ok(assets)
}

/// Collects every file under a directory, recursively.
///
/// # Errors
/// When a directory cannot be read.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            walk(&path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

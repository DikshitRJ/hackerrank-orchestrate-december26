//! Builds a media index with a fake vision model and checks rows, resume and skip behaviour.

use ca_media::build::{NoProgress, Options, build};
use ca_media::scan::{Kind, scan};
use ca_media::store::Store;
use ca_media::vision::{Describer, Description};
use serde_json::json;
use std::cell::Cell;
use std::path::PathBuf;

fn dataset_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../dataset")
}

struct Fake {
    calls: Cell<usize>,
}

impl Describer for Fake {
    fn model(&self) -> &str {
        "fake-vision"
    }

    async fn describe(&self, jpeg: &[u8], _prompt: &str) -> ca_media::Result<Description> {
        assert!(jpeg.starts_with(&[0xFF, 0xD8]), "frame is not a JPEG");
        self.calls.set(self.calls.get() + 1);
        Ok(Description {
            facts: json!({"summary": "a test frame", "on_screen_text": [{"text": "Order", "position": "bottom center"}]}),
            input_tokens: 10,
            output_tokens: 5,
        })
    }
}

#[test]
fn scan_finds_every_image_and_video() -> ca_media::Result<()> {
    let assets = scan(&dataset_dir())?;
    let images = assets.iter().filter(|a| a.kind == Kind::Image).count();
    let videos = assets.iter().filter(|a| a.kind == Kind::Video).count();
    assert_eq!((images, videos), (60, 28));
    assert!(
        assets
            .iter()
            .all(|a| a.media_path.starts_with("media/") && a.sha256.len() == 64)
    );
    Ok(())
}

#[test]
fn every_video_has_segment_bounds() -> ca_media::Result<()> {
    let bounds = ca_media::build::segment_bounds(&dataset_dir())?;
    assert_eq!(bounds.len(), 28);
    Ok(())
}

#[tokio::test(flavor = "current_thread")]
async fn indexes_then_skips_unchanged_assets() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(&dir.path().join("media_index.sqlite"))?;
    let fake = Fake { calls: Cell::new(0) };
    let opts = Options {
        only: Some("calico-critters-cozy-cottage".into()),
        ..Options::default()
    };

    let first = build(&dataset_dir(), &store, &fake, &opts, &NoProgress).await?;
    assert_eq!((first.assets, first.indexed), (1, 1));
    let (assets, frames) = store.counts()?;
    assert_eq!(assets, 1);
    assert!(
        frames >= 15,
        "a 15 s video gives at least 15 frames, got {frames}"
    );
    assert_eq!(fake.calls.get() as u64, frames);

    let second = build(&dataset_dir(), &store, &fake, &opts, &NoProgress).await?;
    assert_eq!((second.skipped, second.calls), (1, 0));
    Ok(())
}

#[tokio::test(flavor = "current_thread")]
async fn indexes_only_images_when_asked() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(&dir.path().join("media_index.sqlite"))?;
    let fake = Fake { calls: Cell::new(0) };
    let opts = Options {
        only: Some("bring-your-phone".into()),
        kind: Some(Kind::Image),
        ..Options::default()
    };
    let sum = build(&dataset_dir(), &store, &fake, &opts, &NoProgress).await?;
    assert_eq!(
        (sum.assets, sum.indexed, sum.calls),
        (1, 1, 1),
        "the kind filter drops the video"
    );
    assert_eq!(store.counts()?, (1, 0));
    Ok(())
}

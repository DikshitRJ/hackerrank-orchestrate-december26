//! `build-media-index`: describes every image and video once and writes the SQLite media index.
//!
//! Run from the repository root. Unchanged assets are skipped; an interrupted run resumes.

use anyhow::Result;
use ca_media::build::{Options, Progress, build};
use ca_media::scan::Kind;
use ca_media::store::Store;
use ca_media::vision::OpenAiVision;
use clap::Parser;
use indicatif::{ProgressBar, ProgressStyle};
use std::io::IsTerminal;
use std::path::PathBuf;

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(version, about = "Build the SQLite media index with a vision model")]
struct Args {
    /// Media index file.
    #[arg(long, default_value = ca_media::DEFAULT_INDEX_PATH)]
    db: PathBuf,
    /// Re-describe assets that are already current.
    #[arg(long)]
    force: bool,
    /// Index only assets whose media path contains this text.
    #[arg(long)]
    only: Option<String>,
    /// Stop after this many assets that needed work.
    #[arg(long)]
    limit: Option<usize>,
    /// Index only `image` or `video` assets.
    #[arg(long, value_parser = parse_kind)]
    kind: Option<Kind>,
    /// Let the model think before it answers (better text reading, about twice the time).
    #[arg(long)]
    think: bool,
    /// Spacing of regular video frames in milliseconds.
    #[arg(long, default_value_t = 1_000)]
    step_ms: u64,
}

/// Progress bar: calls done, total, percent, elapsed time, ETA and the current asset.
///
/// On a terminal it redraws one bar. Through a pipe (for example `tf task`, which tees to a log)
/// indicatif draws nothing, so it prints one text bar line per call instead.
struct Bar {
    bar: ProgressBar,
    plain: bool,
}

impl Bar {
    /// Formats one plain progress line for logs that are not a terminal.
    fn line(&self, label: &str) -> String {
        let done = self.bar.position();
        let total = self.bar.length().unwrap_or(0).max(1);
        let width = 30u64;
        let filled = (done * width / total) as usize;
        let mins = |d: std::time::Duration| format!("{}m{:02}s", d.as_secs() / 60, d.as_secs() % 60);
        format!(
            "[{}{}] {done}/{total} calls {}% | {} elapsed, ETA {} | {label}",
            "#".repeat(filled),
            "-".repeat(width as usize - filled),
            done * 100 / total,
            mins(self.bar.elapsed()),
            mins(self.bar.eta()),
        )
    }
}

impl Progress for Bar {
    fn start(&self, total_calls: u64) {
        self.bar.set_length(total_calls);
        self.bar.reset_eta();
        if self.plain {
            eprintln!("{total_calls} model calls to make");
        }
    }

    fn advance(&self, label: &str) {
        self.bar.set_message(label.to_owned());
        self.bar.inc(1);
        if self.plain {
            eprintln!("{}", self.line(label));
        }
    }

    fn finish(&self) {
        self.bar.finish_with_message("done");
    }
}

/// Parses the `--kind` flag.
///
/// # Errors
/// For a value other than image or video.
fn parse_kind(s: &str) -> Result<Kind, String> {
    Kind::parse(s).ok_or_else(|| format!("expected image or video, got {s}"))
}

/// Describes every media asset that is new or changed, and stores it in the media index.
///
/// # Errors
/// On bad flags or config, or a store failure.
#[tokio::main]
async fn main() -> Result<()> {
    ca_core::init_tracing();
    let args = Args::parse();
    let cfg = ca_core::Config::from_env()?;
    tracing::info!(model = %cfg.media.model, db = %args.db.display(), "build-media-index");
    let store = Store::open(&args.db)?;
    let vision = OpenAiVision::new(cfg.media.clone())?.with_thinking(args.think);
    let opts = Options {
        force: args.force,
        only: args.only,
        limit: args.limit,
        kind: args.kind,
        step_ms: args.step_ms,
        ..Options::default()
    };
    let bar = ProgressBar::new(0);
    bar.set_style(
        ProgressStyle::with_template(
            "{bar:40.cyan/blue} {pos}/{len} calls {percent}% | {elapsed_precise} elapsed, ETA {eta_precise}\n{wide_msg}",
        )?
        .progress_chars("█▉▊▋▌▍▎▏ "),
    );
    let sum = build(
        &cfg.dataset_dir,
        &store,
        &vision,
        &opts,
        &Bar {
            bar,
            plain: !std::io::stderr().is_terminal(),
        },
    )
    .await?;
    let (assets, frames) = store.counts()?;
    tracing::info!(?sum, assets, frames, "done");
    println!(
        "assets {assets}, frames {frames}, model calls this run {}, failed {} (rerun to retry)",
        sum.calls, sum.failed
    );
    Ok(())
}

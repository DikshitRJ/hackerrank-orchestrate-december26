//! `campaign-ops`: production operations around the campaign agent.
//!
//! Usage: `campaign-ops <guard|queue|flags|monitor|bandit|media|migrate> [args...]`.
//! Each group's commands are in its module's `cli`.
//!
//! Imports: `ca_ops`. Functions: `main`.

use anyhow::Result;

/// Dispatches to a command group.
#[tokio::main]
async fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        anyhow::bail!("usage: campaign-ops <guard|queue|flags|monitor|bandit|media|migrate> [args...]");
    }
    let group = args.remove(0);
    match group.as_str() {
        "guard" => ca_ops::guard::cli(args).await,
        "queue" => ca_ops::queue::cli(args).await,
        "flags" => ca_ops::flags::cli(args).await,
        "monitor" => ca_ops::monitor::cli(args).await,
        "bandit" => ca_ops::bandit::cli(args).await,
        "media" => ca_ops::media::cli(args).await,
        "migrate" => ca_ops::db::migrate(&ca_ops::db::connect().await?).await,
        other => anyhow::bail!("unknown group {other}"),
    }
}

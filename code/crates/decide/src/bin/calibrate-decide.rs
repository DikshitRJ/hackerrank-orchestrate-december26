//! Prints the calibration report of the decision model.
//!
//! Usage: `calibrate-decide [items.json] [target]`, from the repository root.
//!
//! Imports: `ca_core` (configuration), `ca_decide` (client, calibration), `anyhow`.
//! Exports: none. Functions: `main`.

use anyhow::Context;
use ca_core::Config;
use ca_decide::{DecisionClient, Item, calibrate};

/// Runs the bundled or given items and prints the report.
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    ca_core::init_tracing();
    let mut args = std::env::args().skip(1);
    let items = match args.next() {
        Some(path) => std::fs::read_to_string(&path).with_context(|| format!("read {path}"))?,
        None => include_str!("../../calibration/items.json").to_owned(),
    };
    let target = args
        .next()
        .map_or(Ok(0.9), |t| t.parse::<f64>())
        .context("target")?;
    let items: Vec<Item> = serde_json::from_str(&items).context("parse items")?;
    let config = Config::from_env()?;
    let client = DecisionClient::new(&config.decision, config.mode)?;
    print!("{}", calibrate(&client, &items, target).await?);
    Ok(())
}

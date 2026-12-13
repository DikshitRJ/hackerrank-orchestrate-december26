//! Shared building blocks for every campaign agent crate.
//!
//! Holds the run configuration read from the environment, the common error type,
//! and the numeric helpers that keep output values identical to the reference plans.
//!
//! Exports:
//! - [`config`]: [`config::Config`] and its sub-configs for data, models and runs.
//! - [`error`]: [`error::Error`] and the [`error::Result`] alias.
//! - [`num`]: [`num::round2`] and percentage helpers.
//! - [`init_tracing`]: log setup shared by the binaries.

pub mod config;
pub mod error;
pub mod num;

pub use config::Config;
pub use error::{Error, Result};

/// Sets up `tracing` logs on stderr, filtered by `RUST_LOG` (default `info`).
///
/// Safe to call more than once; later calls do nothing.
pub fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
}

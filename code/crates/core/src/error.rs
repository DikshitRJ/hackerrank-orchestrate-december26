//! Common error type for library crates.
//!
//! Binaries wrap it with `anyhow`; libraries return [`Result`] so callers can match on the kind.

use thiserror::Error as ThisError;

/// Errors shared by the campaign agent crates.
#[derive(Debug, ThisError)]
pub enum Error {
    /// A required environment variable is missing or empty.
    #[error("missing required environment variable {0}")]
    MissingEnv(&'static str),
    /// An environment variable is set but cannot be parsed.
    #[error("invalid value for {name}: {reason}")]
    InvalidEnv {
        /// Variable name.
        name: &'static str,
        /// Why the value was rejected.
        reason: String,
    },
    /// A feature is planned but not built yet; names the tracking issue.
    #[error("not implemented yet: {0}")]
    NotImplemented(&'static str),
    /// Any other failure with a message.
    #[error("{0}")]
    Other(String),
}

/// Result alias using [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

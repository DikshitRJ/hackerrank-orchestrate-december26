//! Numeric helpers that match the reference plans.
//!
//! The samples round values the way Python's `round(x, 2)` does: on the exact binary value,
//! with exact ties going to the even digit (5.125 becomes 5.12). Rust's `{:.2}` formatting
//! rounds the same way, so [`round2`] formats and parses.

/// Rounds to two decimals with half-even ties on the exact binary value.
///
/// # Arguments
/// * `x` - value to round.
///
/// # Returns
/// The rounded value; `-0.0` is returned as `0.0`.
pub fn round2(x: f64) -> f64 {
    let r: f64 = format!("{x:.2}").parse().unwrap_or(x);
    if r == 0.0 { 0.0 } else { r }
}

/// Rounds an optional value to two decimals.
///
/// # Arguments
/// * `x` - value to round, or `None` for a pending or unavailable metric.
///
/// # Returns
/// `None` when `x` is `None`, otherwise [`round2`] of it.
pub fn round2_opt(x: Option<f64>) -> Option<f64> {
    x.map(round2)
}

/// Computes `100 * numerator / denominator`.
///
/// # Arguments
/// * `numerator` - count of events.
/// * `denominator` - count of trials.
///
/// # Returns
/// `None` when the denominator is zero.
pub fn percent(numerator: f64, denominator: f64) -> Option<f64> {
    if denominator == 0.0 {
        None
    } else {
        Some(100.0 * numerator / denominator)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ties_go_to_even_like_python() {
        assert_eq!(round2(5.125), 5.12);
        assert_eq!(round2(3.125), 3.12);
        assert_eq!(round2(4.625), 4.62);
        assert_eq!(round2(0.375), 0.38);
    }

    #[test]
    fn non_ties_round_on_binary_value() {
        assert_eq!(round2(2.675), 2.67);
        assert_eq!(round2(1.005), 1.0);
        assert_eq!(round2(94.11764705882354), 94.12);
        assert_eq!(round2(-0.001), 0.0);
    }

    #[test]
    fn percent_handles_zero_denominator() {
        assert_eq!(percent(1.0, 0.0), None);
        assert_eq!(percent(3.0, 25.0), Some(12.0));
    }
}

//! Checks on model-written text: every number and record ID must come from the fact pack.

use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;

static NUM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d[\d,]*(?:\.\d+)?").unwrap_or_else(|_| unreachable!()));
static ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:ad|scope|delivery|outcome-report|secondary-report|ab-test|arm|ad-limit|video-segment|case|campaign|segment)_\d+\b")
        .unwrap_or_else(|_| unreachable!())
});
static CLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{1,2}:\d{2}(?:\.\d+)?\b").unwrap_or_else(|_| unreachable!()));
static ISO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{4}-\d{2}-\d{2}\b").unwrap_or_else(|_| unreachable!()));

/// Numbers and IDs the writer may use.
#[derive(Debug, Clone, Default)]
pub struct Allowed {
    numbers: BTreeSet<String>,
    ids: BTreeSet<String>,
}

/// Normalizes a number to two decimals without thousands separators, so "1,234.5" and "1234.50" compare equal.
fn canon(s: &str) -> Option<String> {
    let v: f64 = s.replace(',', "").parse().ok()?;
    Some(format!("{:.2}", v))
}

impl Allowed {
    /// Collects every number and ID in the fact pack text.
    pub fn from_text(pack: &str) -> Self {
        let mut a = Self::default();
        // A fact dated 2026-01-22 may be written "Jan 22, 2026": allow its year, month and day.
        for d in ISO.find_iter(pack) {
            for part in d.as_str().split('-') {
                if let Some(c) = canon(part) {
                    a.numbers.insert(c);
                }
            }
        }
        let no_dates = ISO.replace_all(pack, "");
        for m in NUM.find_iter(&no_dates) {
            if let Some(c) = canon(m.as_str()) {
                a.numbers.insert(c);
            }
        }
        for m in ID.find_iter(pack) {
            a.ids.insert(m.as_str().to_owned());
        }
        for i in 0..=12 {
            a.numbers.insert(format!("{i}.00"));
        }
        for p in [24, 30, 48, 50, 60, 72, 100] {
            a.numbers.insert(format!("{p}.00"));
        }
        a
    }

    /// Adds derived numbers (differences, ratios) the writer may also state.
    pub fn add(&mut self, v: f64) {
        self.numbers.insert(format!("{:.2}", (v * 100.0).round() / 100.0));
    }

    /// Returns the problems in one text: unknown numbers and unknown IDs.
    pub fn check(&self, field: &str, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for m in ID.find_iter(text) {
            if !self.ids.contains(m.as_str()) {
                out.push(format!("{field}: unknown record {}", m.as_str()));
            }
        }
        let stripped = ISO.replace_all(text, "");
        let stripped = CLOCK.replace_all(&stripped, "");
        let stripped = ID.replace_all(&stripped, "");
        for m in NUM.find_iter(&stripped) {
            if let Some(c) = canon(m.as_str())
                && !self.numbers.contains(&c)
            {
                out.push(format!("{field}: number {} is not in the facts", m.as_str()));
            }
        }
        out
    }

    /// Tells whether an ID is known.
    pub fn knows(&self, id: &str) -> bool {
        self.ids.contains(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_parts_of_a_fact_date() {
        let a = Allowed::from_text(r#"{"decision_deadline": "2026-01-22"}"#);
        assert!(a.check("rationale", "Book by Jan 22, 2026.").is_empty());
        assert!(!a.check("rationale", "Book by Jan 23.").is_empty());
    }

    #[test]
    fn rejects_invented_numbers_and_ids() {
        let a = Allowed::from_text(
            r#"{"spend_usd": 36.0, "outcomes": 18, "ad": "ad_102", "date": "2026-07-12"}"#,
        );
        assert!(
            a.check("t", "ad_102 had 18 outcomes on $36 by 2026-07-12 at 00:03.")
                .is_empty()
        );
        assert_eq!(a.check("t", "ad_999 had 19 outcomes.").len(), 2);
    }
}

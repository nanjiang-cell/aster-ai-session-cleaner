//! Time helpers. All timestamps stored in the database are UTC ISO-8601
//! strings (e.g. `2026-12-26T08:30:00Z`).

use chrono::{DateTime, SecondsFormat, Utc};

/// Returns the current UTC time as an ISO-8601 string with second precision.
pub fn now_iso8601() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Formats a UTC timestamp as ISO-8601.
pub fn format_iso8601(timestamp: DateTime<Utc>) -> String {
    timestamp.to_rfc3339_opts(SecondsFormat::Secs, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_is_utc_iso8601() {
        let value = now_iso8601();
        assert!(value.ends_with('Z'), "expected UTC designator: {value}");
        assert!(DateTime::parse_from_rfc3339(&value).is_ok());
    }
}

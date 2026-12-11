// Timestamp helpers, built on `jiff`.
//
// Rows store timestamps as "YYYY-MM-DD HH:MM:SS" in UTC (the same format the
// web API and SQLite's `datetime('now')` use), which sorts lexically in time
// order. Everything that reads or writes that format goes through here.

use jiff::{SignedDuration, Timestamp, ZonedDateTime};

/// The stored timestamp format (UTC).
pub const DB_TIMESTAMP_FMT: &str = "%Y-%m-%d %H:%M:%S";

/// Format an instant in the stored format, in UTC.
pub fn format_utc(ts: Timestamp) -> String {
    ts.strftime(DB_TIMESTAMP_FMT).to_string()
}

/// The current time in the stored format (UTC).
pub fn now_utc() -> String {
    format_utc(Timestamp::now())
}

/// `days` days before `from`, in the stored format. Saturates at the earliest
/// representable instant instead of failing.
pub fn days_before_utc(from: Timestamp, days: i64) -> String {
    let span = SignedDuration::try_from_hours(days.saturating_mul(24)).unwrap_or(SignedDuration::MAX);
    format_utc(from.checked_sub(span).unwrap_or(Timestamp::MIN))
}

/// Whether `s` is exactly a valid stored-format timestamp.
pub fn is_db_timestamp(s: &str) -> bool {
    jiff::civil::DateTime::strptime(DB_TIMESTAMP_FMT, s).is_ok()
}

/// A filesystem-friendly local timestamp, e.g. `20260809-181245`, for backup
/// file names. Sorts lexically in chronological order.
pub fn local_compact_now() -> String {
    ZonedDateTime::now().strftime("%Y%m%d-%H%M%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_in_utc() {
        let ts = Timestamp::from_second(86_400 + 3_661).unwrap();
        assert_eq!(format_utc(ts), "1970-01-02 01:01:01");
    }

    #[test]
    fn now_is_a_valid_stored_timestamp() {
        assert!(is_db_timestamp(&now_utc()));
    }

    #[test]
    fn days_before_subtracts_whole_days() {
        let ts = Timestamp::from_second(40 * 86_400).unwrap();
        assert_eq!(days_before_utc(ts, 39), "1970-01-02 00:00:00");
        assert_eq!(days_before_utc(ts, i64::MAX), format_utc(Timestamp::MIN));
    }

    #[test]
    fn parses_only_exact_stored_format() {
        assert!(is_db_timestamp("2026-12-11 09:30:00"));
        for bad in [
            "",
            "2026-12-11",
            "2026-12-11T09:30:00",
            "2026-12-11 09:30:00Z",
            "2026-12-11 09:30:00 ",
            "2026-13-01 00:00:00",
            "2026-02-30 00:00:00",
            "2026-12-11 24:00:00",
            "not a date",
        ] {
            assert!(!is_db_timestamp(bad), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn local_compact_has_expected_shape() {
        let s = local_compact_now();
        assert_eq!(s.len(), 15, "{s}");
        assert_eq!(&s[8..9], "-");
        assert!(s.chars().filter(|c| *c != '-').all(|c| c.is_ascii_digit()));
    }
}

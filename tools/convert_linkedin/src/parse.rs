//! Parsing helpers for LinkedIn export cells: dates and integers.

/// Parses a LinkedIn date cell into a `(year, month)` pair.
///
/// Accepts the formats seen in real exports: Unix timestamps (10 or 13
/// digits), ISO-like dates (`2024-01-15`, with an optional time and a trailing
/// timezone), `DD/MM/YYYY`, `MM/DD/YYYY`, and month-name formats
/// (`Jan 5, 2024`, `January 5, 2024`, `5 Jan 2024`, `5 January 2024`).
pub fn parse_date(raw: &str) -> Option<(i32, u32)> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }

    if let Some(secs) = unix_timestamp(text) {
        return from_unix(secs);
    }

    let cleaned = strip_timezone(text);
    parse_iso(cleaned)
        .or_else(|| parse_slash(cleaned))
        .or_else(|| parse_month_names(cleaned))
}

/// Parses an integer tolerant of spaces, thousands separators and empty cells
/// (e.g. `"1 234"`, `"1,234.5"`, `"1234"`, `""`). Returns 0 on anything it
/// cannot interpret, mirroring the tolerant conversion of the export cells.
pub fn parse_int(raw: &str) -> i64 {
    // Keep only digits, the decimal point and a sign; this drops spaces,
    // non-breaking spaces, commas, letters and other decorations.
    let text: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    if text.is_empty() || text == "-" || text == "." {
        return 0;
    }
    text.parse::<f64>()
        .ok()
        .map_or(0, |f| f.round_ties_even() as i64)
}

/// Converts days since the Unix epoch into a `(year, month, day)` civil date
/// (Howard Hinnant's `civil_from_days` algorithm).
pub fn civil_from_days(days_since_epoch: i64) -> (i32, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (year + i64::from(month <= 2)) as i32;
    (year, month, day)
}

/// Recognizes a bare Unix timestamp (10 digits = seconds, 13 = milliseconds).
fn unix_timestamp(text: &str) -> Option<i64> {
    let all_digits = text.bytes().all(|b| b.is_ascii_digit());
    match (text.len(), all_digits) {
        (10, true) => text.parse().ok(),
        (13, true) => text.parse::<i64>().ok().map(|ms| ms / 1000),
        _ => None,
    }
}

/// `(year, month)` for a Unix timestamp in seconds.
fn from_unix(secs: i64) -> Option<(i32, u32)> {
    let (year, month, _) = civil_from_days(secs.div_euclid(86_400));
    Some((year, month))
}

/// Strips a trailing timezone marker (` UTC`, ` GMT`, ` +HH:MM`, ` +HHMM`).
fn strip_timezone(text: &str) -> &str {
    let trimmed = text.trim_end();
    for marker in ["UTC", "GMT"] {
        if let Some(rest) = trimmed.strip_suffix(marker) {
            return rest.trim_end();
        }
    }
    if let Some(pos) = trimmed.rfind(' ') {
        let token = &trimmed[pos + 1..];
        if is_utc_offset(token) {
            return trimmed[..pos].trim_end();
        }
    }
    trimmed
}

/// `+HH:MM`, `-HHMM`, … (4 digits with an optional colon after the sign).
fn is_utc_offset(token: &str) -> bool {
    let Some(rest) = token.strip_prefix(['+', '-']) else {
        return false;
    };
    let digits: String = rest.chars().filter(|&c| c != ':').collect();
    digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit())
}

/// `YYYY-MM-DD` with an optional ` HH:MM[:SS]` or `THH:MM[:SS]` suffix.
fn parse_iso(text: &str) -> Option<(i32, u32)> {
    let date_part = text.split([' ', 'T']).next()?;
    let mut parts = date_part.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((year, month))
}

/// `DD/MM/YYYY` first, then `MM/DD/YYYY` (the same order as the export
/// formats: day-first wins when both readings are plausible).
fn parse_slash(text: &str) -> Option<(i32, u32)> {
    let mut parts = text.split('/');
    let a: u32 = parts.next()?.trim().parse().ok()?;
    let b: u32 = parts.next()?.trim().parse().ok()?;
    let year: i32 = parts.next()?.trim().parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    if (1..=12).contains(&b) && (1..=31).contains(&a) {
        return Some((year, b));
    }
    if (1..=12).contains(&a) && (1..=31).contains(&b) {
        return Some((year, a));
    }
    None
}

/// Month-name formats: `Jan 5, 2024`, `January 5, 2024`, `5 Jan 2024`,
/// `5 January 2024` (comma optional).
fn parse_month_names(text: &str) -> Option<(i32, u32)> {
    let tokens: Vec<&str> = text.split([' ', ',']).filter(|t| !t.is_empty()).collect();
    if tokens.len() != 3 {
        return None;
    }
    let (month_token, day_token, year_token) = if month_from_name(tokens[0]).is_some() {
        (tokens[0], tokens[1], tokens[2])
    } else if month_from_name(tokens[1]).is_some() {
        (tokens[1], tokens[0], tokens[2])
    } else {
        return None;
    };
    let month = month_from_name(month_token)?;
    let day = day_token.parse::<u32>().ok()?;
    let year: i32 = year_token.parse().ok()?;
    if !(1..=31).contains(&day) {
        return None;
    }
    Some((year, month))
}

/// Case-insensitive English month names (abbreviated and full).
const MONTH_NAMES: &[(&str, u32)] = &[
    ("jan", 1),
    ("january", 1),
    ("feb", 2),
    ("february", 2),
    ("mar", 3),
    ("march", 3),
    ("apr", 4),
    ("april", 4),
    ("may", 5),
    ("jun", 6),
    ("june", 6),
    ("jul", 7),
    ("july", 7),
    ("aug", 8),
    ("august", 8),
    ("sep", 9),
    ("september", 9),
    ("oct", 10),
    ("october", 10),
    ("nov", 11),
    ("november", 11),
    ("dec", 12),
    ("december", 12),
];

/// Case-insensitive month name → month number.
fn month_from_name(token: &str) -> Option<u32> {
    let lower = token.to_lowercase();
    MONTH_NAMES
        .iter()
        .find(|(name, _)| *name == lower)
        .map(|(_, month)| *month)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_iso_dates() {
        assert_eq!(parse_date("2024-01-15"), Some((2024, 1)));
        assert_eq!(parse_date("2024-01-15 10:30:00"), Some((2024, 1)));
        assert_eq!(parse_date("2024-01-15T10:30"), Some((2024, 1)));
        assert_eq!(parse_date(" 2024-12-01 "), Some((2024, 12)));
    }

    #[test]
    fn parses_iso_dates_with_timezone() {
        assert_eq!(parse_date("2024-01-15 10:30:00 UTC"), Some((2024, 1)));
        assert_eq!(parse_date("2024-01-15T10:30:00+01:00"), Some((2024, 1)));
        assert_eq!(parse_date("2024-01-15 10:30:00 GMT"), Some((2024, 1)));
    }

    #[test]
    fn parses_unix_timestamps() {
        assert_eq!(parse_date("0000086400"), Some((1970, 1))); // 1970-01-02
        assert_eq!(parse_date("1705276800"), Some((2024, 1)));
        assert_eq!(parse_date("1705276800000"), Some((2024, 1)));
        // 13 digits is milliseconds; a 12-digit run is not a timestamp.
        assert_eq!(parse_date("170527680000"), None);
    }

    #[test]
    fn parses_slash_dates() {
        assert_eq!(parse_date("15/03/2024"), Some((2024, 3)));
        assert_eq!(parse_date("03/15/2024"), Some((2024, 3)));
        // Ambiguous: day-first wins, as before the Rust port.
        assert_eq!(parse_date("05/06/2024"), Some((2024, 6)));
        assert_eq!(parse_date("2024/03/15"), None);
    }

    #[test]
    fn parses_month_name_dates() {
        assert_eq!(parse_date("Jan 5, 2024"), Some((2024, 1)));
        assert_eq!(parse_date("January 15, 2024"), Some((2024, 1)));
        assert_eq!(parse_date("15 Jan 2024"), Some((2024, 1)));
        assert_eq!(parse_date("5 March 2024"), Some((2024, 3)));
    }

    #[test]
    fn rejects_invalid_dates() {
        assert_eq!(parse_date(""), None);
        assert_eq!(parse_date("not a date"), None);
        assert_eq!(parse_date("2024-13-01"), None);
        assert_eq!(parse_date("2024-02-30 10:00"), Some((2024, 2))); // month-level precision is enough
    }

    #[test]
    fn parses_tolerant_integers() {
        assert_eq!(parse_int("1 234"), 1234);
        assert_eq!(parse_int("1,234.5"), 1234);
        assert_eq!(parse_int("1\u{00a0}234"), 1234);
        assert_eq!(parse_int(" 42 "), 42);
        assert_eq!(parse_int("12.9"), 13);
        assert_eq!(parse_int(""), 0);
        assert_eq!(parse_int("-"), 0);
        assert_eq!(parse_int("abc"), 0);
        assert_eq!(parse_int("-5"), -5);
    }
}

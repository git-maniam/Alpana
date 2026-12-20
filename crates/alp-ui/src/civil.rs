//! Calendar arithmetic for the inspector's date picker (proleptic Gregorian, no time zones).

/// Days since 1970-01-01 of a civil date.
pub(crate) fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = i64::from((m + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date `(year, month, day)` of a day count since 1970-01-01.
pub(crate) fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// Days in a month.
pub(crate) fn month_len(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

/// Weekday of a civil date, Monday = 0.
pub(crate) fn weekday_mon0(y: i64, m: u32, d: u32) -> u32 {
    // 1970-01-01 was a Thursday (3 with Monday = 0).
    (days_from_civil(y, m, d) + 3).rem_euclid(7) as u32
}

/// Parse a strict `YYYY-MM-DD`.
pub(crate) fn parse_iso(s: &str) -> Option<(i64, u32, u32)> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y: i64 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    let d: u32 = s[8..10].parse().ok()?;
    ((1..=12).contains(&m) && d >= 1 && d <= month_len(y, m)).then_some((y, m, d))
}

/// `YYYY-MM-DD`.
pub(crate) fn iso(y: i64, m: u32, d: u32) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

/// Today in UTC.
pub(crate) fn today() -> (i64, u32, u32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    civil_from_days(secs.div_euclid(86_400))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_round_trips_and_weekdays() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(days_from_civil(2030, 6, 15)), (2030, 6, 15));
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(weekday_mon0(2024, 1, 1), 0); // a Monday
        assert_eq!(weekday_mon0(2014, 1, 5), 6); // a Sunday
        assert_eq!(month_len(2024, 2), 29);
        assert_eq!(month_len(1900, 2), 28);
    }

    #[test]
    fn iso_parsing_is_strict() {
        assert_eq!(parse_iso("2014-01-05"), Some((2014, 1, 5)));
        assert_eq!(parse_iso("2014-1-5"), None);
        assert_eq!(parse_iso("2014-02-30"), None);
        assert_eq!(parse_iso("2014-13-01"), None);
        assert_eq!(iso(2014, 1, 5), "2014-01-05");
    }
}

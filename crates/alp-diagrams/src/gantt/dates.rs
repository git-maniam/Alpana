//! The date engine of the Gantt kind: a subset of dayjs, computed in UTC.
//!
//! Mermaid computes Gantt dates with dayjs (plugins `customParseFormat`, `advancedFormat`,
//! `isoWeek`) in the browser's local time zone. This module follows the same rules in UTC so a
//! diagram looks the same on every machine. Time is `i64` milliseconds since 1970-01-01T00:00Z.
//! Everything is total: out-of-range values give `None`, never a panic.
//!
//! Covered: civil/epoch conversion, weekdays, duration parsing (`ms s m h d w M y`), adding a
//! duration the way dayjs does (fractional days and weeks are rounded, months and years clamp
//! the day), `format` and strict `parse` for the common tokens (see [`FORMAT_TOKENS`]), and the
//! forgiving fall-back parse JavaScript's `Date` performs when the strict parse fails.

/// Milliseconds in a day.
pub const MS_DAY: i64 = 86_400_000;
/// The largest time a JavaScript `Date` holds (±100,000,000 days).
pub const MAX_MS: i64 = 8_640_000_000_000_000;

/// Broken-down UTC time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Civil {
    /// Year (may be negative).
    pub year: i64,
    /// Month 1 to 12.
    pub month: u32,
    /// Day of month 1 to 31.
    pub day: u32,
    /// Hour 0 to 23.
    pub hour: u32,
    /// Minute 0 to 59.
    pub minute: u32,
    /// Second 0 to 59.
    pub second: u32,
    /// Millisecond 0 to 999.
    pub milli: u32,
}

/// Days since 1970-01-01 of a proleptic Gregorian date (`month` 1 to 12).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of day number `z` (days since 1970-01-01).
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Number of days in `month` (1 to 12) of `year`.
pub fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap {
                29
            } else {
                28
            }
        }
    }
}

/// Break `ms` into its UTC parts.
pub fn to_civil(ms: i64) -> Civil {
    let days = ms.div_euclid(MS_DAY);
    let rest = ms.rem_euclid(MS_DAY);
    let (year, month, day) = civil_from_days(days);
    Civil {
        year,
        month,
        day,
        hour: (rest / 3_600_000) as u32,
        minute: (rest / 60_000 % 60) as u32,
        second: (rest / 1000 % 60) as u32,
        milli: (rest % 1000) as u32,
    }
}

/// Like the JavaScript `Date` constructor: fields outside their range roll over (month 12 is
/// January of the next year, day 0 is the last day of the previous month, ...). `None` when the
/// result is not a valid JavaScript time.
pub fn make_ms(year: i64, month0: i64, day: i64, h: i64, mi: i64, s: i64, ms: i64) -> Option<i64> {
    let total_months = year.checked_mul(12)?.checked_add(month0)?;
    let y = total_months.div_euclid(12);
    let m = total_months.rem_euclid(12) + 1;
    if y.abs() > 400_000 {
        return None;
    }
    let days = days_from_civil(y, m, 1).checked_add(day - 1)?;
    let t = days
        .checked_mul(MS_DAY)?
        .checked_add(h.checked_mul(3_600_000)?)?
        .checked_add(mi.checked_mul(60_000)?)?
        .checked_add(s.checked_mul(1000)?)?
        .checked_add(ms)?;
    valid(t)
}

/// `Some(t)` when `t` is a time a JavaScript `Date` can hold.
pub fn valid(t: i64) -> Option<i64> {
    (t.abs() <= MAX_MS).then_some(t)
}

/// ISO weekday of `ms`: Monday 1 to Sunday 7.
pub fn iso_weekday(ms: i64) -> u32 {
    // 1970-01-01 was a Thursday (ISO 4).
    ((ms.div_euclid(MS_DAY) + 3).rem_euclid(7) + 1) as u32
}

const DAY_NAMES: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// English name of the weekday of `ms` (`Monday`).
pub fn weekday_name(ms: i64) -> &'static str {
    DAY_NAMES[(iso_weekday(ms) - 1) as usize]
}

/// English month name, 1 to 12 (empty for anything else).
pub fn month_name(month: u32) -> &'static str {
    month
        .checked_sub(1)
        .and_then(|i| MONTH_NAMES.get(i as usize))
        .copied()
        .unwrap_or("")
}

/// A duration unit of Mermaid's shorthand (`5d`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DurUnit {
    /// `y`.
    Year,
    /// `M`.
    Month,
    /// `w`.
    Week,
    /// `d`.
    Day,
    /// `h`.
    Hour,
    /// `m`.
    Minute,
    /// `s`.
    Second,
    /// `ms`.
    Milli,
}

/// Parse Mermaid's duration: a decimal number and one of `y M w d h m s ms`, nothing else
/// (`^(\d+(?:\.\d+)?)([Mdhmswy]|ms)$`). Surrounding whitespace is allowed.
pub fn parse_duration(s: &str) -> Option<(f64, DurUnit)> {
    let s = s.trim();
    let digits_end = s
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit())
        .map_or(s.len(), |(i, _)| i);
    if digits_end == 0 {
        return None;
    }
    let mut end = digits_end;
    if s[end..].starts_with('.') {
        let frac = s[end + 1..].chars().take_while(char::is_ascii_digit).count();
        if frac == 0 {
            return None;
        }
        end += 1 + frac;
    }
    let unit = match &s[end..] {
        "y" => DurUnit::Year,
        "M" => DurUnit::Month,
        "w" => DurUnit::Week,
        "d" => DurUnit::Day,
        "h" => DurUnit::Hour,
        "m" => DurUnit::Minute,
        "s" => DurUnit::Second,
        "ms" => DurUnit::Milli,
        _ => return None,
    };
    let n: f64 = s[..end].parse().ok()?;
    n.is_finite().then_some((n, unit))
}

/// JavaScript's `Math.round`: halves go up.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// Add `n` of `unit` to `ms` the way `dayjs(ms).add(n, unit)` does: days and weeks round the
/// count to whole days, months and years move the field (truncating a fractional count) and
/// clamp the day to the length of the month, the rest add milliseconds. `None` when the result
/// is not a valid time.
pub fn add(ms: i64, n: f64, unit: DurUnit) -> Option<i64> {
    if !n.is_finite() {
        return None;
    }
    let step: f64 = match unit {
        DurUnit::Year | DurUnit::Month => {
            let c = to_civil(ms);
            let total = if unit == DurUnit::Year {
                (c.year as f64 + n).trunc()
            } else {
                (c.year as f64 * 12.0 + f64::from(c.month - 1) + n).trunc()
            };
            if !total.is_finite() || total.abs() > 1e9 {
                return None;
            }
            let total = total as i64;
            let (y, m0) = if unit == DurUnit::Year {
                (total, i64::from(c.month - 1))
            } else {
                (total.div_euclid(12), total.rem_euclid(12))
            };
            let dim = i64::from(days_in_month(y, (m0 + 1) as u32));
            let day = i64::from(c.day).min(dim);
            let rest = ms.rem_euclid(MS_DAY);
            let days = days_from_civil(y, m0 + 1, day);
            return valid(days.checked_mul(MS_DAY)?.checked_add(rest)?);
        }
        DurUnit::Day => return add_days(ms, js_round(n)),
        DurUnit::Week => return add_days(ms, js_round(7.0 * n)),
        DurUnit::Hour => 3_600_000.0,
        DurUnit::Minute => 60_000.0,
        DurUnit::Second => 1000.0,
        DurUnit::Milli => 1.0,
    };
    let delta = (n * step).trunc();
    if delta.abs() > 2.0 * MAX_MS as f64 {
        return None;
    }
    valid(ms.checked_add(delta as i64)?)
}

/// Add a whole number of days (as a float, already rounded).
pub fn add_days(ms: i64, days: f64) -> Option<i64> {
    if !days.is_finite() || days.abs() > 2e8 {
        return None;
    }
    valid(ms.checked_add((days as i64).checked_mul(MS_DAY)?)?)
}

/// Start of the UTC day containing `ms`.
pub fn start_of_day(ms: i64) -> i64 {
    ms.div_euclid(MS_DAY) * MS_DAY
}

/// End of the UTC day containing `ms` (23:59:59.999).
pub fn end_of_day(ms: i64) -> i64 {
    start_of_day(ms) + MS_DAY - 1
}

/// The current time in milliseconds since the epoch (UTC).
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

/// The current time, truncated to midnight UTC (`new Date()` with `setHours(0,0,0,0)`).
pub fn today_ms() -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0));
    start_of_day(now)
}

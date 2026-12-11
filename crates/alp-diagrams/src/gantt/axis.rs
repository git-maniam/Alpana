//! The time axis of a Gantt chart: d3's `timeFormat` (the `axisFormat` statement), d3's default
//! tick choice and the custom `tickInterval`, all in UTC.

use super::dates::{days_from_civil, iso_weekday, month_name, to_civil, weekday_name, MS_DAY};

/// A tick interval unit of d3-time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// `timeMillisecond`.
    Milli,
    /// `timeSecond`.
    Second,
    /// `timeMinute`.
    Minute,
    /// `timeHour`.
    Hour,
    /// `timeDay`.
    Day,
    /// A week that starts on this ISO weekday (1 Monday to 7 Sunday).
    Week(u32),
    /// `timeMonth`.
    Month,
    /// `timeYear`.
    Year,
}

/// Most ticks a chart ever draws (Mermaid's `MAX_TICK_COUNT`).
pub const MAX_TICKS: usize = 10_000;

fn two(n: i64) -> String {
    format!("{n:02}")
}

/// d3 `timeFormat(spec)(ms)` in UTC. Unknown directives are copied.
pub fn d3_format(ms: i64, spec: &str) -> String {
    let c = to_civil(ms);
    let wd = i64::from(iso_weekday(ms) % 7); // Sunday 0
    let doy = (ms.div_euclid(MS_DAY) - days_from_civil(c.year, 1, 1)) + 1;
    let mut out = String::new();
    let chars: Vec<char> = spec.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        i += 1;
        if ch != '%' {
            out.push(ch);
            continue;
        }
        // d3 allows a padding modifier after `%`: `-` none, `_` space, `0` zero.
        let mut pad = None;
        if let Some(p @ ('-' | '_' | '0')) = chars.get(i).copied() {
            pad = Some(p);
            i += 1;
        }
        let Some(d) = chars.get(i).copied() else {
            out.push('%');
            break;
        };
        i += 1;
        let num = |n: i64, width: usize, default: char| -> String {
            let s = format!("{n}");
            let fill = match pad {
                Some('-') => return s,
                Some('_') => ' ',
                Some(_) => '0',
                None => default,
            };
            let mut p = String::new();
            for _ in s.len()..width {
                p.push(fill);
            }
            p + &s
        };
        let hour12 = i64::from(if c.hour.is_multiple_of(12) { 12 } else { c.hour % 12 });
        let text = match d {
            'a' => weekday_name(ms).chars().take(3).collect(),
            'A' => weekday_name(ms).to_owned(),
            'b' | 'h' => month_name(c.month).chars().take(3).collect(),
            'B' => month_name(c.month).to_owned(),
            'c' => d3_format(ms, "%a %b %e %X %Y"),
            'd' => num(i64::from(c.day), 2, '0'),
            'e' => num(i64::from(c.day), 2, ' '),
            'f' => format!("{:06}", c.milli * 1000),
            'H' => num(i64::from(c.hour), 2, '0'),
            'I' => num(hour12, 2, '0'),
            'j' => num(doy, 3, '0'),
            'L' => format!("{:03}", c.milli),
            'm' => num(i64::from(c.month), 2, '0'),
            'M' => num(i64::from(c.minute), 2, '0'),
            'p' => (if c.hour < 12 { "AM" } else { "PM" }).to_owned(),
            'q' => ((c.month - 1) / 3 + 1).to_string(),
            'Q' => ms.to_string(),
            's' => ms.div_euclid(1000).to_string(),
            'S' => num(i64::from(c.second), 2, '0'),
            'u' => i64::from(iso_weekday(ms)).to_string(),
            'U' => num((doy + 6 - wd) / 7, 2, '0'),
            'W' => num((doy + 6 - (wd + 6) % 7) / 7, 2, '0'),
            'w' => wd.to_string(),
            'x' => d3_format(ms, "%-m/%-d/%Y"),
            'X' => d3_format(ms, "%-I:%M:%S %p"),
            'y' => two(c.year.rem_euclid(100)),
            'Y' => c.year.to_string(),
            'Z' => "+0000".to_owned(),
            '%' => "%".to_owned(),
            other => format!("%{other}"),
        };
        out.push_str(&text);
    }
    out
}

/// Start of the unit period containing `t`, for the units that step by a fixed length.
fn floor_unit(t: i64, unit: Unit) -> i64 {
    let c = to_civil(t);
    match unit {
        Unit::Milli => t,
        Unit::Second => t.div_euclid(1000) * 1000,
        Unit::Minute => t.div_euclid(60_000) * 60_000,
        Unit::Hour => t.div_euclid(3_600_000) * 3_600_000,
        Unit::Day => t.div_euclid(MS_DAY) * MS_DAY,
        Unit::Week(start) => {
            let day = t.div_euclid(MS_DAY);
            let back = (i64::from(iso_weekday(t)) - i64::from(start)).rem_euclid(7);
            (day - back) * MS_DAY
        }
        Unit::Month => days_from_civil(c.year, i64::from(c.month), 1) * MS_DAY,
        Unit::Year => days_from_civil(c.year, 1, 1) * MS_DAY,
    }
}

/// The start of the period after the one starting at `t` (`t` must be a floor).
fn next_unit(t: i64, unit: Unit) -> i64 {
    let c = to_civil(t);
    match unit {
        Unit::Milli => t + 1,
        Unit::Second => t + 1000,
        Unit::Minute => t + 60_000,
        Unit::Hour => t + 3_600_000,
        Unit::Day => t + MS_DAY,
        Unit::Week(_) => t + 7 * MS_DAY,
        Unit::Month => {
            let (y, m) = if c.month == 12 { (c.year + 1, 1) } else { (c.year, i64::from(c.month) + 1) };
            days_from_civil(y, m, 1) * MS_DAY
        }
        Unit::Year => days_from_civil(c.year + 1, 1, 1) * MS_DAY,
    }
}

/// d3's `interval.every(k).filter` test: the unit field is a multiple of `k`.
fn on_step(t: i64, unit: Unit, k: i64) -> bool {
    if k <= 1 {
        return true;
    }
    let c = to_civil(t);
    match unit {
        Unit::Milli => t.rem_euclid(k) == 0,
        Unit::Second => i64::from(c.second) % k == 0,
        Unit::Minute => i64::from(c.minute) % k == 0,
        Unit::Hour => i64::from(c.hour) % k == 0,
        Unit::Day => i64::from(c.day - 1) % k == 0,
        Unit::Month => i64::from(c.month - 1) % k == 0,
        Unit::Year => c.year.rem_euclid(k) == 0,
        Unit::Week(start) => {
            // `interval.count(0, d) % k`: whole weeks since the first week boundary of 1970.
            let epoch = floor_unit(0, Unit::Week(start));
            ((t - epoch) / (7 * MS_DAY)) % k == 0
        }
    }
}

/// Ticks of `unit` stepping every `k` in `[start, stop]`, like `interval.every(k).range(start,
/// stop + 1)`. At most [`MAX_TICKS`] are returned.
pub fn unit_ticks(start: i64, stop: i64, unit: Unit, k: i64) -> Vec<i64> {
    let k = k.max(1);
    let mut out = Vec::new();
    if start > stop {
        return out;
    }
    if unit == Unit::Milli {
        let mut t = start.div_euclid(k) * k;
        if t < start {
            t += k;
        }
        while t <= stop && out.len() < MAX_TICKS {
            out.push(t);
            t += k;
        }
        return out;
    }
    let mut t = floor_unit(start, unit);
    let mut guard = 0usize;
    while t <= stop && out.len() < MAX_TICKS && guard < 4 * MAX_TICKS * (k as usize).min(400) {
        if t >= start && on_step(t, unit, k) {
            out.push(t);
        }
        t = next_unit(t, unit);
        guard += 1;
    }
    out
}

/// d3's candidate intervals for a default axis: `(unit, step, approximate length in ms)`.
const CANDIDATES: [(Unit, i64, i64); 18] = [
    (Unit::Second, 1, 1000),
    (Unit::Second, 5, 5000),
    (Unit::Second, 15, 15_000),
    (Unit::Second, 30, 30_000),
    (Unit::Minute, 1, 60_000),
    (Unit::Minute, 5, 300_000),
    (Unit::Minute, 15, 900_000),
    (Unit::Minute, 30, 1_800_000),
    (Unit::Hour, 1, 3_600_000),
    (Unit::Hour, 3, 10_800_000),
    (Unit::Hour, 6, 21_600_000),
    (Unit::Hour, 12, 43_200_000),
    (Unit::Day, 1, MS_DAY),
    (Unit::Day, 2, 2 * MS_DAY),
    (Unit::Week(7), 1, 7 * MS_DAY),
    (Unit::Month, 1, 30 * MS_DAY),
    (Unit::Month, 3, 90 * MS_DAY),
    (Unit::Year, 1, 365 * MS_DAY),
];

/// d3's `tickStep`: a 1, 2 or 5 times a power of ten close to `(stop - start) / count`.
fn tick_step(start: f64, stop: f64, count: f64) -> f64 {
    let step0 = ((stop - start) / count.max(1.0)).abs();
    if step0 == 0.0 || !step0.is_finite() {
        return 1.0;
    }
    let power = step0.log10().floor();
    let error = step0 / 10f64.powf(power);
    let factor = if error >= 50f64.sqrt() {
        10.0
    } else if error >= 10f64.sqrt() {
        5.0
    } else if error >= 2f64.sqrt() {
        2.0
    } else {
        1.0
    };
    factor * 10f64.powf(power)
}

/// The ticks d3's time scale chooses for the domain `[start, stop]` with the default count of 10.
pub fn default_ticks(start: i64, stop: i64) -> Vec<i64> {
    if start >= stop {
        return vec![start];
    }
    let target = (stop - start) as f64 / 10.0;
    let i = CANDIDATES.partition_point(|c| (c.2 as f64) <= target);
    if i == CANDIDATES.len() {
        let y0 = start as f64 / (365.0 * MS_DAY as f64);
        let y1 = stop as f64 / (365.0 * MS_DAY as f64);
        let step = tick_step(y0, y1, 10.0).floor().max(1.0) as i64;
        return unit_ticks(start, stop, Unit::Year, step);
    }
    if i == 0 {
        let step = (tick_step(start as f64, stop as f64, 10.0).max(1.0)) as i64;
        return unit_ticks(start, stop, Unit::Milli, step);
    }
    let (lo, hi) = (CANDIDATES[i - 1], CANDIDATES[i]);
    let pick = if target / (lo.2 as f64) < (hi.2 as f64) / target { lo } else { hi };
    unit_ticks(start, stop, pick.0, pick.1)
}

/// A parsed `tickInterval` statement such as `2week`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickInterval {
    /// The count.
    pub every: i64,
    /// The unit; weeks start on the diagram's `weekday`.
    pub unit: Unit,
}

/// Parse `^([1-9]\d*)(millisecond|second|minute|hour|day|week|month)$`; `week_start` is the ISO
/// weekday of the diagram's `weekday` setting.
pub fn parse_tick_interval(text: &str, week_start: u32) -> Option<TickInterval> {
    let text = text.trim();
    let n = text.bytes().take_while(u8::is_ascii_digit).count();
    if n == 0 || text.starts_with('0') {
        return None;
    }
    let every: i64 = text[..n].parse().ok()?;
    let unit = match &text[n..] {
        "millisecond" => Unit::Milli,
        "second" => Unit::Second,
        "minute" => Unit::Minute,
        "hour" => Unit::Hour,
        "day" => Unit::Day,
        "week" => Unit::Week(week_start),
        "month" => Unit::Month,
        _ => return None,
    };
    Some(TickInterval { every, unit })
}

/// The ticks of the axis for `[start, stop]`: the custom interval when it would not exceed
/// [`MAX_TICKS`], else d3's default.
pub fn axis_ticks(start: i64, stop: i64, custom: Option<TickInterval>) -> Vec<i64> {
    if let Some(ti) = custom {
        let ms = match ti.unit {
            Unit::Milli => 1,
            Unit::Second => 1000,
            Unit::Minute => 60_000,
            Unit::Hour => 3_600_000,
            Unit::Day => MS_DAY,
            Unit::Week(_) => 7 * MS_DAY,
            Unit::Month => 30 * MS_DAY,
            Unit::Year => 365 * MS_DAY,
        };
        let est = (stop.saturating_sub(start)) / ms.saturating_mul(ti.every).max(1);
        if est as usize <= MAX_TICKS {
            return unit_ticks(start, stop, ti.unit, ti.every);
        }
    }
    default_ticks(start, stop)
}

/// ISO weekday number of a `weekday` setting value.
pub fn weekday_number(name: &str) -> Option<u32> {
    ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"]
        .iter()
        .position(|d| *d == name)
        .map(|i| i as u32 + 1)
}

//! dayjs `format` and strict `parse` (the `customParseFormat` plugin) for the tokens Gantt
//! diagrams use, in UTC. See [`FORMAT_TOKENS`].

use super::dates::{
    civil_from_days, days_from_civil, days_in_month, iso_weekday, make_ms, month_name, to_civil,
    weekday_name, Civil, MS_DAY,
};

/// The tokens `format` and `parse_strict` understand, longest first within a letter.
pub const FORMAT_TOKENS: &[&str] = &[
    "YYYY", "YY", "MMMM", "MMM", "MM", "M", "DD", "Do", "D", "dddd", "ddd", "dd", "d", "HH", "H",
    "hh", "h", "kk", "k", "mm", "m", "ss", "s", "SSS", "SS", "S", "ZZ", "Z", "A", "a", "X", "x",
    "Q", "WW", "W",
];

/// One piece of a format string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// Text copied as is (`[at]` loses its brackets).
    Lit(String),
    /// A token from [`FORMAT_TOKENS`].
    Tok(&'static str),
}

/// Split a dayjs format string into pieces. Unknown characters are literals.
pub fn tokenize(fmt: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut rest = fmt;
    let mut lit = String::new();
    while let Some(c) = rest.chars().next() {
        if c == '[' {
            if let Some(end) = rest.find(']') {
                if end > 1 {
                    lit.push_str(&rest[1..end]);
                    rest = &rest[end + 1..];
                    continue;
                }
            }
        }
        if let Some(t) = FORMAT_TOKENS.iter().find(|t| rest.starts_with(**t)) {
            if !lit.is_empty() {
                out.push(Piece::Lit(std::mem::take(&mut lit)));
            }
            out.push(Piece::Tok(t));
            rest = &rest[t.len()..];
        } else {
            lit.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if !lit.is_empty() {
        out.push(Piece::Lit(lit));
    }
    out
}

fn pad(n: i64, width: usize) -> String {
    format!("{n:0width$}")
}

fn ordinal(n: u32) -> String {
    let suffix = match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// ISO 8601 week number of `ms`.
fn iso_week(ms: i64) -> u32 {
    let days = ms.div_euclid(MS_DAY);
    let wd = i64::from(iso_weekday(ms));
    // Thursday of this week decides the ISO year.
    let thursday = days - wd + 4;
    let (y, _, _) = civil_from_days(thursday);
    let ordinal = thursday - days_from_civil(y, 1, 1);
    (ordinal / 7 + 1) as u32
}

fn hour12(h: u32) -> u32 {
    match h % 12 {
        0 => 12,
        n => n,
    }
}

/// `dayjs(ms).format(fmt)` in UTC.
pub fn format(ms: i64, fmt: &str) -> String {
    let c = to_civil(ms);
    let mut out = String::new();
    for p in tokenize(fmt) {
        match p {
            Piece::Lit(s) => out.push_str(&s),
            Piece::Tok(t) => out.push_str(&token_text(ms, &c, t)),
        }
    }
    out
}

fn token_text(ms: i64, c: &Civil, t: &str) -> String {
    let wd = iso_weekday(ms);
    match t {
        "YYYY" => pad(c.year, 4),
        "YY" => pad(c.year.rem_euclid(100), 2),
        "MMMM" => month_name(c.month).to_owned(),
        "MMM" => month_name(c.month).chars().take(3).collect(),
        "MM" => pad(i64::from(c.month), 2),
        "M" => c.month.to_string(),
        "DD" => pad(i64::from(c.day), 2),
        "Do" => ordinal(c.day),
        "D" => c.day.to_string(),
        "dddd" => weekday_name(ms).to_owned(),
        "ddd" => weekday_name(ms).chars().take(3).collect(),
        "dd" => weekday_name(ms).chars().take(2).collect(),
        "d" => (wd % 7).to_string(),
        "HH" => pad(i64::from(c.hour), 2),
        "H" => c.hour.to_string(),
        "hh" => pad(i64::from(hour12(c.hour)), 2),
        "h" => hour12(c.hour).to_string(),
        "kk" => pad(i64::from(if c.hour == 0 { 24 } else { c.hour }), 2),
        "k" => (if c.hour == 0 { 24 } else { c.hour }).to_string(),
        "mm" => pad(i64::from(c.minute), 2),
        "m" => c.minute.to_string(),
        "ss" => pad(i64::from(c.second), 2),
        "s" => c.second.to_string(),
        "SSS" => pad(i64::from(c.milli), 3),
        "SS" => pad(i64::from(c.milli / 10), 2),
        "S" => c.milli.div_ceil(100).to_string(),
        "ZZ" => "+0000".to_owned(),
        "Z" => "+00:00".to_owned(),
        "A" => (if c.hour < 12 { "AM" } else { "PM" }).to_owned(),
        "a" => (if c.hour < 12 { "am" } else { "pm" }).to_owned(),
        "X" => ms.div_euclid(1000).to_string(),
        "x" => ms.to_string(),
        "Q" => ((c.month - 1) / 3 + 1).to_string(),
        "WW" => pad(i64::from(iso_week(ms)), 2),
        "W" => iso_week(ms).to_string(),
        other => other.to_owned(),
    }
}

/// What the strict parse collects before it builds a time.
#[derive(Default)]
struct Parts {
    year: Option<i64>,
    month: Option<i64>,
    day: Option<i64>,
    hour: Option<i64>,
    minute: i64,
    second: i64,
    milli: i64,
    pm: Option<bool>,
    unix_ms: Option<i64>,
}

/// Take up to `max` ASCII digits (at least `min`) from the front of `s`.
fn digits(s: &str, min: usize, max: usize) -> Option<(i64, &str)> {
    let n = s.bytes().take(max).take_while(u8::is_ascii_digit).count();
    if n < min || n == 0 {
        return None;
    }
    Some((s[..n].parse().ok()?, &s[n..]))
}

/// Take a month name (full or three-letter abbreviation, any case); month number 1 to 12.
fn month_word(s: &str) -> Option<(i64, &str)> {
    for m in 1..=12u32 {
        let full = month_name(m);
        for len in [full.len(), 3] {
            if s.len() >= len
                && s.is_char_boundary(len)
                && s[..len].eq_ignore_ascii_case(&full[..len])
            {
                return Some((i64::from(m), &s[len..]));
            }
        }
    }
    None
}

/// `dayjs(input, fmt, true)`: the whole input must match the format and re-format to itself.
/// Fields the format does not mention come from `today` (midnight UTC of the current day), like
/// dayjs's use of the current date. `None` when invalid.
pub fn parse_strict(input: &str, fmt: &str, today: i64) -> Option<i64> {
    let fmt = fmt.trim();
    if fmt.is_empty() {
        return None;
    }
    let mut p = Parts::default();
    let mut rest = input;
    for piece in tokenize(fmt) {
        match piece {
            Piece::Lit(l) => {
                rest = rest.strip_prefix(l.as_str())?;
            }
            Piece::Tok(t) => rest = take_token(t, rest, &mut p)?,
        }
    }
    if !rest.is_empty() {
        return None;
    }
    let ms = build(&p, today)?;
    (format(ms, fmt) == input).then_some(ms)
}

fn take_token<'a>(t: &str, s: &'a str, p: &mut Parts) -> Option<&'a str> {
    let (v, rest) = match t {
        "YYYY" => digits(s, 4, 4)?,
        "YY" => {
            let (v, r) = digits(s, 2, 2)?;
            (v + if v > 68 { 1900 } else { 2000 }, r)
        }
        "MM" | "DD" | "HH" | "hh" | "kk" | "mm" | "ss" => digits(s, 2, 2)?,
        "M" | "D" | "H" | "h" | "k" | "m" | "s" => digits(s, 1, 2)?,
        "SSS" => digits(s, 3, 3)?,
        "SS" => {
            let (v, r) = digits(s, 2, 2)?;
            (v * 10, r)
        }
        "S" => {
            let (v, r) = digits(s, 1, 1)?;
            (v * 100, r)
        }
        "Do" => {
            let (v, r) = digits(s, 1, 2)?;
            let r = ["st", "nd", "rd", "th"]
                .iter()
                .find_map(|suf| r.strip_prefix(*suf))?;
            (v, r)
        }
        "MMM" | "MMMM" => month_word(s)?,
        "A" | "a" => {
            let r = s.get(2..)?;
            match s[..2].to_ascii_lowercase().as_str() {
                "am" => p.pm = Some(false),
                "pm" => p.pm = Some(true),
                _ => return None,
            }
            return Some(r);
        }
        "Z" | "ZZ" => {
            let r = s.strip_prefix('Z').or_else(|| {
                let sign = s.strip_prefix(['+', '-'])?;
                let (_, r) = digits(sign, 2, 2)?;
                let r = r.strip_prefix(':').unwrap_or(r);
                Some(digits(r, 2, 2).map_or(r, |(_, r2)| r2))
            })?;
            // Only an offset of zero is representable without a time zone database; the strict
            // re-format check rejects the others.
            return Some(r);
        }
        "X" | "x" => {
            let (neg, body) = match s.strip_prefix('-') {
                Some(b) => (true, b),
                None => (false, s.strip_prefix('+').unwrap_or(s)),
            };
            let n = body.bytes().take_while(u8::is_ascii_digit).count();
            if n == 0 {
                return None;
            }
            let mut v: i64 = body[..n].parse().ok()?;
            let mut r = &body[n..];
            if t == "X" {
                v = v.checked_mul(1000)?;
                if let Some(f) = r.strip_prefix('.') {
                    if let Some((frac, r2)) = digits(f, 1, 3) {
                        let width = f.len() - r2.len();
                        v = v.checked_add(frac * 10i64.pow(3 - width as u32))?;
                        r = r2;
                    }
                }
            }
            p.unix_ms = Some(if neg { -v } else { v });
            return Some(r);
        }
        "Q" => {
            let (v, r) = digits(s, 1, 1)?;
            p.month = Some((v - 1) * 3 + 1);
            return Some(r);
        }
        _ => return None,
    };
    match t {
        "YYYY" | "YY" => p.year = Some(v),
        "MM" | "M" | "MMM" | "MMMM" => p.month = Some(v),
        "DD" | "D" | "Do" => p.day = Some(v),
        "HH" | "H" | "hh" | "h" | "kk" | "k" => p.hour = Some(v),
        "mm" | "m" => p.minute = v,
        "ss" | "s" => p.second = v,
        _ => p.milli = v,
    }
    Some(rest)
}

/// Build the time like `customParseFormat`: missing date fields come from today.
fn build(p: &Parts, today: i64) -> Option<i64> {
    if let Some(u) = p.unix_ms {
        return super::dates::valid(u);
    }
    let now = to_civil(today);
    let day = p.day.unwrap_or(if p.year.is_none() && p.month.is_none() {
        i64::from(now.day)
    } else {
        1
    });
    let year = p.year.unwrap_or(now.year);
    let month0 = if p.year.is_some() && p.month.is_none() {
        0
    } else {
        match p.month {
            Some(m) if m > 0 => m - 1,
            _ => i64::from(now.month - 1),
        }
    };
    let mut hour = p.hour.unwrap_or(0);
    if let Some(pm) = p.pm {
        hour = match (pm, hour) {
            (true, h) if h < 12 => h + 12,
            (false, 12) => 0,
            (_, h) => h,
        };
    }
    make_ms(year, month0, day, hour, p.minute, p.second, p.milli)
}

/// What JavaScript's `new Date(text)` accepts, for the forms people actually write: ISO dates
/// and date-times (`2014-01-01`, `2014-01-01T10:30`, `2014-01-01 10:30:15`), `Y/M/D`, `M/D/Y`,
/// `Y-M-D` without zero padding, and `Jan 5, 2014`-style names; a bare `YYYY` is January 1st.
/// Times without an offset are UTC here. `None` for anything else.
pub fn parse_js_date(text: &str) -> Option<i64> {
    let s = text.trim();
    if s.is_empty() {
        return None;
    }
    let (date, time) = match s.find(['T', ' ']) {
        Some(i) if s.as_bytes().get(i).is_some_and(|b| *b == b'T') || s.contains(':') => {
            (&s[..i], Some(s[i + 1..].trim()))
        }
        _ => (s, None),
    };
    let (y, m0, d) = date_part(date).or_else(|| named_date(s))?;
    let (h, mi, sec, ms, off) = match time {
        Some(t) => time_part(t)?,
        None => (0, 0, 0, 0, 0),
    };
    if d < 1 || d > i64::from(days_in_month(y, (m0 + 1) as u32)) {
        return None;
    }
    make_ms(y, m0, d, h, mi, sec, ms)?.checked_sub(off).and_then(super::dates::valid)
}

fn date_part(s: &str) -> Option<(i64, i64, i64)> {
    let sep = if s.contains('-') { '-' } else { '/' };
    let parts: Vec<&str> = s.split(sep).collect();
    let num = |t: &str| -> Option<i64> {
        (!t.is_empty() && t.len() <= 4 && t.bytes().all(|b| b.is_ascii_digit()))
            .then(|| t.parse().ok())?
    };
    match parts.as_slice() {
        [y] if y.len() == 4 => Some((num(y)?, 0, 1)),
        [y, m] if y.len() == 4 => {
            let m = num(m)?;
            (1..=12).contains(&m).then_some((num(y)?, m - 1, 1))
        }
        [a, b, c] if a.len() == 4 => {
            let (m, d) = (num(b)?, num(c)?);
            (1..=12).contains(&m).then_some((num(a)?, m - 1, d))
        }
        [a, b, c] if c.len() == 4 && sep == '/' => {
            let (m, d) = (num(a)?, num(b)?);
            (1..=12).contains(&m).then_some((num(c)?, m - 1, d))
        }
        _ => None,
    }
}

/// `Jan 5, 2014`, `5 January 2014`, `January 5 2014 10:30`.
fn named_date(s: &str) -> Option<(i64, i64, i64)> {
    let words: Vec<&str> = s
        .split([' ', ','])
        .filter(|w| !w.is_empty())
        .collect();
    let mut month = None;
    let mut nums: Vec<i64> = Vec::new();
    for w in words.iter().take(3) {
        match month_word(w) {
            Some((m, "")) if month.is_none() => month = Some(m),
            _ => nums.push(w.parse().ok()?),
        }
    }
    let m = month?;
    match nums.as_slice() {
        [d, y] if *y >= 1000 => Some((*y, m - 1, *d)),
        _ => None,
    }
}

/// `(hour, minute, second, milli, offset in ms)`.
fn time_part(t: &str) -> Option<(i64, i64, i64, i64, i64)> {
    let (body, off) = if let Some(b) = t.strip_suffix('Z') {
        (b, 0)
    } else if let Some(i) = t.rfind(['+', '-']).filter(|i| *i > 0) {
        let (b, o) = t.split_at(i);
        let sign = if o.starts_with('-') { -1 } else { 1 };
        let o = &o[1..];
        let (hh, mm) = match o.split_once(':') {
            Some((h, m)) => (h, m),
            None if o.len() == 4 => (&o[..2], &o[2..]),
            None => (o, "0"),
        };
        (b, sign * (hh.parse::<i64>().ok()? * 3_600_000 + mm.parse::<i64>().ok()? * 60_000))
    } else {
        (t, 0)
    };
    let mut it = body.trim().split(':');
    let h: i64 = it.next()?.parse().ok()?;
    let mi: i64 = it.next().map_or(Some(0), |v| v.parse().ok())?;
    let (sec, ms) = match it.next() {
        None => (0, 0),
        Some(v) => match v.split_once('.') {
            Some((s, f)) => {
                let frac: String = f.chars().take(3).collect();
                (s.parse().ok()?, format!("{frac:0<3}").parse().ok()?)
            }
            None => (v.parse().ok()?, 0),
        },
    };
    ((0..=24).contains(&h) && (0..60).contains(&mi) && (0..60).contains(&sec))
        .then_some((h, mi, sec, ms, off))
}

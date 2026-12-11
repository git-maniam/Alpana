//! Date resolution: a port of Mermaid 12.3's `ganttDb.js` (`getStartDate`, `getEndDate`,
//! `checkTaskDates`, `compileTasks`) in UTC, including its quirks:
//!
//! - a task with one field starts where the previous task in the file ends (sections do not
//!   matter, `vert` tasks count);
//! - `after a b` takes the latest end, `until a b` the earliest start; an unknown id falls back
//!   to today (a warning here);
//! - the passes of `compileTasks` are repeated (at most 11) until every task has a date, so a
//!   forward `after` works and a circular one never resolves;
//! - with `excludes`, an end that is not a literal `YYYY-MM-DD` moves later by one day for each
//!   excluded day inside the task, and the bar is drawn up to `render_end`;
//! - a trailing `%% text` is part of the last field: Mermaid then ignores the end (zero length).

use super::dates::{self, add_days, add, parse_duration, start_of_day, MS_DAY};
use super::dayfmt::{format, parse_js_date, parse_strict};
use super::model::{ref_ids, Gantt, Item, SettingKind, Task};
use alp_mermaid_common::{Diagnostic, Severity};
use std::collections::HashMap;

/// Most day-steps one task's exclusion scan may take (Mermaid itself has no such cap).
const MAX_SCAN: usize = 200_000;
/// Passes of `compileTasks`: one, then at most ten more.
const MAX_PASSES: usize = 11;

/// One task with its resolved dates.
#[derive(Debug, Clone, PartialEq)]
pub struct CTask {
    /// Index into [`Gantt::items`].
    pub item: usize,
    /// The id Mermaid uses: the explicit one or `task<n>`.
    pub id: String,
    /// Start, if resolved.
    pub start: Option<i64>,
    /// End, if resolved (after the exclusion shift).
    pub end: Option<i64>,
    /// Where the bar is drawn to when excluded days moved the end.
    pub render_end: Option<i64>,
    /// True when the end was written as a `YYYY-MM-DD` date.
    pub manual_end: bool,
    /// True once start and end are known.
    pub processed: bool,
}

impl CTask {
    /// The end the bar is drawn to.
    pub fn bar_end(&self) -> Option<i64> {
        self.render_end.or(self.end)
    }
}

/// The result of resolving every date.
#[derive(Debug, Clone)]
pub struct Compiled {
    /// One entry per task, in source order.
    pub tasks: Vec<CTask>,
    /// Problems found.
    pub diags: Vec<Diagnostic>,
    /// The effective `dateFormat`, trimmed.
    pub date_format: String,
    /// Task index by Mermaid id (the last task with an id wins).
    pub by_id: HashMap<String, usize>,
}

struct Cx<'a> {
    g: &'a Gantt,
    tasks: Vec<&'a Task>,
    df: String,
    excludes: Vec<String>,
    includes: Vec<String>,
    weekend_start: u32,
    inclusive: bool,
    today: i64,
    by_id: HashMap<String, usize>,
    prev_id: Vec<Option<String>>,
    errors: Vec<(usize, &'static str, String)>,
}

fn diag(sev: Severity, span: std::ops::Range<usize>, code: &'static str, msg: String) -> Diagnostic {
    Diagnostic::new(sev, span, code, msg)
}

fn gt(a: Option<i64>, b: Option<i64>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a > b)
}

/// Resolve every date of `g` like Mermaid; `today` is midnight UTC of the current day.
pub fn compile(g: &Gantt, today: i64) -> Compiled {
    let tasks: Vec<&Task> = g.tasks().collect();
    let item_of: Vec<usize> = g
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| matches!(i, Item::Task(_)))
        .map(|(n, _)| n)
        .collect();
    let mut ids = Vec::with_capacity(tasks.len());
    let mut implicit = 0u32;
    for t in &tasks {
        match &t.id {
            Some(f) => ids.push(f.text.clone()),
            None => {
                implicit += 1;
                ids.push(format!("task{implicit}"));
            }
        }
    }
    let mut by_id = HashMap::new();
    for (i, id) in ids.iter().enumerate() {
        by_id.insert(id.clone(), i);
    }
    let prev_id = (0..tasks.len()).map(|i| i.checked_sub(1).map(|p| ids[p].clone())).collect();
    let weekend_start = match g.setting(SettingKind::Weekend).map(|s| s.value.as_str()) {
        Some("friday") => 5,
        _ => 6,
    };
    let mut cx = Cx {
        g,
        tasks,
        df: g.date_format().trim().to_owned(),
        excludes: g.merged_tokens(SettingKind::Excludes),
        includes: g.merged_tokens(SettingKind::Includes),
        weekend_start,
        inclusive: g.setting(SettingKind::InclusiveEndDates).is_some(),
        today,
        by_id: by_id.clone(),
        prev_id,
        errors: Vec::new(),
    };
    let mut out: Vec<CTask> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| CTask {
            item: item_of[i],
            id: id.clone(),
            start: None,
            end: None,
            render_end: None,
            manual_end: false,
            processed: false,
        })
        .collect();
    for _ in 0..MAX_PASSES {
        let mut all = true;
        for pos in 0..out.len() {
            cx.compile_task(&mut out, pos);
            all &= out[pos].processed;
        }
        if all {
            break;
        }
    }
    let mut diags = cx.diagnostics(&out);
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    Compiled { tasks: out, diags, date_format: cx.df.clone(), by_id }
}

impl Cx<'_> {
    fn is_invalid_date(&self, t: i64) -> bool {
        let formatted = format(t, &self.df);
        let date_only = format(t, "YYYY-MM-DD");
        let has = |v: &[String], s: &str| v.iter().any(|x| x == s);
        if has(&self.includes, &formatted) || has(&self.includes, &date_only) {
            return false;
        }
        if has(&self.excludes, "weekends") {
            let wd = dates::iso_weekday(t);
            if wd == self.weekend_start || wd == self.weekend_start + 1 {
                return true;
            }
        }
        if has(&self.excludes, &dates::weekday_name(t).to_lowercase()) {
            return true;
        }
        has(&self.excludes, &formatted) || has(&self.excludes, &date_only)
    }

    /// `fixTaskDates`: returns the moved end and the end to draw to.
    fn fix_task_dates(&self, start: i64, end: i64) -> Option<(i64, Option<i64>)> {
        let mut invalid = false;
        let mut render = None;
        let mut end = end;
        let mut start = start;
        let max_end = end.checked_add(10_000 * MS_DAY)?;
        let mut steps = 0usize;
        while start <= end {
            steps += 1;
            if steps > MAX_SCAN {
                return None;
            }
            if !invalid {
                render = Some(end);
            }
            invalid = self.is_invalid_date(start);
            if invalid {
                end = add_days(end, 1.0)?;
                if end > max_end {
                    return None;
                }
            }
            start = add_days(start, 1.0)?;
        }
        Some((end, render))
    }

    fn get_start(&self, out: &[CTask], text: &str) -> Result<Option<i64>, String> {
        let s = text.trim();
        if matches!(self.df.as_str(), "x" | "X") && !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
            return s.parse::<i64>().ok().and_then(dates::valid).map(Some).ok_or_else(|| format!("Invalid date: {s}"));
        }
        if let Some(ids) = ref_ids(s, "after") {
            let mut latest: Option<usize> = None;
            for (id, _) in ids {
                let Some(&k) = self.by_id.get(id) else { continue };
                if latest.is_none_or(|l| gt(out[k].end, out[l].end)) {
                    latest = Some(k);
                }
            }
            return Ok(match latest {
                Some(l) => out[l].end,
                None => Some(self.today),
            });
        }
        if let Some(t) = parse_strict(s, &self.df, self.today) {
            return Ok(Some(t));
        }
        parse_js_date(s).map(Some).ok_or_else(|| format!("Invalid date: {s}"))
    }

    fn get_end(&self, out: &[CTask], start: i64, text: &str) -> Option<i64> {
        let s = text.trim();
        if let Some(ids) = ref_ids(s, "until") {
            let mut earliest: Option<usize> = None;
            for (id, _) in ids {
                let Some(&k) = self.by_id.get(id) else { continue };
                if earliest.is_none_or(|e| matches!((out[k].start, out[e].start), (Some(a), Some(b)) if a < b)) {
                    earliest = Some(k);
                }
            }
            return match earliest {
                Some(e) => out[e].start,
                None => Some(self.today),
            };
        }
        if let Some(d) = parse_strict(s, &self.df, self.today) {
            return if self.inclusive { add_days(d, 1.0).or(Some(d)) } else { Some(d) };
        }
        if let Some((n, u)) = parse_duration(s) {
            if let Some(t) = add(start, n, u) {
                return Some(t);
            }
        }
        Some(start)
    }

    fn compile_task(&mut self, out: &mut [CTask], pos: usize) {
        let task = self.tasks[pos];
        match &task.start {
            None => match self.prev_id[pos].as_ref().and_then(|p| self.by_id.get(p)) {
                Some(&p) => out[pos].start = out[p].end,
                None => {
                    self.record(pos, "gantt-no-start", "The first task needs a start date; a task with only a duration starts where the previous one ends.".to_owned());
                }
            },
            Some(f) => match self.get_start(out, &f.text) {
                Ok(Some(s)) => out[pos].start = Some(s),
                Ok(None) => {}
                Err(m) => self.record(pos, "gantt-invalid-date", m),
            },
        }
        let Some(start) = out[pos].start else { return };
        let end = self.get_end(out, start, &task.end.text);
        out[pos].end = end;
        let Some(end) = end else { return };
        out[pos].processed = true;
        out[pos].manual_end = parse_strict(task.end.text.trim(), "YYYY-MM-DD", self.today).is_some();
        out[pos].render_end = None;
        if self.excludes.is_empty() || out[pos].manual_end {
            return;
        }
        let first = add_days(start, 1.0).unwrap_or(start);
        match self.fix_task_dates(first, end) {
            Some((e, r)) => {
                out[pos].end = Some(e);
                out[pos].render_end = r;
            }
            None => self.record(pos, "gantt-excludes-range", "Mermaid could not find an end date that is not excluded within 10,000 days.".to_owned()),
        }
    }

    fn record(&mut self, pos: usize, code: &'static str, msg: String) {
        if !self.errors.iter().any(|(p, c, _)| *p == pos && *c == code) {
            self.errors.push((pos, code, msg));
        }
    }

    fn diagnostics(&self, out: &[CTask]) -> Vec<Diagnostic> {
        let mut d = Vec::new();
        for (pos, code, msg) in &self.errors {
            let t = self.tasks[*pos];
            let span = match (*code, &t.start) {
                ("gantt-invalid-date", Some(f)) => f.span.clone(),
                _ => t.stmt.clone(),
            };
            d.push(diag(Severity::Error, span, code, msg.clone()));
        }
        for (pos, t) in self.tasks.iter().enumerate() {
            if out[pos].start.is_none() && !self.errors.iter().any(|(p, _, _)| *p == pos) {
                d.push(diag(
                    Severity::Error,
                    t.stmt.clone(),
                    "gantt-cycle",
                    format!("Task \"{}\" never gets a date: its `after` or `until` references form a cycle.", t.name),
                ));
            }
            for (field, kw) in t.start.iter().map(|f| (f, "after")).chain(std::iter::once((&t.end, "until"))) {
                let Some(ids) = ref_ids(&field.text, kw) else { continue };
                for (id, r) in ids {
                    if !self.by_id.contains_key(id) {
                        let span = field.span.start + r.start..field.span.start + r.end;
                        d.push(diag(
                            Severity::Warning,
                            span,
                            "gantt-unknown-id",
                            format!("`{kw} {id}` names no task; Mermaid uses today's date."),
                        ));
                    }
                }
            }
            if ref_ids(&t.end.text, "until").is_none()
                && parse_strict(t.end.text.trim(), &self.df, self.today).is_none()
                && parse_duration(&t.end.text).is_none()
            {
                d.push(diag(
                    Severity::Warning,
                    t.end.span.clone(),
                    "gantt-bad-duration",
                    format!("\"{}\" is neither a date in the dateFormat nor a duration such as 3d; Mermaid gives the task no length.", t.end.text),
                ));
            }
        }
        for dup in self.g.duplicate_ids() {
            if let Some(t) = self.tasks.iter().filter(|t| t.explicit_id() == Some(dup.as_str())).nth(1) {
                let span = t.id.as_ref().map_or(t.stmt.clone(), |f| f.span.clone());
                d.push(diag(Severity::Warning, span, "gantt-duplicate-id", format!("The task id `{dup}` is used more than once; `after {dup}` refers to the last one.")));
            }
        }
        for item in &self.g.items {
            if let Item::Setting(s) = item {
                if s.kind == SettingKind::TopAxis {
                    d.push(diag(Severity::Error, s.stmt.clone(), "gantt-top-axis", "Mermaid 12.3 fails to render the `topAxis` statement (\"yy.TopAxis is not a function\"); set `topAxis: true` in the gantt config instead.".to_owned()));
                }
            }
        }
        d
    }
}

/// The semantic diagnostics of `g` (`DiagramModel::validate`).
pub fn validate(g: &Gantt) -> Vec<Diagnostic> {
    compile(g, g.today_ms()).diags
}

/// First and last instants of the chart: the earliest start and the latest end over all tasks
/// that have dates. `None` when no task has one.
pub fn domain(c: &Compiled) -> Option<(i64, i64)> {
    let mut lo: Option<i64> = None;
    let mut hi: Option<i64> = None;
    for t in &c.tasks {
        if let Some(s) = t.start {
            lo = Some(lo.map_or(s, |l| l.min(s)));
        }
        if let Some(e) = t.end {
            hi = Some(hi.map_or(e, |h| h.max(e)));
        }
    }
    Some((lo?, hi?.max(lo?)))
}

/// Every excluded day between `lo` and `hi` as `(first day start, last day start)` runs, like
/// Mermaid's `drawExcludeDays`; empty when the span is over five years.
pub fn excluded_runs(g: &Gantt, c: &Compiled, lo: i64, hi: i64) -> Vec<(i64, i64)> {
    let excludes = g.merged_tokens(SettingKind::Excludes);
    if excludes.is_empty() || hi.saturating_sub(lo) > 5 * 366 * MS_DAY {
        return Vec::new();
    }
    let cx = Cx {
        g,
        tasks: Vec::new(),
        df: c.date_format.clone(),
        excludes,
        includes: g.merged_tokens(SettingKind::Includes),
        weekend_start: if g.setting(SettingKind::Weekend).is_some_and(|s| s.value == "friday") { 5 } else { 6 },
        inclusive: false,
        today: g.today_ms(),
        by_id: HashMap::new(),
        prev_id: Vec::new(),
        errors: Vec::new(),
    };
    let mut runs: Vec<(i64, i64)> = Vec::new();
    let mut open: Option<(i64, i64)> = None;
    let mut d = lo;
    while d <= hi {
        if cx.is_invalid_date(d) {
            open = Some(open.map_or((start_of_day(d), start_of_day(d)), |(a, _)| (a, start_of_day(d))));
        } else if let Some(r) = open.take() {
            runs.push(r);
        }
        d = match add_days(d, 1.0) {
            Some(n) => n,
            None => break,
        };
    }
    runs.extend(open);
    runs
}

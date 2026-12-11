//! Gantt geometry (`DiagramKind::auto_layout`): a time axis with one row per task, laid out like
//! Mermaid's renderer. Everything is computed from the model; the sidecar plays no part.
//!
//! The plot area is [`PLOT_W`] wide and starts `leftPadding` from the left edge. Row `r` has its
//! bar at `topPadding + r * (barHeight + barGap)`. A task bar is its element rectangle (a
//! milestone is a `barHeight` square centred on its span, a `vert` marker a thin full-height
//! strip), a section is the band behind its rows, a rule is a chip below the axis.

use super::compile::{compile, domain, Compiled};
use super::dates::{self, MS_DAY};
use super::dayfmt::{format, parse_strict, tokenize, Piece};
use super::model::{Gantt, Item, SettingKind};
use alp_core::layout::Geometry;
use alp_core::ElementId;
use kurbo::Rect;
use std::collections::HashMap;

/// Width of the time scale in pixels.
pub const PLOT_W: f64 = 900.0;
/// Narrowest hit rectangle of a bar (zero-length tasks).
pub const MIN_BAR: f64 = 3.0;
/// Width of the hit rectangle of a `vert` marker.
pub const VERT_HIT: f64 = 8.0;
/// Size of a rule chip below the axis.
pub const CHIP: (f64, f64) = (180.0, 22.0);

/// What one row holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowInfo {
    /// Item index of the (first) task on the row; `None` for the row of an empty section.
    pub task: Option<usize>,
    /// Item index of the section the row belongs to.
    pub section: Option<usize>,
}

/// The computed layout of a diagram.
#[derive(Debug, Clone)]
pub struct Layout {
    /// Resolved dates.
    pub compiled: Compiled,
    /// First and last instant of the scale.
    pub domain: Option<(i64, i64)>,
    /// The rows from top to bottom.
    pub rows: Vec<RowInfo>,
    /// Row of each task, by item index.
    pub task_row: HashMap<usize, usize>,
    /// Compiled task of each task item.
    pub ctask: HashMap<usize, usize>,
    /// Rows `start..end` of each section item.
    pub section_rows: HashMap<usize, (usize, usize)>,
    /// X of the start of the scale.
    pub left: f64,
    /// Width of the whole chart.
    pub width: f64,
    /// Height of the whole chart.
    pub height: f64,
    /// Row pitch (`barHeight + barGap`).
    pub gap: f64,
    /// Bar height.
    pub bar_h: f64,
    /// Y of row 0.
    pub top: f64,
    /// Y of the axis line.
    pub axis_y: f64,
    /// The rectangles.
    pub geom: Geometry,
}

impl Layout {
    /// X of instant `t`.
    pub fn x_of(&self, t: i64) -> f64 {
        match self.domain {
            Some((lo, hi)) if hi > lo => self.left + (((t - lo) as f64) / ((hi - lo) as f64) * PLOT_W).round(),
            Some(_) => self.left + PLOT_W / 2.0,
            None => self.left,
        }
    }

    /// The instant at x, or `None` without dates.
    pub fn t_at(&self, x: f64) -> Option<i64> {
        let (lo, hi) = self.domain?;
        if hi <= lo {
            return Some(lo);
        }
        let t = lo as f64 + (x - self.left) / PLOT_W * (hi - lo) as f64;
        t.is_finite().then(|| dates::valid(t as i64)).flatten()
    }

    /// Y of the top of row `r`.
    pub fn row_y(&self, r: usize) -> f64 {
        self.top + r as f64 * self.gap
    }

    /// The bar rectangle of a task given its dates.
    pub fn bar_rect(&self, start: Option<i64>, end: Option<i64>, bar_end: Option<i64>, row: usize, milestone: bool) -> Rect {
        let y = self.row_y(row);
        let x0 = start.map_or(self.left, |s| self.x_of(s));
        let x1 = bar_end.or(end).map_or(x0, |e| self.x_of(e));
        if milestone {
            let mid = x0 + (end.map_or(x0, |e| self.x_of(e)) - x0) / 2.0;
            return Rect::new(mid - self.bar_h / 2.0, y, mid + self.bar_h / 2.0, y + self.bar_h);
        }
        Rect::new(x0, y, x0 + (x1 - x0).max(MIN_BAR), y + self.bar_h)
    }
}

/// Place tasks into rows. Returns `(rows, task item -> row, section item -> row range)`.
#[allow(clippy::type_complexity)]
fn assign_rows(g: &Gantt, c: &Compiled, ctask: &HashMap<usize, usize>) -> (Vec<RowInfo>, HashMap<usize, usize>, HashMap<usize, (usize, usize)>) {
    let mut rows: Vec<RowInfo> = Vec::new();
    let mut task_row = HashMap::new();
    let mut section_rows = HashMap::new();
    // Groups: (section item, task items without `vert`).
    let mut groups: Vec<(Option<usize>, Vec<usize>)> = vec![(None, Vec::new())];
    for (i, item) in g.items.iter().enumerate() {
        match item {
            Item::Section(_) => groups.push((Some(i), Vec::new())),
            Item::Task(t) if !t.has_tag("vert") => {
                if let Some(last) = groups.last_mut() {
                    last.1.push(i);
                }
            }
            _ => {}
        }
    }
    for (sec, tasks) in groups {
        let first = rows.len();
        if g.cfg.compact && !tasks.is_empty() {
            let mut order: Vec<usize> = tasks.clone();
            order.sort_by_key(|i| {
                let k = ctask[i];
                (c.tasks[k].start.unwrap_or(i64::MIN), *i)
            });
            let mut timeline: Vec<i64> = Vec::new();
            for i in order {
                let k = ctask[&i];
                let (s, e) = (c.tasks[k].start.unwrap_or(i64::MIN), c.tasks[k].end.unwrap_or(i64::MIN));
                let j = timeline.iter().position(|t| s >= *t).unwrap_or(timeline.len());
                if j == timeline.len() {
                    timeline.push(e);
                } else {
                    timeline[j] = e;
                }
                task_row.insert(i, first + j);
            }
            for j in 0..timeline.len() {
                let t = tasks.iter().copied().find(|i| task_row[i] == first + j);
                rows.push(RowInfo { task: t, section: sec });
            }
        } else {
            for i in &tasks {
                task_row.insert(*i, rows.len());
                rows.push(RowInfo { task: Some(*i), section: sec });
            }
        }
        if rows.len() == first && sec.is_some() {
            rows.push(RowInfo { task: None, section: sec });
        }
        if let Some(s) = sec {
            section_rows.insert(s, (first, rows.len()));
        }
    }
    (rows, task_row, section_rows)
}

/// Compute the layout of `g`.
pub fn layout(g: &Gantt) -> Layout {
    let compiled = compile(g, g.today_ms());
    let cfg = &g.cfg;
    let (bar_h, gap) = (cfg.bar_height.max(4.0), cfg.bar_height.max(4.0) + cfg.bar_gap);
    let ctask: HashMap<usize, usize> = compiled.tasks.iter().enumerate().map(|(k, t)| (t.item, k)).collect();
    let (rows, task_row, section_rows) = assign_rows(g, &compiled, &ctask);
    let dom = domain(&compiled);
    let width = cfg.left_padding + PLOT_W + cfg.right_padding;
    let mut lay = Layout {
        compiled,
        domain: dom,
        task_row,
        ctask,
        section_rows,
        left: cfg.left_padding,
        width,
        height: 2.0 * cfg.top_padding + rows.len() as f64 * gap,
        gap,
        bar_h,
        top: cfg.top_padding,
        axis_y: cfg.top_padding + rows.len() as f64 * gap,
        rows,
        geom: Geometry::default(),
    };
    fill_rects(g, &mut lay);
    lay
}

fn fill_rects(g: &Gantt, lay: &mut Layout) {
    let mut rects: HashMap<ElementId, Rect> = HashMap::new();
    let vert_h = lay.rows.len() as f64 * lay.gap + lay.bar_h * 2.0;
    let mut chip = 0usize;
    for (i, item) in g.items.iter().enumerate() {
        match item {
            Item::Task(t) => {
                let Some(&k) = lay.ctask.get(&i) else { continue };
                let c = &lay.compiled.tasks[k];
                let r = if t.has_tag("vert") {
                    let x = c.start.map_or(lay.left, |s| lay.x_of(s));
                    Rect::new(x - VERT_HIT / 2.0, g.cfg.grid_start, x + VERT_HIT / 2.0, g.cfg.grid_start + vert_h)
                } else {
                    let row = lay.task_row.get(&i).copied().unwrap_or(0);
                    lay.bar_rect(c.start, c.end, c.bar_end(), row, t.has_tag("milestone"))
                };
                rects.insert(t.eid, r);
            }
            Item::Section(s) => {
                let (a, b) = lay.section_rows.get(&i).copied().unwrap_or((0, 0));
                let y0 = lay.row_y(a) - 2.0;
                let y1 = lay.row_y(b.max(a + 1)) - 2.0;
                rects.insert(s.eid, Rect::new(0.0, y0, lay.width - g.cfg.right_padding / 2.0, y1));
            }
            Item::Setting(s) if matches!(s.kind, SettingKind::Excludes | SettingKind::Includes) => {
                let x = lay.left + chip as f64 * (CHIP.0 + 10.0);
                let y = lay.axis_y + 45.0;
                rects.insert(s.eid, Rect::new(x, y, x + CHIP.0, y + CHIP.1));
                chip += 1;
            }
            _ => {}
        }
    }
    if chip > 0 {
        lay.height = lay.height.max(lay.axis_y + 45.0 + CHIP.1 + 10.0);
    }
    lay.geom = Geometry { rects, ..Geometry::default() };
}

/// The finest unit of a `dateFormat`, which a dragged date snaps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Granularity {
    /// Milliseconds.
    Milli,
    /// Seconds.
    Second,
    /// Minutes.
    Minute,
    /// Hours.
    Hour,
    /// Days.
    Day,
    /// Months.
    Month,
    /// Years.
    Year,
}

/// The granularity of `df` (days when it is empty or has no time token).
pub fn granularity(df: &str) -> Granularity {
    let toks: Vec<&str> = tokenize(df.trim())
        .into_iter()
        .filter_map(|p| match p {
            Piece::Tok(t) => Some(t),
            Piece::Lit(_) => None,
        })
        .collect();
    let has = |set: &[&str]| toks.iter().any(|t| set.contains(t));
    if has(&["S", "SS", "SSS", "x"]) {
        Granularity::Milli
    } else if has(&["s", "ss", "X"]) {
        Granularity::Second
    } else if has(&["m", "mm"]) {
        Granularity::Minute
    } else if has(&["H", "HH", "h", "hh", "k", "kk"]) {
        Granularity::Hour
    } else if has(&["D", "DD", "Do"]) || toks.is_empty() {
        Granularity::Day
    } else if has(&["M", "MM", "MMM", "MMMM"]) {
        Granularity::Month
    } else {
        Granularity::Year
    }
}

/// Round `t` to the nearest multiple of the granularity.
pub fn snap(t: i64, gr: Granularity) -> i64 {
    let step = |s: i64| ((t as f64 / s as f64).round() as i64).saturating_mul(s);
    match gr {
        Granularity::Milli => t,
        Granularity::Second => step(1000),
        Granularity::Minute => step(60_000),
        Granularity::Hour => step(3_600_000),
        Granularity::Day => step(MS_DAY),
        Granularity::Month | Granularity::Year => {
            let c = dates::to_civil(t);
            let (y, m) = (c.year, i64::from(c.month));
            let here = dates::days_from_civil(y, if gr == Granularity::Year { 1 } else { m }, 1) * MS_DAY;
            let (ny, nm) = if gr == Granularity::Year || m == 12 {
                (y + 1, 1)
            } else {
                (y, m + 1)
            };
            let next = dates::days_from_civil(ny, nm, 1) * MS_DAY;
            if t - here < next - t {
                here
            } else {
                next
            }
        }
    }
}

/// The text of instant `t` in the diagram's `dateFormat` (`YYYY-MM-DD` when it has none), if
/// reading it back gives the same instant.
pub fn date_text(g: &Gantt, t: i64) -> Option<String> {
    let df = g.date_format();
    let df = if df.trim().is_empty() { "YYYY-MM-DD".to_owned() } else { df.trim().to_owned() };
    let text = format(t, &df);
    (parse_strict(&text, &df, g.today_ms()) == Some(t)).then_some(text)
}

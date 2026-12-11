//! The model side of dragging a bar: `SetProperty drag_start` and `drag_end` carry a time shift
//! in milliseconds. A start moves only when it is a fixed date, an end resizes a duration or
//! moves a date; anything else is refused with a reason the status bar shows.

use super::compile::compile;
use super::dates::{parse_duration, MS_DAY};
use super::dayfmt::parse_strict;
use super::edits::{invalid, Res};
use super::layout::{date_text, granularity, snap};
use super::model::{ref_ids, Field, Gantt, Item};
use alp_core::model::{ModelError, PropValue};
use alp_core::ElementId;

fn shift_of(value: &PropValue) -> Res<i64> {
    match value {
        PropValue::Str(s) => s.parse().or_else(|_| invalid("not a time shift")),
        _ => invalid("not a time shift"),
    }
}

fn ordinal(g: &Gantt, id: ElementId) -> Option<usize> {
    g.tasks().position(|t| t.eid == id)
}

fn x_format(g: &Gantt) -> Res<()> {
    if matches!(g.date_format().trim(), "x" | "X") {
        return invalid("Dragging needs a date format other than X or x; change the time by editing its text.");
    }
    Ok(())
}

fn task_field(g: &mut Gantt, id: ElementId) -> Option<&mut super::model::Task> {
    g.items.iter_mut().find_map(|i| match i {
        Item::Task(t) if t.eid == id => Some(t),
        _ => None,
    })
}

/// Move the start by `dt` milliseconds (and a dated end with it).
pub(super) fn drag_start(g: &mut Gantt, id: ElementId, value: &PropValue) -> Res<()> {
    let dt = shift_of(value)?;
    x_format(g)?;
    let ord = ordinal(g, id).ok_or(ModelError::UnknownElement)?;
    let t = g.task(id).ok_or(ModelError::UnknownElement)?;
    match &t.start {
        None => return invalid(format!("\"{}\" starts when the previous task ends; give it a fixed start date in the inspector to move it.", t.name)),
        Some(s) if ref_ids(&s.text, "after").is_some() => {
            return invalid(format!("\"{}\" starts `{}`; change that to a fixed date in the inspector to move it.", t.name, s.text));
        }
        Some(_) => {}
    }
    let name = t.name.clone();
    let end_text = t.end.text.clone();
    let c = compile(g, g.today_ms());
    let Some(start) = c.tasks[ord].start else { return invalid(format!("\"{name}\" has no start date yet.")) };
    let new = snap(start.saturating_add(dt), granularity(&g.date_format()));
    if new == start {
        return Ok(());
    }
    let text = date_text(g, new).ok_or_else(|| ModelError::Invalid("That time cannot be written in the diagram's dateFormat.".to_owned()))?;
    let df = g.date_format();
    let shifted_end = parse_strict(&end_text, df.trim(), g.today_ms()).and_then(|e| date_text(g, e + (new - start)));
    let Some(t) = task_field(g, id) else { return Err(ModelError::UnknownElement) };
    if let Some(s) = &mut t.start {
        s.text = text;
    }
    if let Some(e) = shifted_end {
        t.end = Field::new(&e);
    }
    Ok(())
}

/// The end of the bar after setting the end text of task `id` to `end` (None: not computable).
fn bar_end_with(g: &Gantt, id: ElementId, end: &str) -> Option<i64> {
    let mut c = g.clone();
    task_field(&mut c, id)?.end = Field::new(end);
    let ord = ordinal(&c, id)?;
    compile(&c, c.today_ms()).tasks[ord].bar_end()
}

/// Resize so the bar ends `dt` milliseconds later (or earlier).
pub(super) fn drag_end(g: &mut Gantt, id: ElementId, value: &PropValue) -> Res<()> {
    let dt = shift_of(value)?;
    x_format(g)?;
    let ord = ordinal(g, id).ok_or(ModelError::UnknownElement)?;
    let t = g.task(id).ok_or(ModelError::UnknownElement)?;
    let (name, end_text, milestone) = (t.name.clone(), t.end.text.clone(), t.has_tag("milestone"));
    if ref_ids(&end_text, "until").is_some() {
        return invalid(format!("\"{name}\" ends `{end_text}`; change that in the inspector to resize it."));
    }
    let c = compile(g, g.today_ms());
    let (Some(start), Some(bar_end)) = (c.tasks[ord].start, c.tasks[ord].bar_end()) else {
        return invalid(format!("\"{name}\" has no dates yet."));
    };
    let target = bar_end.saturating_add(dt);
    let df = g.date_format();
    let new_text = if let Some(end) = parse_strict(&end_text, df.trim(), g.today_ms()) {
        let new = snap(end.saturating_add(dt), granularity(&df));
        if new == end {
            return Ok(());
        }
        date_text(g, new).ok_or_else(|| ModelError::Invalid("That time cannot be written in the diagram's dateFormat.".to_owned()))?
    } else if let Some((_, unit)) = parse_duration(&end_text) {
        let suffix: String = end_text.trim().chars().skip_while(|c| c.is_ascii_digit() || *c == '.').collect();
        let _ = unit;
        let approx = |n: i64| format!("{n}{suffix}");
        let per = match suffix.as_str() {
            "ms" => 1,
            "s" => 1000,
            "m" => 60_000,
            "h" => 3_600_000,
            "d" => MS_DAY,
            "w" => 7 * MS_DAY,
            "M" => 30 * MS_DAY,
            _ => 365 * MS_DAY,
        };
        let hi0 = ((target - start) / per).clamp(0, 100_000);
        let min = if milestone { 0 } else { 1 };
        // Smallest count whose bar reaches the target, then the nearer of it and its neighbour.
        let (mut lo, mut hi) = (min, hi0.max(min));
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match bar_end_with(g, id, &approx(mid)) {
                Some(e) if e >= target => hi = mid,
                _ => lo = mid + 1,
            }
        }
        let dist = |n: i64| bar_end_with(g, id, &approx(n)).map_or(i64::MAX, |e| (e - target).abs());
        let best = if lo > min && dist(lo - 1) < dist(lo) { lo - 1 } else { lo };
        if approx(best) == end_text.trim() {
            return Ok(());
        }
        approx(best)
    } else {
        return invalid(format!("The length of \"{name}\" (`{end_text}`) is not a duration; change it in the inspector."));
    };
    let Some(t) = task_field(g, id) else { return Err(ModelError::UnknownElement) };
    t.end = Field::new(&new_text);
    Ok(())
}

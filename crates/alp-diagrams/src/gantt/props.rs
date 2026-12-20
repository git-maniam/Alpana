//! Property edits of the Gantt model and the validation of the text a property may hold.

use super::dayfmt::parse_strict;
use super::dates::parse_duration;
use super::edits::{invalid, Res};
use super::model::{ref_ids, Field, Gantt, Item, Setting, SettingKind, Task, TAGS};
use super::parser;
use alp_core::model::{ModelError, PropValue};
use alp_core::ElementId;

/// Text that cannot appear in a field or value without changing how Mermaid reads the line.
pub fn check_field(s: &str) -> Res<()> {
    if s.contains([',', '#', ';', '\n', '\r']) {
        return invalid(format!("\"{s}\" cannot contain a comma, `#`, `;` or a line break."));
    }
    Ok(())
}

/// A value of a setting statement.
pub fn check_setting_value(s: &str) -> Res<()> {
    if s.trim().is_empty() || s.contains(['#', ';', '\n', '\r']) {
        return invalid("The value must be one line without `#` or `;`.");
    }
    Ok(())
}

/// A section name.
pub fn check_section_name(s: &str) -> Res<()> {
    if s.trim().is_empty() || s.contains(['\n', '\r']) {
        return invalid("A section name must be one non-empty line.");
    }
    Ok(())
}

/// A task name: it ends at the first colon, and must not read as another statement.
pub fn check_name(name: &str) -> Res<String> {
    let n = name.trim();
    if n.is_empty() {
        return invalid("A task needs a name.");
    }
    if n.contains([':', '\n', '\r']) {
        return invalid("A task name cannot contain a colon or a line break.");
    }
    if n.starts_with('%') {
        return invalid("A task name cannot start with `%` (that is a comment).");
    }
    if parser::starts_a_statement(&format!("{n} :1d")) {
        return invalid(format!("\"{n}\" would read as a Mermaid statement, not a task name."));
    }
    Ok(n.to_owned())
}

/// A task id: letters, digits, `_` and `-`, and not a tag.
pub fn valid_id(id: &str) -> Res<()> {
    if id.is_empty() || !id.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
        return invalid(format!("\"{id}\" is not a valid id (letters, digits, `_` and `-`)."));
    }
    if TAGS.contains(&id) {
        return invalid(format!("\"{id}\" is a task tag and cannot be an id."));
    }
    Ok(())
}

fn text_of(v: &PropValue) -> Option<&str> {
    match v {
        PropValue::Str(s) => Some(s.as_str()),
        PropValue::None => Some(""),
        _ => None,
    }
}

fn task_mut(g: &mut Gantt, id: ElementId) -> Option<&mut Task> {
    g.items.iter_mut().find_map(|i| match i {
        Item::Task(t) if t.eid == id => Some(t),
        _ => None,
    })
}

/// A start field: `after id [id ...]` naming existing tasks, or a date.
fn check_start(g: &Gantt, text: &str) -> Res<()> {
    check_field(text)?;
    if text.is_empty() {
        return invalid("The start cannot be empty.");
    }
    if let Some(ids) = ref_ids(text, "after") {
        for (id, _) in ids {
            if !g.tasks().any(|t| t.explicit_id() == Some(id)) {
                return invalid(format!("No task has the id `{id}`."));
            }
        }
    }
    Ok(())
}

/// An end field: `until id`, a date in the `dateFormat`, or a duration.
fn check_end(g: &Gantt, text: &str) -> Res<()> {
    check_field(text)?;
    if let Some(ids) = ref_ids(text, "until") {
        for (id, _) in ids {
            if !g.tasks().any(|t| t.explicit_id() == Some(id)) {
                return invalid(format!("No task has the id `{id}`."));
            }
        }
        return Ok(());
    }
    let df = g.date_format();
    if parse_strict(text, df.trim(), g.today_ms()).is_some() || parse_duration(text).is_some() {
        return Ok(());
    }
    invalid(format!("\"{text}\" is neither a date in the format `{}` nor a duration such as 3d, 12h or 2w.", df.trim()))
}

fn replace_refs(g: &mut Gantt, old: &str, new: &str) {
    for item in &mut g.items {
        let Item::Task(t) = item else { continue };
        let fix = |f: &mut Field, kw: &str| {
            if let Some(ids) = ref_ids(&f.text, kw) {
                if ids.iter().any(|(i, _)| *i == old) {
                    let list: Vec<&str> = ids.iter().map(|(i, _)| if *i == old { new } else { *i }).collect();
                    f.text = format!("{kw} {}", list.join(" "));
                }
            }
        };
        if let Some(s) = &mut t.start {
            fix(s, "after");
        }
        fix(&mut t.end, "until");
    }
}

fn referenced(g: &Gantt, id: &str, except: ElementId) -> Option<String> {
    g.tasks().filter(|t| t.eid != except).find_map(|t| {
        let hit = t.start.iter().chain(std::iter::once(&t.end)).any(|f| {
            ref_ids(&f.text, "after").into_iter().chain(ref_ids(&f.text, "until")).flatten().any(|(i, _)| i == id)
        });
        hit.then(|| t.name.clone())
    })
}

pub(super) fn set_property(g: &mut Gantt, id: ElementId, key: &str, value: &PropValue) -> Res<()> {
    let i = g.index_of(id).ok_or(ModelError::UnknownElement)?;
    match &g.items[i] {
        Item::Section(_) => {
            let Some(name) = text_of(value) else { return invalid("the label must be text") };
            if key != "label" {
                return invalid(format!("a section has no `{key}` property"));
            }
            check_section_name(name)?;
            if let Item::Section(s) = &mut g.items[i] {
                s.name = name.trim().to_owned();
            }
            Ok(())
        }
        Item::Setting(_) => set_rule(g, i, key, value),
        Item::Task(_) => set_task(g, id, key, value),
        Item::Verbatim(_) => Err(ModelError::UnknownElement),
    }
}

fn set_rule(g: &mut Gantt, i: usize, key: &str, value: &PropValue) -> Res<()> {
    let Item::Setting(s) = &mut g.items[i] else { return Err(ModelError::UnknownElement) };
    match key {
        "label" | "value" => {
            let Some(v) = text_of(value) else { return invalid("the value must be text") };
            check_setting_value(v)?;
            s.value = v.trim().to_owned();
            Ok(())
        }
        "mode" => {
            s.kind = match text_of(value) {
                Some("includes") => SettingKind::Includes,
                Some("excludes") => SettingKind::Excludes,
                _ => return invalid("mode is `excludes` or `includes`"),
            };
            Ok(())
        }
        _ => invalid(format!("a rule has no `{key}` property")),
    }
}

fn set_task(g: &mut Gantt, id: ElementId, key: &str, value: &PropValue) -> Res<()> {
    if TAGS.contains(&key) {
        let PropValue::Bool(on) = value else { return invalid(format!("`{key}` is a switch")) };
        let t = task_mut(g, id).ok_or(ModelError::UnknownElement)?;
        t.tags.retain(|f| f.text != key);
        if *on {
            t.tags.push(Field::new(key));
        }
        return Ok(());
    }
    match key {
        "drag_start" => return super::drag::drag_start(g, id, value),
        "drag_end" => return super::drag::drag_end(g, id, value),
        _ => {}
    }
    if let ("startDate" | "endDate", Some(day)) = (key, text_of(value)) {
        // The calendar gives ISO text; the statement keeps the diagram's own date format.
        let target = if key == "startDate" { "start" } else { "end" };
        let day = day.trim();
        if day.is_empty() {
            return set_task(g, id, target, &PropValue::Str(String::new()));
        }
        let ms = parse_strict(day, "YYYY-MM-DD", g.today_ms())
            .ok_or_else(|| ModelError::Invalid(format!("\"{day}\" is not a date (YYYY-MM-DD).")))?;
        let df = g.date_format();
        let df = if df.trim().is_empty() { "YYYY-MM-DD" } else { df.trim() };
        return set_task(g, id, target, &PropValue::Str(super::dayfmt::format(ms, df)));
    }
    match key {
        "label" => {
            let Some(name) = text_of(value) else { return invalid("the label must be text") };
            let name = check_name(name)?;
            task_mut(g, id).ok_or(ModelError::UnknownElement)?.name = name;
            Ok(())
        }
        "id" => {
            let Some(new) = text_of(value) else { return invalid("the id must be text") };
            let new = new.trim();
            let old = g.task(id).ok_or(ModelError::UnknownElement)?.explicit_id().map(str::to_owned);
            if old.as_deref().unwrap_or("") == new {
                return Ok(());
            }
            if new.is_empty() {
                if let Some(o) = &old {
                    if let Some(by) = referenced(g, o, id) {
                        return invalid(format!("Task \"{by}\" refers to `{o}`; change that first."));
                    }
                }
                task_mut(g, id).ok_or(ModelError::UnknownElement)?.id = None;
                return Ok(());
            }
            valid_id(new)?;
            if g.tasks().any(|t| t.eid != id && t.explicit_id() == Some(new)) {
                return invalid(format!("The id `{new}` is already used."));
            }
            if g.task(id).is_some_and(|t| t.start.is_none()) {
                return invalid("Give the task a start date before giving it an id.");
            }
            if let Some(o) = &old {
                replace_refs(g, o, new);
            }
            task_mut(g, id).ok_or(ModelError::UnknownElement)?.id = Some(Field::new(new));
            Ok(())
        }
        "start" => {
            let Some(text) = text_of(value) else { return invalid("the start must be text") };
            let text = text.trim().to_owned();
            if text.is_empty() {
                let t = g.task(id).ok_or(ModelError::UnknownElement)?;
                if t.id.is_some() {
                    return invalid("A task with an id needs a start. Remove the id first.");
                }
                task_mut(g, id).ok_or(ModelError::UnknownElement)?.start = None;
                return Ok(());
            }
            check_start(g, &text)?;
            let t = task_mut(g, id).ok_or(ModelError::UnknownElement)?;
            match &mut t.start {
                Some(s) => s.text = text,
                None => t.start = Some(Field::new(&text)),
            }
            Ok(())
        }
        "end" => {
            let Some(text) = text_of(value) else { return invalid("the end must be text") };
            let text = text.trim().to_owned();
            check_end(g, &text)?;
            task_mut(g, id).ok_or(ModelError::UnknownElement)?.end = Field::new(&text);
            Ok(())
        }
        _ => invalid(format!("a task has no `{key}` property")),
    }
}

pub(super) fn set_diagram_property(g: &mut Gantt, key: &str, value: &PropValue) -> Res<()> {
    let kind = SettingKind::from_prop(key).ok_or_else(|| ModelError::Invalid(format!("no diagram property `{key}`")))?;
    if matches!(kind, SettingKind::Excludes | SettingKind::Includes) {
        return invalid("Exclusion rules are elements, not a diagram property.");
    }
    let remove = |g: &mut Gantt| g.items.retain(|i| !matches!(i, Item::Setting(s) if s.kind == kind));
    if kind.is_flag() {
        let PropValue::Bool(on) = value else { return invalid(format!("`{key}` is a switch")) };
        remove(g);
        if *on {
            insert_setting(g, kind, String::new());
        }
        return Ok(());
    }
    match value {
        PropValue::None => {
            remove(g);
            Ok(())
        }
        PropValue::Str(s) => {
            let s = s.trim();
            check_setting_value(s)?;
            if kind == SettingKind::Weekday && super::axis::weekday_number(&s.to_lowercase()).is_none() {
                return invalid("weekday is a day name such as monday");
            }
            if kind == SettingKind::Weekend && !["friday", "saturday"].contains(&s.to_lowercase().as_str()) {
                return invalid("weekend is friday or saturday");
            }
            let v = if matches!(kind, SettingKind::Weekday | SettingKind::Weekend) { s.to_lowercase() } else { s.to_owned() };
            match g.items.iter_mut().rev().find_map(|i| match i {
                Item::Setting(x) if x.kind == kind => Some(x),
                _ => None,
            }) {
                Some(x) => x.value = v,
                None => insert_setting(g, kind, v),
            }
            Ok(())
        }
        _ => invalid(format!("`{key}` must be text")),
    }
}

fn insert_setting(g: &mut Gantt, kind: SettingKind, value: String) {
    let eid = ElementId(0);
    let seq = g.bump_seq();
    let at = g.items.iter().rposition(|i| matches!(i, Item::Setting(_))).map_or(0, |p| p + 1);
    g.items.insert(at, Item::Setting(Setting { eid, seq, kind, value, stmt: 0..0, value_span: 0..0 }));
}

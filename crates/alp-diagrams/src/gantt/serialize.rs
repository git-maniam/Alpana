//! The canonical Gantt serializer (spec §10.2).
//!
//! Order: `gantt`, then the settings (title, accessibility statements, dateFormat, axisFormat,
//! tickInterval, weekday, weekend, inclusiveEndDates, topAxis, every excludes, every includes,
//! todayMarker), then sections, tasks and `click` statements in source order. Settings do not
//! depend on their position in Mermaid, so they are written first; a scalar setting written
//! twice keeps its last value. A section indents its tasks one more level.

use super::model::{Gantt, Item, Section, Setting, SettingKind, Task, Verbatim};
use alp_core::model::SerializeStyle;

/// The line of a setting: `keyword value`.
pub fn setting_line(s: &Setting) -> String {
    if s.kind.is_flag() {
        s.kind.keyword().to_owned()
    } else {
        format!("{} {}", s.kind.keyword(), s.value)
    }
}

/// The line of a section.
pub fn section_line(s: &Section) -> String {
    format!("section {}", s.name)
}

/// The line of a task: `name :tags, id, start, end`.
pub fn task_line(t: &Task) -> String {
    format!("{} :{}", t.name, t.field_texts().join(", "))
}

/// Statements kept verbatim, one string per line (continuation lines keep their own indent).
pub fn verbatim_lines(v: &Verbatim, indent: &str) -> Vec<String> {
    v.lines.iter().enumerate().map(|(i, l)| if i == 0 { format!("{indent}{l}") } else { format!("{indent}    {l}") }).collect()
}

/// Settings in canonical order: scalars once (the last one), `excludes`/`includes` all.
pub fn canonical_settings(g: &Gantt) -> Vec<&Setting> {
    let mut out = Vec::new();
    for kind in SettingKind::CANONICAL {
        if matches!(kind, SettingKind::Excludes | SettingKind::Includes) {
            out.extend(g.items.iter().filter_map(|i| match i {
                Item::Setting(s) if s.kind == kind => Some(s),
                _ => None,
            }));
        } else if let Some(s) = g.setting(kind) {
            out.push(s);
        }
    }
    out
}

/// The canonical body text.
pub fn serialize(g: &Gantt, style: &SerializeStyle) -> String {
    let ind = " ".repeat(style.indent);
    let mut out = String::from("gantt\n");
    let mut push = |indent: &str, line: &str| {
        out.push_str(indent);
        out.push_str(line);
        out.push('\n');
    };
    let settings = canonical_settings(g);
    for s in settings.iter().filter(|s| s.kind == SettingKind::Title) {
        push(&ind, &setting_line(s));
    }
    for i in &g.items {
        if let Item::Verbatim(v) = i {
            if !v.is_click {
                for l in verbatim_lines(v, &ind) {
                    push("", &l);
                }
            }
        }
    }
    for s in settings.iter().filter(|s| s.kind != SettingKind::Title) {
        push(&ind, &setting_line(s));
    }
    let mut in_section = false;
    for i in &g.items {
        match i {
            Item::Section(s) => {
                in_section = true;
                push(&ind, &section_line(s));
            }
            Item::Task(t) => {
                let indent = if in_section { ind.repeat(2) } else { ind.clone() };
                push(&indent, &task_line(t));
            }
            Item::Verbatim(v) if v.is_click => {
                for l in verbatim_lines(v, &ind) {
                    push("", &l);
                }
            }
            _ => {}
        }
    }
    out
}

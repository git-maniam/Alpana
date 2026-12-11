//! `DiagramModel::apply` for Gantt: structural commands (add, remove, reorder, reparent,
//! connect) on the model. Property edits live in [`super::props`].
//!
//! Every command is atomic: it runs on a copy, and the copy replaces the model only when it
//! produces no new error diagnostic (a bad date, a cycle) that the model did not have before.
//!
//! Slot props of `AddElement` (written by `slot_command`): `before` (`Int`: the element id the
//! new item goes in front of), `start` and `end` (text), `milestone`/`vert` (`Bool`).

use super::compile;
use super::dayfmt::{format, tokenize, Piece};
use super::model::{Field, Gantt, Item, Section, Setting, SettingKind, Task, TAGS};
use super::props;
use alp_core::model::{ElementKind, ModelCommand, ModelError, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::ident::fresh_id;
use alp_mermaid_common::Severity;

pub(super) type Res<T> = Result<T, ModelError>;

pub(super) fn invalid<T>(msg: impl Into<String>) -> Res<T> {
    Err(ModelError::Invalid(msg.into()))
}

fn error_messages(g: &Gantt) -> Vec<String> {
    compile::validate(g)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message)
        .collect()
}

/// Apply `cmd` to `g`; on error `g` is unchanged.
pub fn apply(g: &mut Gantt, cmd: &ModelCommand) -> Res<()> {
    let before = error_messages(g);
    let mut c = g.clone();
    run(&mut c, cmd)?;
    let after = error_messages(&c);
    if let Some(new) = after.iter().find(|m| !before.contains(m)) {
        return invalid(new.clone());
    }
    *g = c;
    Ok(())
}

fn run(g: &mut Gantt, cmd: &ModelCommand) -> Res<()> {
    match cmd {
        ModelCommand::AddElement { kind, id_hint, props, parent } => add(g, kind, id_hint.as_deref(), props, *parent),
        ModelCommand::RemoveElements { ids, keep_children } => remove(g, ids, *keep_children),
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                props::set_property(g, *id, key, value)?;
            }
            Ok(())
        }
        ModelCommand::SetDiagramProperty { key, value } => props::set_diagram_property(g, key, value),
        ModelCommand::Connect { from, to, .. } => connect(g, *from, *to),
        ModelCommand::Reorder { id, before } => reorder(g, *id, *before),
        ModelCommand::Reparent { ids, parent } => {
            for id in ids {
                reparent(g, *id, *parent)?;
            }
            Ok(())
        }
        ModelCommand::Batch(cmds) => {
            for c in cmds {
                run(g, c)?;
            }
            Ok(())
        }
        ModelCommand::Reconnect { .. } => Err(ModelError::Unsupported),
    }
}

/// The default length of a new task for a `dateFormat`.
pub fn default_duration(df: &str) -> &'static str {
    let toks: Vec<&str> = tokenize(df.trim())
        .into_iter()
        .filter_map(|p| match p {
            Piece::Tok(t) => Some(t),
            Piece::Lit(_) => None,
        })
        .collect();
    let any = |set: &[&str]| toks.iter().any(|t| set.contains(t));
    if any(&["D", "DD", "Do", "M", "MM", "MMM", "MMMM", "YYYY", "YY", "X", "x"]) || toks.is_empty() {
        "3d"
    } else if any(&["H", "HH", "h", "hh", "k", "kk"]) {
        "1h"
    } else {
        "10m"
    }
}

/// Today formatted with the diagram's `dateFormat` (`YYYY-MM-DD` when it has none).
pub fn today_text(g: &Gantt) -> String {
    let df = g.date_format();
    let df = if df.trim().is_empty() { "YYYY-MM-DD" } else { df.trim() };
    format(g.today_ms(), df)
}

/// Ids the new task must avoid: tags, reference words and every id in use.
pub fn fresh_task_id(g: &Gantt) -> String {
    let taken = |s: &str| g.tasks().any(|t| t.explicit_id() == Some(s));
    fresh_id("t", &taken, &["after", "until", "task"])
}

fn name_of(props: &[(String, PropValue)], default: &str) -> Res<String> {
    match props.iter().find(|(k, _)| k == "label") {
        Some((_, PropValue::Str(s))) => Ok(s.clone()),
        Some(_) => invalid("the label must be text"),
        None => Ok(default.to_owned()),
    }
}

fn prop_str<'a>(props: &'a [(String, PropValue)], key: &str) -> Option<&'a str> {
    props.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.as_str())
}

fn prop_bool(props: &[(String, PropValue)], key: &str) -> bool {
    props.iter().any(|(k, v)| k == key && *v == PropValue::Bool(true))
}

/// The item index a new item goes at: in front of `before`, at the end of section `parent`, or
/// after the last statement of the body.
pub(super) fn insert_index(g: &Gantt, before: Option<ElementId>, parent: Option<ElementId>) -> Res<usize> {
    if let Some(b) = before {
        let i = g.index_of(b).ok_or(ModelError::UnknownElement)?;
        return match g.items[i] {
            Item::Task(_) | Item::Section(_) => Ok(i),
            _ => invalid("an item can only go in front of a task or a section"),
        };
    }
    if let Some(p) = parent {
        let i = g.index_of(p).ok_or(ModelError::UnknownElement)?;
        if !matches!(g.items[i], Item::Section(_)) {
            return invalid("only a section can contain tasks");
        }
        return Ok(g.section_block(i).end);
    }
    Ok(g.items.iter().rposition(|i| matches!(i, Item::Task(_) | Item::Section(_))).map_or(g.items.len(), |p| p + 1))
}

fn add(g: &mut Gantt, kind: &ElementKind, id_hint: Option<&str>, props: &[(String, PropValue)], parent: Option<ElementId>) -> Res<()> {
    let before = props.iter().find(|(k, _)| k == "before").and_then(|(_, v)| match v {
        PropValue::Int(n) => u64::try_from(*n).ok().map(ElementId),
        _ => None,
    });
    let eid = ElementId(g.max_eid() + 1);
    let seq = g.bump_seq();
    match kind.0.as_str() {
        "task" => {
            let at = insert_index(g, before, parent)?;
            let mut t = Task::new("");
            t.name = props::check_name(&name_of(props, "New task")?)?;
            t.eid = eid;
            t.seq = seq;
            for tag in TAGS {
                if prop_bool(props, tag) {
                    t.tags.push(Field::new(tag));
                }
            }
            let milestone = t.has_tag("milestone");
            t.end = Field::new(prop_str(props, "end").unwrap_or(if milestone { "0d" } else { default_duration(&g.date_format()) }));
            let has_prev = g.items[..at].iter().any(|i| matches!(i, Item::Task(_)));
            if let Some(s) = prop_str(props, "start") {
                t.start = Some(Field::new(s));
            } else if !has_prev {
                t.start = Some(Field::new(&today_text(g)));
            }
            if let (Some(hint), Some(_)) = (id_hint, &t.start) {
                if props::valid_id(hint).is_ok() && !g.tasks().any(|o| o.explicit_id() == Some(hint)) {
                    t.id = Some(Field::new(hint));
                }
            }
            props::check_field(&t.end.text)?;
            if let Some(s) = &t.start {
                props::check_field(&s.text)?;
            }
            g.items.insert(at, Item::Task(t));
        }
        "section" => {
            let at = insert_index(g, before, None)?;
            let name = name_of(props, "New section")?;
            props::check_section_name(&name)?;
            g.items.insert(at, Item::Section(Section { eid, seq, name, stmt: 0..0, name_span: 0..0 }));
        }
        "rule" => {
            let mode = match prop_str(props, "mode") {
                Some("includes") => SettingKind::Includes,
                _ => SettingKind::Excludes,
            };
            let value = match props.iter().find(|(k, _)| k == "label" || k == "value") {
                Some((_, PropValue::Str(s))) => s.trim().to_owned(),
                _ => "weekends".to_owned(),
            };
            props::check_setting_value(&value)?;
            let at = g.items.iter().rposition(|i| matches!(i, Item::Setting(_))).map_or(0, |p| p + 1);
            g.items.insert(at, Item::Setting(Setting { eid, seq, kind: mode, value, stmt: 0..0, value_span: 0..0 }));
        }
        other => return invalid(format!("a Gantt diagram has no `{other}` element")),
    }
    Ok(())
}

fn refs_of(t: &Task) -> Vec<String> {
    let mut out = Vec::new();
    for (f, kw) in t.start.iter().map(|f| (f, "after")).chain(std::iter::once((&t.end, "until"))) {
        if let Some(ids) = super::model::ref_ids(&f.text, kw) {
            out.extend(ids.into_iter().map(|(i, _)| i.to_owned()));
        }
    }
    out
}

fn remove(g: &mut Gantt, ids: &[ElementId], keep_children: bool) -> Res<()> {
    let mut gone: Vec<usize> = Vec::new();
    for id in ids {
        let i = g.index_of(*id).ok_or(ModelError::UnknownElement)?;
        match &g.items[i] {
            Item::Section(_) if !keep_children => gone.extend(g.section_block(i)),
            _ => gone.push(i),
        }
    }
    gone.sort_unstable();
    gone.dedup();
    // A task other tasks still depend on cannot go.
    let removed: Vec<String> = gone
        .iter()
        .filter_map(|i| match &g.items[*i] {
            Item::Task(t) => t.explicit_id().map(str::to_owned),
            _ => None,
        })
        .collect();
    for (n, item) in g.items.iter().enumerate() {
        if let (Item::Task(t), false) = (item, gone.contains(&n)) {
            if let Some(r) = refs_of(t).into_iter().find(|r| removed.contains(r)) {
                return invalid(format!("Task \"{}\" starts or ends relative to `{r}`; remove that dependency first.", t.name));
            }
        }
    }
    for i in gone.into_iter().rev() {
        g.items.remove(i);
    }
    Ok(())
}

fn connect(g: &mut Gantt, from: ElementId, to: ElementId) -> Res<()> {
    if from == to {
        return invalid("A task cannot depend on itself.");
    }
    let (Some(fi), Some(ti)) = (g.index_of(from), g.index_of(to)) else {
        return Err(ModelError::UnknownElement);
    };
    let (Item::Task(f), Item::Task(_)) = (&g.items[fi], &g.items[ti]) else {
        return invalid("Only tasks can depend on each other.");
    };
    let fid = match f.explicit_id() {
        Some(id) => id.to_owned(),
        None if f.start.is_some() => {
            let id = fresh_task_id(g);
            let Item::Task(f) = &mut g.items[fi] else { return Err(ModelError::UnknownElement) };
            f.id = Some(Field::new(&id));
            id
        }
        None => {
            return invalid(format!("Task \"{}\" starts when the previous task ends. Give it a start date before another task can follow it.", f.name));
        }
    };
    let Item::Task(t) = &g.items[ti] else { return Err(ModelError::UnknownElement) };
    let mut fields: Vec<String> = Vec::new();
    if let Some(s) = &t.start {
        if let Some(ids) = super::model::ref_ids(&s.text, "after") {
            fields.extend(ids.into_iter().map(|(i, _)| i.to_owned()));
        }
    }
    if !fields.contains(&fid) {
        fields.push(fid);
    }
    let text = format!("after {}", fields.join(" "));
    let Item::Task(t) = &mut g.items[ti] else { return Err(ModelError::UnknownElement) };
    match &mut t.start {
        Some(s) => s.text = text,
        None => t.start = Some(Field::new(&text)),
    }
    Ok(())
}

fn reorder(g: &mut Gantt, id: ElementId, before: Option<ElementId>) -> Res<()> {
    let i = g.index_of(id).ok_or(ModelError::UnknownElement)?;
    let block = match &g.items[i] {
        Item::Task(_) => i..i + 1,
        Item::Section(_) => g.section_block(i),
        _ => return invalid("only tasks and sections can be moved"),
    };
    let is_section = matches!(g.items[i], Item::Section(_));
    let target = match before {
        Some(b) => {
            let t = g.index_of(b).ok_or(ModelError::UnknownElement)?;
            if block.contains(&t) {
                return Ok(());
            }
            match (&g.items[t], is_section) {
                (Item::Section(_), _) | (Item::Task(_), false) => t,
                _ => return invalid("a section goes in front of another section"),
            }
        }
        None => g.items.iter().rposition(|i| matches!(i, Item::Task(_) | Item::Section(_))).map_or(g.items.len(), |p| p + 1),
    };
    let moved: Vec<Item> = g.items.drain(block.clone()).collect();
    let at = if target >= block.end { target - moved.len() } else { target };
    for (k, item) in moved.into_iter().enumerate() {
        g.items.insert(at + k, item);
    }
    Ok(())
}

fn reparent(g: &mut Gantt, id: ElementId, parent: Option<ElementId>) -> Res<()> {
    let i = g.index_of(id).ok_or(ModelError::UnknownElement)?;
    if !matches!(g.items[i], Item::Task(_)) {
        return invalid("only tasks can change section");
    }
    match parent {
        Some(p) => {
            let s = g.index_of(p).ok_or(ModelError::UnknownElement)?;
            let end = g.section_block(s).end;
            let next = g.items.get(end).and_then(Gantt::eid_of);
            reorder(g, id, next.filter(|n| *n != id))
        }
        None => {
            let first = g.items.iter().find_map(|i| match i {
                Item::Section(s) => Some(s.eid),
                _ => None,
            });
            reorder(g, id, first)
        }
    }
}

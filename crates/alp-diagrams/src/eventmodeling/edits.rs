//! `DiagramModel::apply` for Event Modeling: every command the palette, the inspector and the
//! canvas can produce, applied to the model (the semantic half of verification; the planner in
//! [`super::plan`] makes the matching text edits).
//!
//! `apply` is atomic: it works on a clone and swaps it in on success. Spans in the model are
//! stale after a command; only the structure is kept valid.
//!
//! Slot props of `AddElement { kind: "frame" }`: `index` (insert before the frame at that
//! position of the timeline; the end when absent or too large). Every other prop is a property
//! key of the new frame.

use super::model::{frame_keyword, DataSpans};
use super::model::{DataBlock, EventModeling, Frame, Inline, RefSite};
use super::syntax::{
    is_entity, is_frame_number, is_name, join_entity, FrameType, DATA_TYPES, KEYWORDS,
};
use alp_core::model::{EdgeEnd, ModelCommand, ModelError, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::ident::fresh_id;

type Res<T = ()> = Result<T, ModelError>;

fn invalid<T>(msg: impl Into<String>) -> Res<T> {
    Err(ModelError::Invalid(msg.into()))
}

/// Entry point used by the model.
pub(super) fn apply(m: &mut EventModeling, cmd: &ModelCommand) -> Res {
    let mut work = m.clone();
    // Batches are flattened with a stack: no recursion on their depth.
    let mut stack: Vec<&ModelCommand> = vec![cmd];
    let mut flat: Vec<&ModelCommand> = Vec::new();
    while let Some(c) = stack.pop() {
        match c {
            ModelCommand::Batch(v) => stack.extend(v.iter().rev()),
            other => flat.push(other),
        }
    }
    for c in flat {
        apply_one(&mut work, c)?;
    }
    *m = work;
    Ok(())
}

fn apply_one(m: &mut EventModeling, cmd: &ModelCommand) -> Res {
    match cmd {
        ModelCommand::AddElement {
            kind,
            props,
            parent,
            ..
        } => {
            if parent.is_some() {
                return invalid("Nothing in an Event Modeling diagram contains other elements.");
            }
            match kind.0.as_str() {
                "frame" => add_frame(m, props),
                "data" => add_data(m, props),
                _ => Err(ModelError::Unsupported),
            }
        }
        ModelCommand::RemoveElements { ids, .. } => remove(m, ids),
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                set_property(m, *id, key, value)?;
            }
            Ok(())
        }
        ModelCommand::Connect { from, to, .. } => connect(m, *from, *to),
        ModelCommand::Reconnect { edge, end, to } => reconnect(m, *edge, *end, *to),
        ModelCommand::Reorder { id, before } => reorder(m, *id, *before),
        ModelCommand::SetDiagramProperty { key, value } if key == "notation" => {
            let relaxed = match value.as_str() {
                Some("relaxed") => true,
                Some("compact") | None => false,
                _ => return invalid("The notation is compact or relaxed."),
            };
            m.relaxed = relaxed;
            for f in &mut m.frames {
                f.kw = frame_keyword(f.reset(), relaxed).to_owned();
                f.ty_word = f.ty.word(relaxed).to_owned();
            }
            Ok(())
        }
        _ => Err(ModelError::Unsupported),
    }
}

// ---- values -----------------------------------------------------------------------------------

fn text_of(v: &PropValue) -> Res<&str> {
    match v {
        PropValue::Str(s) => Ok(s.as_str()),
        PropValue::None => Ok(""),
        _ => invalid("This property takes text."),
    }
}

fn bool_of(v: &PropValue) -> Res<bool> {
    match v {
        PropValue::Bool(b) => Ok(*b),
        PropValue::Str(s) if s == "true" => Ok(true),
        PropValue::Str(s) if s == "false" => Ok(false),
        PropValue::None => Ok(false),
        _ => invalid("This property is on or off."),
    }
}

/// An entity from what the user typed: words joined in camel case, so `Add item` is `AddItem`.
pub(super) fn entity_from_label(s: &str) -> Res<String> {
    let mut out = String::new();
    for (i, w) in s.split_whitespace().enumerate() {
        if i == 0 {
            out.push_str(w);
        } else {
            let mut cs = w.chars();
            if let Some(c) = cs.next() {
                out.extend(c.to_uppercase());
                out.push_str(cs.as_str());
            }
        }
    }
    if is_entity(&out) {
        Ok(out)
    } else {
        invalid("An entity is letters, digits and `_` (not starting with a digit, not a keyword), optionally `Namespace.Name`.")
    }
}

fn name_from(s: &str, what: &str) -> Res<String> {
    let t = s.trim();
    if is_name(t) {
        Ok(t.to_owned())
    } else {
        invalid(format!(
            "A {what} is letters, digits and `_`, not starting with a digit and not a keyword."
        ))
    }
}

/// Inline data: `{…}`, `"…"` or `'…'` on one line.
fn inline_value(s: &str) -> Res<String> {
    let t = s.trim();
    let ok = !t.contains(['\n', '\r'])
        && t.len() >= 2
        && ((t.starts_with('{') && t.ends_with('}'))
            || (t.starts_with('"') && t.ends_with('"'))
            || (t.starts_with('\'') && t.ends_with('\'')));
    if ok {
        Ok(t.to_owned())
    } else {
        invalid("Inline data is `{ … }`, `\"…\"` or `'…'` on one line; use a data block for more.")
    }
}

fn data_type(s: &str) -> Res<Option<String>> {
    let t = s.trim();
    if t.is_empty() {
        Ok(None)
    } else if DATA_TYPES.contains(&t) {
        Ok(Some(t.to_owned()))
    } else {
        invalid("A data type is json, jsobj, figma, salt, uri, md, html or text.")
    }
}

/// A block body: lines as written; no line may start with `}` followed by a blank or the end.
fn body_value(s: &str) -> Res<String> {
    let s = s.replace("\r\n", "\n").trim_end_matches('\n').to_owned();
    let closes = |l: &str| l.strip_prefix('}').is_some_and(|r| r.is_empty() || r.starts_with([' ', '\t', '\r']));
    if s.split('\n').any(closes) {
        return invalid("A line of a data block must not start with `}`: it would end the block.");
    }
    Ok(s)
}

fn frame_id(m: &EventModeling, id: ElementId) -> Res<usize> {
    m.frame_index(id).ok_or(ModelError::UnknownElement)
}

/// Whether a frame's words are long (`timeframe`, `command`): its own keyword decides, then its
/// type word, then the notation of the file.
fn long_words(m: &EventModeling, f: &Frame) -> bool {
    if f.kw == "timeframe" || f.kw == "resetframe" {
        return true;
    }
    if f.kw == "tf" || f.kw == "rf" {
        return false;
    }
    m.relaxed
}

fn type_word(m: &EventModeling, f: &Frame, ty: FrameType) -> &'static str {
    let long = if f.ty_word == f.ty.long() && f.ty.long() != f.ty.compact() {
        true
    } else if f.ty_word == f.ty.compact() && f.ty.long() != f.ty.compact() {
        false
    } else {
        long_words(m, f)
    };
    ty.word(long)
}

// ---- add ---------------------------------------------------------------------------------------

fn unique_entity(m: &EventModeling, base: &str) -> String {
    let taken = |c: &str| m.frames.iter().any(|f| f.name() == c);
    if !taken(base) {
        return base.to_owned();
    }
    (2..100_000)
        .map(|n| format!("{base}{n}"))
        .find(|c| !taken(c))
        .unwrap_or_else(|| base.to_owned())
}

fn add_frame(m: &mut EventModeling, props: &[(String, PropValue)]) -> Res {
    let (mut ty, mut reset) = (FrameType::Event, false);
    let (mut label, mut name, mut ns): (Option<String>, Option<String>, Option<String>) =
        (None, None, None);
    let (mut number, mut index) = (None, None);
    let (mut data, mut dty, mut dref) = (None, None, None);
    for (k, v) in props {
        match k.as_str() {
            "type" => {
                ty = FrameType::parse(text_of(v)?)
                    .ok_or_else(|| ModelError::Invalid("A frame type is ui, pcr, cmd, rmo or evt.".into()))?;
            }
            "reset" => reset = bool_of(v)?,
            "label" => label = Some(entity_from_label(text_of(v)?)?),
            "entity" => name = Some(entity_from_label(text_of(v)?)?),
            "namespace" => {
                let t = text_of(v)?;
                ns = (!t.trim().is_empty()).then(|| name_from(t, "namespace")).transpose()?;
            }
            "number" => {
                let t = text_of(v)?.trim().to_owned();
                number = (!t.is_empty()).then_some(t);
            }
            "index" => {
                index = match v {
                    PropValue::Int(i) => Some((*i).max(0) as usize),
                    _ => None,
                };
            }
            "data" => {
                let t = text_of(v)?;
                data = (!t.trim().is_empty()).then(|| inline_value(t)).transpose()?;
            }
            "data_type" => dty = data_type(text_of(v)?)?,
            "data_ref" => {
                let t = text_of(v)?;
                dref = (!t.trim().is_empty()).then(|| name_from(t, "data name")).transpose()?;
            }
            _ => {}
        }
    }
    let base = label.or(name);
    let entity = match base {
        Some(b) if b.contains('.') => b,
        Some(b) => join_entity(ns.as_deref(), &b),
        None => join_entity(ns.as_deref(), &unique_entity(m, ty.default_entity())),
    };
    let number = match number {
        Some(n) if is_frame_number(&n) && m.frame_by_number(&n).is_none() => n,
        _ => m
            .next_number()
            .ok_or_else(|| ModelError::Invalid("All 999 frame numbers are used.".into()))?,
    };
    let eid = m.fresh_eid();
    let mut f = Frame::new(eid, &number, ty, &entity, reset, m.relaxed);
    f.data_ref = dref.map(|n| super::model::DataRef {
        name: n,
        span: 0..0,
        name_span: 0..0,
    });
    if let Some(v) = data {
        f.inline = Some(Inline {
            ty: dty,
            value: v,
            span: 0..0,
            ty_span: None,
            value_span: 0..0,
        });
    }
    let at = index.map_or(m.frames.len(), |i| i.min(m.frames.len()));
    m.frames.insert(at, f);
    Ok(())
}

fn add_data(m: &mut EventModeling, props: &[(String, PropValue)]) -> Res {
    let (mut name, mut ty, mut body) = (None, None, None);
    for (k, v) in props {
        match k.as_str() {
            "label" | "name" => name = Some(name_from(text_of(v)?, "data name")?),
            "data_type" => ty = data_type(text_of(v)?)?,
            "body" => body = Some(body_value(text_of(v)?)?),
            _ => {}
        }
    }
    let taken = |c: &str| m.data.iter().any(|d| d.name == c);
    let name = match name {
        Some(n) if !taken(&n) => n,
        Some(n) => (2..100_000)
            .map(|i| format!("{n}{i}"))
            .find(|c| !taken(c))
            .unwrap_or(n),
        None => fresh_id("Data", &taken, KEYWORDS),
    };
    let eid = m.fresh_eid();
    m.data.push(DataBlock {
        eid,
        name,
        ty,
        body: body.unwrap_or_else(|| "  key: value".to_owned()),
        spans: DataSpans::default(),
    });
    Ok(())
}

// ---- remove ------------------------------------------------------------------------------------

fn remove(m: &mut EventModeling, ids: &[ElementId]) -> Res {
    let mut gone_frames: Vec<usize> = Vec::new();
    let mut gone_refs: Vec<ElementId> = Vec::new();
    let mut gone_data: Vec<usize> = Vec::new();
    for id in ids {
        if let Some(i) = m.frame_index(*id) {
            gone_frames.push(i);
        } else if m.ref_index(*id).is_some() {
            gone_refs.push(*id);
        } else if let Some(i) = m.data_index(*id) {
            gone_data.push(i);
        } else {
            return Err(ModelError::UnknownElement);
        }
    }
    let numbers: Vec<String> = gone_frames.iter().map(|i| m.frames[*i].number.clone()).collect();
    let names: Vec<String> = gone_data.iter().map(|i| m.data[*i].name.clone()).collect();
    let mut keep = 0;
    m.frames.retain(|_| {
        keep += 1;
        !gone_frames.contains(&(keep - 1))
    });
    let mut keep = 0;
    m.data.retain(|_| {
        keep += 1;
        !gone_data.contains(&(keep - 1))
    });
    let still_numbered: Vec<String> = m.frames.iter().map(|f| f.number.clone()).collect();
    let still_named: Vec<String> = m.data.iter().map(|d| d.name.clone()).collect();
    for f in &mut m.frames {
        f.refs.retain(|r| {
            !gone_refs.contains(&r.eid)
                && !(numbers.contains(&r.number) && !still_numbered.contains(&r.number))
        });
        if f
            .data_ref
            .as_ref()
            .is_some_and(|d| names.contains(&d.name) && !still_named.contains(&d.name))
        {
            f.data_ref = None;
        }
    }
    Ok(())
}

// ---- properties --------------------------------------------------------------------------------

fn set_property(m: &mut EventModeling, id: ElementId, key: &str, v: &PropValue) -> Res {
    if let Some(i) = m.frame_index(id) {
        return set_frame(m, i, key, v);
    }
    if let Some(i) = m.data_index(id) {
        return set_data(m, i, key, v);
    }
    if m.ref_index(id).is_some() {
        return Err(ModelError::Unsupported);
    }
    Err(ModelError::UnknownElement)
}

fn set_frame(m: &mut EventModeling, i: usize, key: &str, v: &PropValue) -> Res {
    match key {
        "number" => {
            let new = text_of(v)?.trim().to_owned();
            if !is_frame_number(&new) {
                return invalid("A frame number is one to three digits.");
            }
            let old = m.frames[i].number.clone();
            if old == new {
                return Ok(());
            }
            if m.frame_by_number(&new).is_some() {
                return invalid(format!("Frame number {new} is already used."));
            }
            m.frames[i].number = new.clone();
            for f in &mut m.frames {
                for r in f.refs.iter_mut().filter(|r| r.number == old) {
                    r.number = new.clone();
                }
            }
            for p in &mut m.other {
                if let Some((n, _)) = p.frame_ref.as_mut().filter(|(n, _)| *n == old) {
                    *n = new.clone();
                    if let Some(first) = p.lines.first_mut() {
                        *first = renumber_line(first, &new);
                    }
                }
            }
            Ok(())
        }
        "type" => {
            let ty = FrameType::parse(text_of(v)?)
                .ok_or_else(|| ModelError::Invalid("A frame type is ui, pcr, cmd, rmo or evt.".into()))?;
            let word = type_word(m, &m.frames[i], ty).to_owned();
            let f = &mut m.frames[i];
            f.ty = ty;
            f.ty_word = word;
            Ok(())
        }
        "reset" => {
            let reset = bool_of(v)?;
            let long = long_words(m, &m.frames[i]);
            m.frames[i].kw = frame_keyword(reset, long).to_owned();
            Ok(())
        }
        "label" => {
            m.frames[i].entity = entity_from_label(text_of(v)?)?;
            Ok(())
        }
        "entity" => {
            let name = entity_from_label(text_of(v)?)?;
            let ns = m.frames[i].namespace().map(str::to_owned);
            m.frames[i].entity = if name.contains('.') {
                name
            } else {
                join_entity(ns.as_deref(), &name)
            };
            Ok(())
        }
        "namespace" => {
            let t = text_of(v)?.trim();
            let name = m.frames[i].name().to_owned();
            if t.is_empty() {
                m.frames[i].entity = name;
                return Ok(());
            }
            if name.contains('.') {
                return invalid("An entity with more than two parts has no namespace.");
            }
            let ns = name_from(t, "namespace")?;
            m.frames[i].entity = join_entity(Some(&ns), &name);
            Ok(())
        }
        "data" => {
            let t = text_of(v)?;
            if t.trim().is_empty() {
                m.frames[i].inline = None;
                return Ok(());
            }
            let value = inline_value(t)?;
            let f = &mut m.frames[i];
            match &mut f.inline {
                Some(d) => d.value = value,
                None => {
                    f.inline = Some(Inline {
                        ty: None,
                        value,
                        span: 0..0,
                        ty_span: None,
                        value_span: 0..0,
                    });
                }
            }
            Ok(())
        }
        "data_type" => {
            let ty = data_type(text_of(v)?)?;
            match (&mut m.frames[i].inline, ty) {
                (Some(d), ty) => d.ty = ty,
                (None, None) => {}
                (None, Some(_)) => return invalid("Give the frame inline data before its type."),
            }
            Ok(())
        }
        "data_ref" => {
            let t = text_of(v)?.trim();
            m.frames[i].data_ref = if t.is_empty() {
                None
            } else {
                Some(super::model::DataRef {
                    name: name_from(t, "data name")?,
                    span: 0..0,
                    name_span: 0..0,
                })
            };
            Ok(())
        }
        _ => Err(ModelError::Unsupported),
    }
}

/// `note 01 {` or `gwt 01 given …` with the frame number replaced.
fn renumber_line(line: &str, new: &str) -> String {
    let kw = line.find(' ').unwrap_or(line.len());
    let blanks = line[kw..].len() - line[kw..].trim_start().len();
    let start = kw + blanks;
    let digits = line[start..].bytes().take_while(u8::is_ascii_digit).count();
    format!("{}{new}{}", &line[..start], &line[start + digits..])
}

fn set_data(m: &mut EventModeling, i: usize, key: &str, v: &PropValue) -> Res {
    match key {
        "name" | "label" => {
            let new = name_from(text_of(v)?, "data name")?;
            let old = m.data[i].name.clone();
            if old == new {
                return Ok(());
            }
            let first = m.data.iter().position(|d| d.name == old) == Some(i);
            m.data[i].name = new.clone();
            if first {
                for f in &mut m.frames {
                    if let Some(d) = f.data_ref.as_mut().filter(|d| d.name == old) {
                        d.name = new.clone();
                    }
                }
            }
            Ok(())
        }
        "data_type" => {
            m.data[i].ty = data_type(text_of(v)?)?;
            Ok(())
        }
        "body" => {
            m.data[i].body = body_value(text_of(v)?)?;
            Ok(())
        }
        _ => Err(ModelError::Unsupported),
    }
}

// ---- structure ---------------------------------------------------------------------------------

/// Add `->> source` to `target`, in timeline terms: the later frame of the two carries it.
fn connect(m: &mut EventModeling, from: ElementId, to: ElementId) -> Res {
    let (a, b) = (frame_id(m, from)?, frame_id(m, to)?);
    if a == b {
        return invalid("A frame cannot receive input from itself.");
    }
    let (src, dst) = if a < b { (a, b) } else { (b, a) };
    let number = m.frames[src].number.clone();
    if m.frames[dst].refs.iter().any(|r| r.number == number) {
        return invalid(format!(
            "Frame {} already receives input from frame {number}.",
            m.frames[dst].number
        ));
    }
    let eid = m.fresh_eid();
    m.frames[dst].refs.push(RefSite {
        eid,
        number,
        span: 0..0,
        num_span: 0..0,
    });
    Ok(())
}

fn reconnect(m: &mut EventModeling, edge: ElementId, end: EdgeEnd, to: ElementId) -> Res {
    let (fi, ri) = m.ref_index(edge).ok_or(ModelError::UnknownElement)?;
    let t = frame_id(m, to)?;
    match end {
        EdgeEnd::From => {
            let number = m.frames[t].number.clone();
            if m.frames[fi]
                .refs
                .iter()
                .enumerate()
                .any(|(j, r)| j != ri && r.number == number)
            {
                return invalid(format!("Frame {} already receives input from frame {number}.", m.frames[fi].number));
            }
            m.frames[fi].refs[ri].number = number;
        }
        EdgeEnd::To => {
            if t == fi {
                return Ok(());
            }
            let r = m.frames[fi].refs.remove(ri);
            if m.frames[t].refs.iter().any(|q| q.number == r.number) {
                return invalid(format!("Frame {} already receives input from frame {}.", m.frames[t].number, r.number));
            }
            m.frames[t].refs.push(r);
        }
    }
    Ok(())
}

fn reorder(m: &mut EventModeling, id: ElementId, before: Option<ElementId>) -> Res {
    if let Some(i) = m.frame_index(id) {
        let f = m.frames.remove(i);
        let at = match before {
            None => m.frames.len(),
            Some(b) if b == id => i.min(m.frames.len()),
            Some(b) => match m.frame_index(b) {
                Some(j) => j,
                None => {
                    m.frames.insert(i, f);
                    return Err(ModelError::UnknownElement);
                }
            },
        };
        m.frames.insert(at, f);
        return Ok(());
    }
    if let Some(i) = m.data_index(id) {
        let d = m.data.remove(i);
        let at = match before {
            None => m.data.len(),
            Some(b) if b == id => i.min(m.data.len()),
            Some(b) => match m.data_index(b) {
                Some(j) => j,
                None => {
                    m.data.insert(i, d);
                    return Err(ModelError::UnknownElement);
                }
            },
        };
        m.data.insert(at, d);
        return Ok(());
    }
    Err(ModelError::UnknownElement)
}

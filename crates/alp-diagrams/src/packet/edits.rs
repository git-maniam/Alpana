//! `DiagramModel::apply` for Packet: every command the canvas, palette and inspector can make.
//!
//! The command runs on a copy and replaces the model only when it succeeded and every start bit
//! has been recomputed, so a refused command changes nothing. Widths are the truth: a field's
//! start is the sum of the widths before it, so growing, shrinking, adding, removing or moving a
//! field shifts everything after it. The planner decides which lines that rewrites.

use super::model::{Field, Notation, Packet, Title, MAX_BITS, MAX_BITS_PER_ROW};
use alp_core::model::{ModelCommand, ModelError, PropValue};
use alp_core::ElementId;

fn invalid<T>(why: &str) -> Result<T, ModelError> {
    Err(ModelError::Invalid(why.to_owned()))
}

/// An integer property value, from `Int` or a whole `Num`.
fn as_int(v: &PropValue) -> Option<i64> {
    match v {
        PropValue::Int(i) => Some(*i),
        PropValue::Num(n) if n.fract() == 0.0 && n.abs() < 1e15 => Some(*n as i64),
        _ => None,
    }
}

fn as_width(v: &PropValue) -> Result<u32, ModelError> {
    match as_int(v) {
        Some(n) if (1..=i64::from(MAX_BITS)).contains(&n) => Ok(n as u32),
        _ => invalid("A field has between 1 and 65,536 bits."),
    }
}

/// Apply `cmd` to `m`; on error `m` is unchanged.
pub fn apply(m: &mut Packet, cmd: &ModelCommand) -> Result<(), ModelError> {
    let mut t = m.clone();
    inner(&mut t, cmd)?;
    t.renumber();
    if t.total_bits() > MAX_BITS {
        return invalid("A packet has at most 65,536 bits.");
    }
    t.rebuild_span_map();
    *m = t;
    Ok(())
}

fn inner(m: &mut Packet, cmd: &ModelCommand) -> Result<(), ModelError> {
    match cmd {
        ModelCommand::AddElement {
            kind,
            props,
            parent,
            ..
        } => {
            if kind.0 != "field" || parent.is_some() {
                return Err(ModelError::Unsupported);
            }
            add_field(m, props)
        }
        ModelCommand::RemoveElements { ids, .. } => {
            for id in ids {
                m.index_of(*id).ok_or(ModelError::UnknownElement)?;
            }
            m.fields.retain(|f| !ids.contains(&f.eid));
            Ok(())
        }
        ModelCommand::SetProperty { ids, key, value } => {
            for id in ids {
                set_field(m, *id, key, value)?;
            }
            Ok(())
        }
        ModelCommand::SetDiagramProperty { key, value } => set_diagram(m, key, value),
        ModelCommand::Reorder { id, before } => reorder(m, *id, *before),
        ModelCommand::Batch(cmds) => {
            for c in cmds {
                inner(m, c)?;
                m.renumber();
            }
            Ok(())
        }
        ModelCommand::Connect { .. }
        | ModelCommand::Reconnect { .. }
        | ModelCommand::Reparent { .. } => Err(ModelError::Unsupported),
    }
}

/// `AddElement`: props `label`, `bits`, `notation` and the slot prop `index` (insertion point
/// among the fields; default the end).
fn add_field(m: &mut Packet, props: &[(String, PropValue)]) -> Result<(), ModelError> {
    let (mut label, mut bits, mut index, mut notation) = ("Field".to_owned(), 8, None, None);
    for (k, v) in props {
        match (k.as_str(), v) {
            ("label", PropValue::Str(s)) => label.clone_from(s),
            ("bits", v) => bits = as_width(v)?,
            ("index", v) => index = as_int(v).and_then(|i| usize::try_from(i).ok()),
            ("notation", PropValue::Str(s)) => notation = Some(parse_notation(s)?),
            _ => {}
        }
    }
    let at = index.unwrap_or(m.fields.len()).min(m.fields.len());
    // A new field is written like the one before it.
    let relative = notation.map_or_else(
        || {
            at.checked_sub(1)
                .and_then(|i| m.fields.get(i))
                .is_some_and(|f| f.notation == Notation::Plus)
        },
        |n| n == Notation::Plus,
    );
    let mut f = Field::new(&label, bits, absolute_for(bits));
    if relative {
        f.notation = Notation::Plus;
    }
    f.eid = m.fresh_eid();
    m.fields.insert(at, f);
    Ok(())
}

/// The notation `absolute` means for a field of `width` bits.
fn absolute_for(width: u32) -> Notation {
    if width == 1 {
        Notation::Single
    } else {
        Notation::Range
    }
}

fn parse_notation(s: &str) -> Result<Notation, ModelError> {
    match s {
        "absolute" => Ok(Notation::Range),
        "relative" => Ok(Notation::Plus),
        _ => invalid("The notation is absolute (0-7) or relative (+8)."),
    }
}

/// Change the width, keeping `Single` and `Range` consistent with it.
fn set_width(f: &mut Field, w: u32) {
    f.width = w;
    match f.notation {
        Notation::Single if w > 1 => f.notation = Notation::Range,
        Notation::Range if w == 1 => f.notation = Notation::Single,
        _ => {}
    }
}

fn set_field(m: &mut Packet, id: ElementId, key: &str, v: &PropValue) -> Result<(), ModelError> {
    let i = m.index_of(id).ok_or(ModelError::UnknownElement)?;
    // `start` and `end` are read against the numbering as it is now.
    m.renumber();
    let f = &mut m.fields[i];
    match key {
        "label" => match v {
            PropValue::Str(s) => f.label.clone_from(s),
            PropValue::None => f.label.clear(),
            _ => return invalid("The name is text."),
        },
        "bits" => {
            let w = as_width(v)?;
            set_width(f, w);
        }
        "end" => {
            let Some(e) = as_int(v).filter(|e| *e >= i64::from(f.start)) else {
                return invalid("The end bit cannot be before the start bit.");
            };
            let w = e.saturating_sub(i64::from(f.start)).saturating_add(1);
            if w > i64::from(MAX_BITS) {
                return invalid("A field has between 1 and 65,536 bits.");
            }
            set_width(f, w as u32);
        }
        "start" => {
            if as_int(v) != Some(i64::from(f.start)) {
                return invalid(
                    "A field starts where the one before it ends. Resize or move the fields before it.",
                );
            }
        }
        "notation" => {
            let PropValue::Str(s) = v else {
                return invalid("The notation is absolute (0-7) or relative (+8).");
            };
            f.notation = if parse_notation(s)? == Notation::Plus {
                Notation::Plus
            } else {
                absolute_for(f.width)
            };
        }
        _ => return Err(ModelError::Unsupported),
    }
    Ok(())
}

fn set_diagram(m: &mut Packet, key: &str, v: &PropValue) -> Result<(), ModelError> {
    match key {
        "title" => {
            let text = match v {
                PropValue::Str(s) => s.trim().to_owned(),
                PropValue::None => String::new(),
                _ => return invalid("The title is text."),
            };
            if text.contains("%%") || text.contains(['\n', '\r']) {
                return invalid("A title is one line and has no `%%`.");
            }
            m.title = (!text.is_empty()).then(|| Title {
                text,
                ..m.title.clone().unwrap_or_default()
            });
        }
        "bitsPerRow" => match v {
            PropValue::None => m.bits_per_row = super::model::DEFAULT_BITS_PER_ROW,
            v => match as_int(v) {
                Some(n) if (1..=i64::from(MAX_BITS_PER_ROW)).contains(&n) => {
                    m.bits_per_row = n as u32;
                }
                _ => return invalid("Bits per row is between 1 and 1,024."),
            },
        },
        "showBits" => match v {
            PropValue::Bool(b) => m.show_bits = *b,
            PropValue::None => m.show_bits = true,
            _ => return invalid("Show bits is on or off."),
        },
        "bitOrder" => match v {
            PropValue::Str(s) if s == "ascending" || s == "descending" => {
                m.descending = s == "descending";
            }
            PropValue::None => m.descending = false,
            _ => return invalid("The bit order is ascending or descending."),
        },
        _ => return Err(ModelError::Unsupported),
    }
    Ok(())
}

/// Move `id` in front of `before` (or to the end).
fn reorder(m: &mut Packet, id: ElementId, before: Option<ElementId>) -> Result<(), ModelError> {
    let from = m.index_of(id).ok_or(ModelError::UnknownElement)?;
    if before == Some(id) {
        return Ok(());
    }
    if let Some(b) = before {
        m.index_of(b).ok_or(ModelError::UnknownElement)?;
    }
    let f = m.fields.remove(from);
    let at = before
        .and_then(|b| m.index_of(b))
        .unwrap_or(m.fields.len());
    m.fields.insert(at, f);
    Ok(())
}

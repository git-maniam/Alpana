//! Dragging a member inside its class box: the rows the canvas hit-tests and the command a drop
//! stands for. A class draws its attributes first and its methods below, so a member can only
//! move within its own compartment; the displayed row order is attributes, then methods.

use super::lex::is_method;
use super::model::{Class, ClassDiagram};
use super::scene::{compartments, FONT, PAD};
use alp_core::layout::Geometry;
use alp_core::model::{ModelCommand, PropValue};
use alp_core::ElementId;
use alp_render::text::TextMeasurer;
use kurbo::Rect;

fn class_of(d: &ClassDiagram, id: ElementId) -> Option<&Class> {
    d.classes.iter().find(|c| c.eid == id)
}

/// Member indices in displayed order: attributes, then methods.
fn displayed(c: &Class) -> (Vec<usize>, Vec<usize>) {
    (0..c.members.len()).partition(|i| !is_method(&c.members[*i]))
}

/// The member rows of class `id` with their compartment number (0 attributes, 1 methods).
pub(super) fn member_rows(
    d: &ClassDiagram,
    g: &Geometry,
    id: ElementId,
    m: &dyn TextMeasurer,
) -> Vec<(Rect, u32)> {
    let (Some(c), Some(r)) = (class_of(d, id), g.rects.get(&id)) else {
        return Vec::new();
    };
    compartments(c)
        .section_rows(*r, m, FONT, PAD)
        .into_iter()
        .enumerate()
        .flat_map(|(s, rows)| rows.into_iter().map(move |r| (r, s as u32)))
        .collect()
}

/// The command that moves displayed row `from` to the gap `to` (before the row now at `to`).
/// `None` when the move leaves its compartment, changes nothing or names no row.
pub(super) fn move_row(d: &ClassDiagram, id: ElementId, from: usize, to: usize) -> Option<ModelCommand> {
    let c = class_of(d, id)?;
    let (attrs, methods) = displayed(c);
    let order: Vec<usize> = attrs.iter().chain(methods.iter()).copied().collect();
    let group = if from < attrs.len() { &attrs } else { &methods };
    let offset = if from < attrs.len() { 0 } else { attrs.len() };
    let (a, b) = (from.checked_sub(offset)?, to.checked_sub(offset)?);
    if from >= order.len() || b > group.len() || a == b || a + 1 == b {
        return None;
    }
    // The members of this compartment in their new order, put back into the same slots.
    let mut moved = group.clone();
    let m = moved.remove(a);
    moved.insert(if b > a { b - 1 } else { b }, m);
    let mut members = c.members.clone();
    for (slot, src) in group.iter().zip(&moved) {
        members[*slot] = c.members[*src].clone();
    }
    Some(ModelCommand::SetProperty {
        ids: vec![id],
        key: "members".to_owned(),
        value: PropValue::Str(members.join("\n")),
    })
}

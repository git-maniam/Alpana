//! `DiagramKind::placement_command` for Block: the model change a finished drag stands for.
//!
//! A move reorders the item (and reparents it) so that Mermaid's reading-order placement puts
//! it where it was dropped; a drop beyond the last item of a row pads with a `space`. A
//! horizontal resize sets the column span, and resizing a composite sets its `columns`.

use super::layout::{self, Grid, GAP, PAD};
use super::model::{Block, Kind};
use super::syntax::Cols;
use alp_core::layout::Geometry;
use alp_core::model::{ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;
use alp_render::text::TextMeasurer;
use kurbo::{Point, Rect};

/// A resize needs the width to change by more than this many pixels; a move never changes it.
const RESIZE_EPS: f64 = 2.0;

fn units(width: f64, unit: f64) -> i64 {
    ((width + GAP) / unit.max(1.0)).round() as i64
}

/// The command for a drag that ended with `moved`; `None` when nothing changes.
pub fn placement(
    b: &Block,
    g: &Geometry,
    moved: &[(ElementId, Rect)],
    m: &dyn TextMeasurer,
) -> Option<ModelCommand> {
    let (id, rect) = moved
        .iter()
        .copied()
        .find(|(id, _)| b.items.contains_key(id))?;
    let old = *g.rects.get(&id)?;
    let l = layout::layout(b, m);
    if (rect.width() - old.width()).abs() > RESIZE_EPS {
        return resize(b, &l.grids, id, rect);
    }
    mv(b, g, &l.grids, id, rect)
}

fn resize(
    b: &Block,
    grids: &std::collections::HashMap<Option<ElementId>, Grid>,
    id: ElementId,
    rect: Rect,
) -> Option<ModelCommand> {
    let it = b.items.get(&id)?;
    if it.kind == Kind::Composite {
        let grid = grids.get(&Some(id))?;
        let n = units(rect.width() - 2.0 * PAD, grid.col_w + GAP).clamp(1, 64);
        let same = match it.scope.columns {
            Some(Cols::N(c)) => i64::from(c) == n,
            _ => n as usize == grid.cols_used && it.scope.columns.is_none(),
        };
        return (!same).then(|| ModelCommand::SetProperty {
            ids: vec![id],
            key: "columns".to_owned(),
            value: PropValue::Int(n),
        });
    }
    if it.kind == Kind::Composite || (it.kind != Kind::Node && it.kind != Kind::Arrow && it.kind != Kind::Space) {
        return None;
    }
    let grid = grids.get(&it.parent)?;
    let cap = match b.scope_of(it.parent).and_then(|s| s.columns) {
        Some(Cols::N(n)) => i64::from(n).clamp(1, 64),
        _ => 64,
    };
    let n = units(rect.width(), grid.col_w + GAP).clamp(1, cap);
    let current = i64::from(it.span.unwrap_or(1)).clamp(1, cap);
    (n != current).then(|| ModelCommand::SetProperty {
        ids: vec![id],
        key: "span".to_owned(),
        value: PropValue::Int(n),
    })
}

/// The deepest composite (not `id` or inside it) whose rectangle holds `p`.
fn container_at(b: &Block, g: &Geometry, id: ElementId, p: Point) -> Option<ElementId> {
    b.items
        .values()
        .filter(|i| i.kind == Kind::Composite && !b.is_within(i.eid, id))
        .filter(|i| g.rects.get(&i.eid).is_some_and(|r| r.contains(p)))
        .max_by_key(|i| b.ancestors(i.eid))
        .map(|i| i.eid)
}

fn mv(
    b: &Block,
    g: &Geometry,
    grids: &std::collections::HashMap<Option<ElementId>, Grid>,
    id: ElementId,
    rect: Rect,
) -> Option<ModelCommand> {
    let it = b.items.get(&id)?;
    let c = rect.center();
    let target = container_at(b, g, id, c);
    let kids: Vec<ElementId> = b
        .scope_of(target)?
        .children
        .iter()
        .copied()
        .filter(|k| *k != id)
        .collect();
    let before = kids.iter().copied().find(|k| {
        g.rects.get(k).is_some_and(|r| {
            c.y < r.y0 || (c.y <= r.y1 && c.x < r.center().x)
        })
    });
    let mut cmds = Vec::new();
    let same_parent = it.parent == target;
    let pad = match (before, kids.last().and_then(|k| g.rects.get(k))) {
        (None, Some(last)) if c.y >= last.y0 && c.y <= last.y1 && c.x > last.x1 => {
            let unit = grids.get(&target).map_or(60.0, |gr| gr.col_w + GAP);
            ((c.x - last.x1) / unit).floor() as i64
        }
        _ => 0,
    };
    if same_parent && pad == 0 {
        // Nothing to do when the item would stay where it is.
        let order = &b.scope_of(it.parent)?.children;
        let at = order.iter().position(|k| *k == id)?;
        let stays = match before {
            Some(t) => order.get(at + 1) == Some(&t),
            None => at + 1 == order.len(),
        };
        if stays {
            return None;
        }
    }
    if !same_parent {
        cmds.push(ModelCommand::Reparent {
            ids: vec![id],
            parent: target,
        });
    }
    if pad > 0 {
        cmds.push(ModelCommand::AddElement {
            kind: ElementKind::new("space"),
            id_hint: None,
            props: vec![("span".to_owned(), PropValue::Int(pad.min(64)))],
            parent: target,
        });
    }
    if before.is_some() || same_parent || pad > 0 {
        cmds.push(ModelCommand::Reorder { id, before });
    }
    match cmds.len() {
        0 => None,
        1 => cmds.pop(),
        _ => Some(ModelCommand::Batch(cmds)),
    }
}

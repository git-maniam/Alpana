//! `DiagramKind::placement_command` for Block: the model change a finished drag stands for.
//!
//! A move reorders the item (and reparents it) so that Mermaid's reading-order placement puts
//! it where it was dropped; a drop beyond the last item of a row pads with a `space`. A
//! horizontal resize sets the column span, and resizing a composite sets its `columns`.

use super::layout::{self, Grid, GAP, MIN_ROW, PAD};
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

/// One child in the flow of a container, by position (`row * cols + col`).
struct Flow {
    id: ElementId,
    start: usize,
    /// Where the next child would start.
    next: usize,
}

/// Mermaid's reading-order placement of `kids` in `cols` columns.
fn flow(b: &Block, kids: &[ElementId], cols: usize) -> Vec<Flow> {
    let (mut row, mut col) = (0usize, 0usize);
    let mut out = Vec::with_capacity(kids.len());
    for k in kids {
        let span = b.items.get(k).map_or(1, |i| i.span.unwrap_or(1).clamp(1, 64) as usize).min(cols);
        if col + span > cols {
            row += 1;
            col = 0;
        }
        let start = row * cols + col;
        col += span;
        if col >= cols {
            row += 1;
            col = 0;
        }
        out.push(Flow { id: *k, start, next: row * cols + col });
    }
    out
}

/// The cell `p` falls in on `grid`, as (row, column); rows below the last count on.
fn cell_at(grid: &Grid, p: Point, cols: Option<usize>) -> (usize, usize) {
    let unit = (grid.col_w + GAP).max(1.0);
    let col = ((p.x - grid.inner.x0) / unit).floor().max(0.0) as usize;
    let col = col.min(cols.map_or(64, |c| c - 1));
    if cols.is_none() {
        return (0, col);
    }
    let row = grid
        .rows
        .iter()
        .position(|(top, h)| p.y < top + h + GAP / 2.0)
        .unwrap_or_else(|| {
            let bottom = grid.rows.last().map_or(grid.inner.y0, |(t, h)| t + h);
            grid.rows.len() + (((p.y - bottom - GAP / 2.0) / (MIN_ROW + GAP)).floor().max(0.0) as usize).min(4)
        });
    (row, col)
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
    // Dropped on an empty cell: the cell it lands on, then the flow of the other children without the moved item:
    // the item goes before the first child that starts at or after that cell, and `space`
    // blocks fill the empty cells between the child before it and the cell.
    let eff = match b.scope_of(target).and_then(|s| s.columns) {
        Some(Cols::N(n)) => Some((n as usize).clamp(1, 1000)),
        _ => None,
    };
    let on_block = kids.iter().any(|k| g.rects.get(k).is_some_and(|r| r.contains(c)));
    let (before, pads) = match grids.get(&target) {
        // Dropped on a block: before it on its left half, after it on its right half.
        _ if on_block => {
            let before = kids.iter().copied().find(|k| {
                g.rects.get(k).is_some_and(|r| c.y < r.y0 || (c.y <= r.y1 && c.x < r.center().x))
            });
            (before, Vec::new())
        }
        Some(grid) => {
            let (row, col) = cell_at(grid, c, eff);
            let n = eff.unwrap_or(1000);
            let span = it.span.unwrap_or(1).clamp(1, 64) as usize;
            let col = if eff.is_some() && col + span > n { n.saturating_sub(span) } else { col };
            let want = row * n + col;
            let fl = flow(b, &kids, n);
            let at = fl.iter().position(|f| f.start >= want);
            let cursor = match at {
                Some(0) => 0,
                Some(k) => fl[k - 1].next,
                None => fl.last().map_or(0, |f| f.next),
            };
            let mut pads = Vec::new();
            let (mut left, mut pos) = (want.saturating_sub(cursor).min(64), cursor);
            while left > 0 {
                let room = if eff.is_some() { n - pos % n } else { left };
                let take = room.min(left);
                pads.push(take as i64);
                left -= take;
                pos += take;
            }
            (at.map(|k| fl[k].id), pads)
        }
        None => (None, Vec::new()),
    };
    let same_parent = it.parent == target;
    if same_parent && pads.is_empty() {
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
    let mut cmds = Vec::new();
    if !same_parent {
        cmds.push(ModelCommand::Reparent {
            ids: vec![id],
            parent: target,
        });
    }
    for span in &pads {
        let mut props = vec![("span".to_owned(), PropValue::Int(*span))];
        if let Some(t) = before {
            props.push(("before".to_owned(), PropValue::Int(i64::try_from(t.0).unwrap_or(0))));
        }
        cmds.push(ModelCommand::AddElement {
            kind: ElementKind::new("space"),
            id_hint: None,
            props,
            parent: target,
        });
    }
    if before.is_some() || same_parent || !pads.is_empty() {
        cmds.push(ModelCommand::Reorder { id, before });
    }
    match cmds.len() {
        0 => None,
        1 => cmds.pop(),
        _ => Some(ModelCommand::Batch(cmds)),
    }
}

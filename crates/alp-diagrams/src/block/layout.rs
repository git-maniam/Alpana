//! Block's column flow (spec §12.21), written for this type: every container lays its children
//! out left to right in `columns` columns, wrapping to the next row; a block with `:n` covers
//! `n` columns. The column width is the widest single-column share of any child; rows are as
//! tall as their tallest child. A composite is sized from its children and, when its own cell
//! is larger, stretches them. The pass is iterative (a stack, no recursion), so nesting depth
//! costs no stack.

use super::model::{Block, Item, Kind};
use super::scene::{display_text, FONT};
use super::syntax::{ArrowDir, Cols};
use alp_core::layout::Geometry;
use alp_core::ElementId;
use alp_graphlike::{shape_paths, shapes};
use alp_layout as lay;
use alp_render::text::TextMeasurer;
use kurbo::{Point, Rect, Size};
use std::collections::HashMap;

/// Space between neighbouring cells.
pub const GAP: f64 = 10.0;
/// Space between a composite's border and its cells.
pub const PAD: f64 = 12.0;
/// Narrowest column.
const MIN_COL: f64 = 44.0;
/// Shortest row.
pub const MIN_ROW: f64 = 34.0;
/// Spans above this are treated as this many columns (hostile input).
const MAX_SPAN: u32 = 64;
/// Length of a block arrow's head.
pub const ARROW_HEAD: f64 = 18.0;

/// Where one child sits in its container's grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    /// The child.
    pub id: ElementId,
    /// Row index.
    pub row: usize,
    /// First column.
    pub col: usize,
    /// Columns covered.
    pub span: usize,
}

/// The grid of one container at its final size.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    /// Where the cells start (the container without its padding).
    pub inner: Rect,
    /// Width of one column.
    pub col_w: f64,
    /// Columns in use.
    pub cols_used: usize,
    /// Top and height of each row.
    pub rows: Vec<(f64, f64)>,
    /// The cells, in reading order.
    pub cells: Vec<Cell>,
}

/// The result of a layout: a rectangle per item and a grid per container (`None` is the root).
#[derive(Debug, Clone, Default)]
pub struct Layout {
    /// Rectangles by element id.
    pub rects: HashMap<ElementId, Rect>,
    /// Grids by container.
    pub grids: HashMap<Option<ElementId>, Grid>,
}

/// A container's cells before it has a final size.
struct Plan {
    cells: Vec<Cell>,
    cols_used: usize,
    col_w: f64,
    row_h: Vec<f64>,
    /// The size of the cells alone.
    inner: Size,
}

fn dirs_horizontal(d: &[ArrowDir]) -> bool {
    d.first()
        .is_none_or(|d| matches!(d, ArrowDir::Right | ArrowDir::Left | ArrowDir::X))
}

/// The size a block, arrow or space asks for. Composites ask for their grid plus padding.
pub fn natural_size(it: &Item, m: &dyn TextMeasurer) -> Size {
    match it.kind {
        Kind::Space | Kind::Composite => Size::ZERO,
        Kind::Node => {
            let geom = shapes::by_key(&it.shape).map_or(shapes::ShapeGeom::Rect, |d| d.geom);
            let text = m.measure(&display_text(it.display()), FONT, false);
            shape_paths::node_size(geom, text)
        }
        Kind::Arrow => {
            let t = m.measure(&display_text(it.display()), FONT, false);
            let (tw, th) = (t.width.max(8.0), t.height.max(FONT));
            if dirs_horizontal(&it.dirs) {
                Size::new(tw + 2.0 * ARROW_HEAD + 16.0, th + 24.0)
            } else {
                Size::new(tw + 24.0, th + 2.0 * ARROW_HEAD + 12.0)
            }
        }
    }
}

fn effective_cols(b: &Block, parent: Option<ElementId>) -> Option<usize> {
    match b.scope_of(parent).and_then(|s| s.columns) {
        Some(Cols::N(n)) => Some((n as usize).clamp(1, 1000)),
        _ => None,
    }
}

fn span_of(it: &Item) -> usize {
    it.span.unwrap_or(1).clamp(1, MAX_SPAN) as usize
}

fn plan_container(
    b: &Block,
    parent: Option<ElementId>,
    sizes: &HashMap<ElementId, Size>,
    m: &dyn TextMeasurer,
) -> Plan {
    let kids: Vec<&Item> = b
        .scope_of(parent)
        .map(|s| s.children.iter().filter_map(|c| b.items.get(c)).collect())
        .unwrap_or_default();
    let cols = effective_cols(b, parent)
        .unwrap_or_else(|| kids.iter().map(|k| span_of(k)).sum::<usize>().max(1));
    let (mut row, mut col) = (0usize, 0usize);
    let mut cells = Vec::with_capacity(kids.len());
    for k in &kids {
        let span = span_of(k).min(cols);
        if col + span > cols {
            row += 1;
            col = 0;
        }
        cells.push(Cell {
            id: k.eid,
            row,
            col,
            span,
        });
        col += span;
        if col >= cols {
            row += 1;
            col = 0;
        }
    }
    let cols_used = cells.iter().map(|c| c.col + c.span).max().unwrap_or(1);
    let rows = cells.iter().map(|c| c.row + 1).max().unwrap_or(0);
    let mut col_w = MIN_COL;
    let mut row_h = vec![MIN_ROW; rows];
    for c in &cells {
        let it = &b.items[&c.id];
        let s = sizes
            .get(&c.id)
            .copied()
            .unwrap_or_else(|| natural_size(it, m));
        col_w = col_w.max((s.width - (c.span as f64 - 1.0) * GAP) / c.span as f64);
        row_h[c.row] = row_h[c.row].max(s.height);
    }
    let w = cols_used as f64 * col_w + (cols_used as f64 - 1.0) * GAP;
    let h = row_h.iter().sum::<f64>() + (rows as f64 - 1.0).max(0.0) * GAP;
    Plan {
        cells,
        cols_used,
        col_w,
        row_h,
        inner: Size::new(w, h),
    }
}

/// Lay the whole diagram out. Containers are visited in pre-order; sizes are computed in
/// reverse pre-order (children before parents) and rectangles in pre-order.
pub fn layout(b: &Block, m: &dyn TextMeasurer) -> Layout {
    let mut order: Vec<Option<ElementId>> = vec![None];
    let mut i = 0;
    while i < order.len() {
        if let Some(s) = b.scope_of(order[i]) {
            order.extend(
                s.children
                    .iter()
                    .filter(|c| b.items.get(*c).is_some_and(|x| x.kind == Kind::Composite))
                    .map(|c| Some(*c)),
            );
        }
        i += 1;
    }
    let mut sizes: HashMap<ElementId, Size> = HashMap::new();
    let mut plans: HashMap<Option<ElementId>, Plan> = HashMap::new();
    for parent in order.iter().rev() {
        let plan = plan_container(b, *parent, &sizes, m);
        if let Some(p) = parent {
            sizes.insert(
                *p,
                Size::new(plan.inner.width + 2.0 * PAD, plan.inner.height + 2.0 * PAD),
            );
        }
        plans.insert(*parent, plan);
    }
    let mut out = Layout::default();
    let mut area: HashMap<Option<ElementId>, Rect> = HashMap::new();
    if let Some(p) = plans.get(&None) {
        area.insert(None, Rect::from_origin_size(Point::ZERO, p.inner));
    }
    for parent in &order {
        let (Some(plan), Some(outer)) = (plans.get(parent), area.get(parent).copied()) else {
            continue;
        };
        let inner = if parent.is_some() { outer.inset(-PAD) } else { outer };
        let n = plan.cols_used as f64;
        let col_w = ((inner.width() - (n - 1.0) * GAP) / n).max(plan.col_w);
        let rows_n = plan.row_h.len().max(1) as f64;
        let extra = ((inner.height() - plan.inner.height) / rows_n).max(0.0);
        let mut rows = Vec::with_capacity(plan.row_h.len());
        let mut y = inner.y0;
        for h in &plan.row_h {
            rows.push((y, h + extra));
            y += h + extra + GAP;
        }
        for c in &plan.cells {
            let x = inner.x0 + c.col as f64 * (col_w + GAP);
            let w = c.span as f64 * col_w + (c.span as f64 - 1.0) * GAP;
            let (ry, rh) = rows[c.row];
            let r = Rect::new(x, ry, x + w, ry + rh);
            out.rects.insert(c.id, r);
            if b.items.get(&c.id).is_some_and(|x| x.kind == Kind::Composite) {
                area.insert(Some(c.id), r);
            }
        }
        out.grids.insert(
            *parent,
            Grid {
                inner,
                col_w,
                cols_used: plan.cols_used,
                rows,
                cells: plan.cells.clone(),
            },
        );
    }
    out
}

fn engine_options() -> lay::Options {
    lay::Options {
        coord: lay::CoordAlgo::BrandesKoepf,
        routing: lay::Routing::Orthogonal,
        ..lay::Options::default()
    }
}

/// A node that stands for nothing: spaces take part in the grid but never in routing.
fn routable(b: &Block, id: ElementId) -> bool {
    b.items.get(&id).is_some_and(|i| i.kind != Kind::Space)
}

/// Recompute routes and label positions of every link from the rectangles in `g`.
pub fn reroute(b: &Block, g: &mut Geometry, m: &dyn TextMeasurer) {
    let rects: HashMap<u64, Rect> = g
        .rects
        .iter()
        .filter(|(id, _)| routable(b, **id))
        .map(|(id, r)| (id.0, *r))
        .collect();
    let obstacles: Vec<Rect> = b
        .items
        .values()
        .filter(|i| matches!(i.kind, Kind::Node | Kind::Arrow))
        .filter_map(|i| g.rects.get(&i.eid).copied())
        .collect();
    let pairs: Vec<(u64, u64)> = b.edges.iter().map(|e| (e.from.0, e.to.0)).collect();
    let routes = lay::route_orthogonal(&pairs, &rects, &obstacles, &engine_options());
    let sizes: Vec<Option<Size>> = b
        .edges
        .iter()
        .map(|e| {
            e.label.as_deref().filter(|l| !l.is_empty()).map(|l| {
                let s = m.measure(&display_text(l), super::scene::LABEL_FONT, false);
                Size::new(s.width + 8.0, s.height + 4.0)
            })
        })
        .collect();
    let labels = lay::place_labels(&routes, &sizes, &obstacles);
    g.routes.clear();
    g.label_pos.clear();
    for (i, e) in b.edges.iter().enumerate() {
        if let Some(r) = routes.get(i).filter(|r| r.len() >= 2) {
            g.routes.insert(e.eid, r.clone());
        }
        if let Some(Some(p)) = labels.get(i) {
            g.label_pos.insert(e.eid, *p);
        }
    }
}

/// The geometry of the whole diagram: rectangles from the column flow, then routes.
pub fn auto_layout(b: &Block, m: &dyn TextMeasurer) -> Geometry {
    let l = layout(b, m);
    let mut g = Geometry {
        rects: l.rects,
        ..Geometry::default()
    };
    reroute(b, &mut g, m);
    g
}

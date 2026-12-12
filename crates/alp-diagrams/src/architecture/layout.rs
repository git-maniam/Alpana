//! Architecture layout (M-HLD step 5), after Mermaid's own method (`architectureDb.ts`
//! `getDataStructures`): the sides an edge names decide where its ends go. `a:R -- L:b` puts `b`
//! in the cell to the right of `a`, `a:B -- T:b` puts it below. Each connected component is
//! placed on a grid by walking its edges from its first service; components are packed in rows;
//! `align row|column` then moves members onto one row or column. Cells become pixels with the
//! widest node of each column and the tallest of each row, and every group is the frame around its
//! members (derived, so it follows a dragged node on `reroute`). Edges are routed from their ports.
//!
//! Incremental layout (`opts.place` not empty) keeps the fixed rectangles and puts each new node
//! next to a placed neighbour on the side its edge names, else to the right of everything.
//!
//! Every group, service and junction gets a rectangle (an empty group gets a default-sized frame
//! below the diagram), and every edge with two placed ends gets a route.

use super::model::Architecture;
use super::scene::{icon_box, service_size, JUNCTION};
use super::syntax::{AlignDir, Port};
use alp_core::layout::{Geometry, LayoutOptions};
use alp_core::ElementId;
use alp_render::text::TextMeasurer;
use kurbo::{Point, Rect, Size};
use std::collections::{HashMap, HashSet, VecDeque};

/// Length of the straight piece leaving a port before the first bend.
const STUB: f64 = 20.0;
/// Size of a group with nothing in it.
const EMPTY_GROUP: Size = Size::new(160.0, 90.0);
/// Space between a group's frame and its members, and the room for its title row.
const GROUP_PAD: f64 = 32.0;
const GROUP_TITLE: f64 = 32.0;
/// Gap between neighbouring cells.
const GAP_X: f64 = 80.0;
const GAP_Y: f64 = 70.0;
/// Components wrap into a new row beyond this many cells.
const PACK_COLUMNS: i32 = 7;

fn horizontal(p: Port) -> bool {
    matches!(p, Port::L | Port::R)
}

fn shift(p: Port) -> (i32, i32) {
    match p {
        Port::R => (1, 0),
        Port::L => (-1, 0),
        Port::B => (0, 1),
        Port::T => (0, -1),
    }
}

/// A node to place: a service or a junction.
struct Node {
    eid: ElementId,
    id: String,
    size: Size,
}

fn nodes_of(m: &Architecture, meas: &dyn TextMeasurer) -> Vec<Node> {
    let mut v: Vec<(u32, Node)> = Vec::new();
    for s in &m.services {
        v.push((s.seq, Node { eid: s.eid, id: s.id.clone(), size: service_size(s, meas) }));
    }
    for j in &m.junctions {
        v.push((j.seq, Node { eid: j.eid, id: j.id.clone(), size: Size::new(JUNCTION, JUNCTION) }));
    }
    v.sort_by_key(|(seq, _)| *seq);
    v.into_iter().map(|(_, n)| n).collect()
}

/// Grid cell of every entity (`adj[i]`: the sides of `i` its edges leave by, and the entity at the
/// other end), packed in rows per connected component, then moved by `aligns`.
fn place_grid(n: usize, adj: &[Vec<(Port, usize)>], aligns: &[(AlignDir, Vec<usize>)]) -> Vec<(i32, i32)> {
    let mut local: Vec<Option<(i32, i32)>> = vec![None; n];
    let mut components: Vec<Vec<usize>> = Vec::new();
    for start in 0..n {
        if local[start].is_some() {
            continue;
        }
        let mut occupied: HashSet<(i32, i32)> = HashSet::from([(0, 0)]);
        local[start] = Some((0, 0));
        let mut members = vec![start];
        let mut queue = VecDeque::from([start]);
        while let Some(cur) = queue.pop_front() {
            let (cx, cy) = local[cur].unwrap_or((0, 0));
            for &(port, other) in &adj[cur] {
                if local[other].is_some() {
                    continue;
                }
                let (dx, dy) = shift(port);
                let (mut x, mut y) = (cx + dx, cy + dy);
                // A taken cell: keep going the same way until one is free.
                while occupied.contains(&(x, y)) {
                    x += dx;
                    y += dy;
                }
                occupied.insert((x, y));
                local[other] = Some((x, y));
                members.push(other);
                queue.push_back(other);
            }
        }
        components.push(members);
    }
    // Pack components in rows.
    let mut cells = vec![(0, 0); n];
    let (mut ox, mut oy, mut row_h) = (0, 0, 0);
    for members in components {
        let (min_x, max_x) = members.iter().fold((i32::MAX, i32::MIN), |a, &i| (a.0.min(local[i].map_or(0, |c| c.0)), a.1.max(local[i].map_or(0, |c| c.0))));
        let (min_y, max_y) = members.iter().fold((i32::MAX, i32::MIN), |a, &i| (a.0.min(local[i].map_or(0, |c| c.1)), a.1.max(local[i].map_or(0, |c| c.1))));
        let (w, h) = (max_x - min_x + 1, max_y - min_y + 1);
        if ox > 0 && ox + w > PACK_COLUMNS {
            ox = 0;
            oy += row_h + 1;
            row_h = 0;
        }
        for &i in &members {
            let (x, y) = local[i].unwrap_or((0, 0));
            cells[i] = (ox + x - min_x, oy + y - min_y);
        }
        ox += w + 1;
        row_h = row_h.max(h);
    }
    // `align`: members onto the first member's row or column, sliding along it past taken cells.
    for (dir, ids) in aligns {
        let Some(&first) = ids.first() else { continue };
        let target = cells[first];
        for &i in &ids[1..] {
            let taken: HashSet<(i32, i32)> = cells.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, c)| *c).collect();
            let mut c = match dir {
                AlignDir::Row => (cells[i].0, target.1),
                AlignDir::Column => (target.0, cells[i].1),
            };
            while taken.contains(&c) {
                match dir {
                    AlignDir::Row => c.0 += 1,
                    AlignDir::Column => c.1 += 1,
                }
            }
            cells[i] = c;
        }
    }
    cells
}

/// One thing placed inside a scope: a service or junction, or a whole group.
struct Entity {
    /// Declaration id.
    id: String,
    /// Outer size (a group: its frame, content included).
    size: Size,
    /// The node, for a service or junction.
    node: Option<ElementId>,
}

/// A laid-out scope: where each entity sits relative to the scope's top-left, and the extent.
struct Block {
    /// `(entity id, group's own block or None, offset)`.
    placed: Vec<(Entity, Option<Box<Block>>, Point)>,
    size: Size,
}

/// The child of `scope` that contains the declaration `id` (itself, if it is a direct child).
fn child_in<'a>(m: &'a Architecture, scope: Option<&str>, id: &'a str) -> Option<&'a str> {
    let mut cur = id;
    for _ in 0..70 {
        let parent = m.parent_of(cur);
        if parent == scope {
            return Some(cur);
        }
        cur = parent?;
    }
    None
}

/// Lay out `scope` bottom-up: every sub-group first (so its frame size is known), then the
/// entities of this scope on a grid whose gaps are the same everywhere, so nested frames never
/// share an edge and no frame is wider than its content needs.
fn layout_scope(m: &Architecture, nodes: &HashMap<&str, &Node>, scope: Option<&str>, meas: &dyn TextMeasurer) -> Block {
    let mut ents: Vec<(u32, Entity, Option<Box<Block>>)> = Vec::new();
    for s in m.services.iter().filter(|x| x.parent.as_deref() == scope) {
        if let Some(n) = nodes.get(s.id.as_str()) {
            ents.push((s.seq, Entity { id: s.id.clone(), size: n.size, node: Some(n.eid) }, None));
        }
    }
    for j in m.junctions.iter().filter(|x| x.parent.as_deref() == scope) {
        if let Some(n) = nodes.get(j.id.as_str()) {
            ents.push((j.seq, Entity { id: j.id.clone(), size: n.size, node: Some(n.eid) }, None));
        }
    }
    for grp in m.groups.iter().filter(|x| x.parent.as_deref() == scope) {
        let inner = layout_scope(m, nodes, Some(&grp.id), meas);
        let title_w = grp.title.as_deref().map_or(0.0, |t| meas.measure(t, super::scene::FONT, false).width) + 24.0 + 18.0;
        let size = Size::new((inner.size.width + 2.0 * GROUP_PAD).max(title_w), inner.size.height + 2.0 * GROUP_PAD + GROUP_TITLE);
        let size = if inner.placed.is_empty() { EMPTY_GROUP } else { size };
        ents.push((grp.seq, Entity { id: grp.id.clone(), size, node: None }, Some(Box::new(inner))));
    }
    ents.sort_by_key(|(seq, _, _)| *seq);
    let index: HashMap<String, usize> = ents.iter().enumerate().map(|(i, (_, e, _))| (e.id.clone(), i)).collect();
    // Edges between two different children of this scope, with the ports as written.
    let mut adj: Vec<Vec<(Port, usize)>> = vec![Vec::new(); ents.len()];
    for e in &m.edges {
        let (Some(a), Some(b)) = (child_in(m, scope, &e.lhs.id), child_in(m, scope, &e.rhs.id)) else { continue };
        if let (Some(&ia), Some(&ib)) = (index.get(a), index.get(b)) {
            if ia != ib {
                adj[ia].push((e.lhs.port, ib));
                adj[ib].push((e.rhs.port, ia));
            }
        }
    }
    let mut aligns: Vec<(AlignDir, Vec<usize>)> = Vec::new();
    for a in &m.aligns {
        let mut ids: Vec<usize> = Vec::new();
        for id in &a.members {
            if let Some(&i) = child_in(m, scope, id).and_then(|c| index.get(c)) {
                if !ids.contains(&i) {
                    ids.push(i);
                }
            }
        }
        if ids.len() >= 2 {
            aligns.push((a.dir, ids));
        }
    }
    let cells = place_grid(ents.len(), &adj, &aligns);
    let (cols, rows) = (
        cells.iter().map(|c| c.0).max().map_or(0, |x| x + 1) as usize,
        cells.iter().map(|c| c.1).max().map_or(0, |y| y + 1) as usize,
    );
    let mut col_w = vec![0.0f64; cols];
    let mut row_h = vec![0.0f64; rows];
    for ((_, e, _), &(x, y)) in ents.iter().zip(&cells) {
        col_w[x as usize] = col_w[x as usize].max(e.size.width);
        row_h[y as usize] = row_h[y as usize].max(e.size.height);
    }
    let offsets = |sizes: &[f64], gap: f64| -> Vec<f64> {
        let mut acc = 0.0;
        sizes.iter().map(|s| { let o = acc; acc += s + gap; o }).collect()
    };
    let (xs, ys) = (offsets(&col_w, GAP_X), offsets(&row_h, GAP_Y));
    let width = col_w.iter().sum::<f64>() + GAP_X * cols.saturating_sub(1) as f64;
    let height = row_h.iter().sum::<f64>() + GAP_Y * rows.saturating_sub(1) as f64;
    let placed = ents
        .into_iter()
        .zip(cells)
        .map(|((_, e, inner), (x, y))| {
            let (x, y) = (x as usize, y as usize);
            let at = Point::new(xs[x] + (col_w[x] - e.size.width) / 2.0, ys[y] + (row_h[y] - e.size.height) / 2.0);
            (e, inner, at)
        })
        .collect();
    Block { placed, size: Size::new(width, height) }
}

/// Write the rectangles of a laid-out block (and of its groups' contents) into `g`, with the
/// block's top-left at `origin`. Group frames are derived afterwards by `group_frames`.
fn place_block(block: &Block, origin: Point, g: &mut Geometry) {
    for (e, inner, at) in &block.placed {
        let top_left = Point::new(origin.x + at.x, origin.y + at.y);
        match (e.node, inner) {
            (Some(eid), _) => {
                g.rects.insert(eid, Rect::from_origin_size(top_left, e.size));
            }
            (None, Some(b)) => {
                // The frame's content starts below the title row, inside the padding.
                // A group narrower than its title is centred under it.
                let content_w = b.size.width;
                let dx = ((e.size.width - content_w) / 2.0).max(GROUP_PAD);
                place_block(b, Point::new(top_left.x + dx, top_left.y + GROUP_PAD + GROUP_TITLE), g);
            }
            _ => {}
        }
    }
}

pub fn auto_layout(m: &Architecture, opts: &LayoutOptions<'_>) -> Geometry {
    let nodes = nodes_of(m, opts.measurer);
    let mut g = Geometry::default();
    if opts.place.is_empty() {
        let by_id: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let top = layout_scope(m, &by_id, None, opts.measurer);
        place_block(&top, Point::ZERO, &mut g);
    } else {
        place_incremental(m, &nodes, opts, &mut g);
    }
    if opts.place.is_empty() {
        separate_siblings(m, &mut g, opts.measurer);
    }
    group_frames(m, &mut g, opts.measurer);
    reroute(m, &mut g, opts.measurer);
    g
}

/// Space kept between two siblings (services or group frames) after separation.
const SEPARATION: f64 = 24.0;

/// Push apart siblings whose frames overlap or touch: in each scope (the top level and each
/// group), two entities (a service, a junction or a whole group) that overlap move apart along
/// the axis with the smaller overlap, the later one moving, and a group moves with everything in
/// it. The grid keeps the order the ports ask for; this only opens the room that frames need.
fn separate_siblings(m: &Architecture, g: &mut Geometry, meas: &dyn TextMeasurer) {
    // Scope of an entity = its parent group id; entity = Ok(node eid) or Err(group index).
    let scopes: Vec<Option<&str>> = std::iter::once(None).chain(m.groups.iter().map(|x| Some(x.id.as_str()))).collect();
    for _ in 0..2000 {
        group_frames(m, g, meas);
        let mut moved = false;
        for scope in &scopes {
            let mut ents: Vec<(Result<ElementId, usize>, Rect)> = Vec::new();
            for s in m.services.iter().filter(|x| x.parent.as_deref() == *scope) {
                ents.extend(g.rects.get(&s.eid).map(|r| (Ok(s.eid), *r)));
            }
            for j in m.junctions.iter().filter(|x| x.parent.as_deref() == *scope) {
                ents.extend(g.rects.get(&j.eid).map(|r| (Ok(j.eid), *r)));
            }
            for (i, grp) in m.groups.iter().enumerate().filter(|(_, x)| x.parent.as_deref() == *scope) {
                ents.extend(g.rects.get(&grp.eid).map(|r| (Err(i), *r)));
            }
            'pairs: for i in 0..ents.len() {
                for k in i + 1..ents.len() {
                    let (a, b) = (ents[i].1, ents[k].1);
                    let ox = a.x1.min(b.x1) - a.x0.max(b.x0) + SEPARATION;
                    let oy = a.y1.min(b.y1) - a.y0.max(b.y0) + SEPARATION;
                    if ox <= 1e-6 || oy <= 1e-6 {
                        continue;
                    }
                    // Move `later` away from `earlier` along the axis of smaller overlap.
                    let (earlier, later) = if (a.center().x, a.center().y) <= (b.center().x, b.center().y) { (&ents[i], &ents[k]) } else { (&ents[k], &ents[i]) };
                    let d = if ox <= oy {
                        kurbo::Vec2::new(if later.1.center().x >= earlier.1.center().x { ox } else { -ox }, 0.0)
                    } else {
                        kurbo::Vec2::new(0.0, if later.1.center().y >= earlier.1.center().y { oy } else { -oy })
                    };
                    shift_entity(m, g, &later.0, d);
                    moved = true;
                    break 'pairs;
                }
            }
            if moved {
                break;
            }
        }
        if !moved {
            break;
        }
    }
}

/// Move a service or junction, or every node inside a group (at any depth), by `d`.
fn shift_entity(m: &Architecture, g: &mut Geometry, e: &Result<ElementId, usize>, d: kurbo::Vec2) {
    let mut ids: Vec<ElementId> = Vec::new();
    match e {
        Ok(id) => ids.push(*id),
        Err(gi) => {
            let mut stack = vec![m.groups[*gi].id.as_str()];
            while let Some(gid) = stack.pop() {
                ids.extend(m.services.iter().filter(|x| x.parent.as_deref() == Some(gid)).map(|x| x.eid));
                ids.extend(m.junctions.iter().filter(|x| x.parent.as_deref() == Some(gid)).map(|x| x.eid));
                stack.extend(m.groups.iter().filter(|x| x.parent.as_deref() == Some(gid)).map(|x| x.id.as_str()));
            }
        }
    }
    for id in ids {
        if let Some(r) = g.rects.get_mut(&id) {
            *r = *r + d;
        }
    }
}

/// Keep the fixed rectangles; put each new node beside a placed neighbour, on the side its edge
/// names, else to the right of everything.
fn place_incremental(m: &Architecture, nodes: &[Node], opts: &LayoutOptions<'_>, g: &mut Geometry) {
    let placing: HashSet<ElementId> = opts.place.iter().copied().collect();
    for n in nodes.iter().filter(|n| !placing.contains(&n.eid)) {
        if let Some(r) = opts.fixed.rects.get(&n.eid) {
            g.rects.insert(n.eid, *r);
        }
    }
    for n in nodes.iter().filter(|n| placing.contains(&n.eid)) {
        let mut spot: Option<(Rect, Port)> = None;
        for e in &m.edges {
            let (mine, other) = if e.lhs.id == n.id { (&e.lhs, &e.rhs) } else if e.rhs.id == n.id { (&e.rhs, &e.lhs) } else { continue };
            let _ = mine;
            // The neighbour's own side decides: `other:R -- L:n` puts n to the right of other.
            if let Some(r) = m.eid_of(&other.id).and_then(|id| g.rects.get(&id)) {
                spot = Some((*r, other.port));
                break;
            }
        }
        let bounds = g.bounds();
        let origin = match spot {
            Some((r, port)) => {
                let (dx, dy) = shift(port);
                Point::new(
                    if dx > 0 { r.x1 + GAP_X } else if dx < 0 { r.x0 - GAP_X - n.size.width } else { r.center().x - n.size.width / 2.0 },
                    if dy > 0 { r.y1 + GAP_Y } else if dy < 0 { r.y0 - GAP_Y - n.size.height } else { r.center().y - n.size.height / 2.0 },
                )
            }
            None => bounds.map_or(Point::ZERO, |b| Point::new(b.x1 + GAP_X, b.y0)),
        };
        let mut rect = Rect::from_origin_size(origin, n.size);
        // Slide past anything in the way, along the side the edge names (else to the right).
        let step = spot.map_or((1.0, 0.0), |(_, p)| { let (dx, dy) = shift(p); (f64::from(dx), f64::from(dy)) });
        let mut guard = 0;
        while g.rects.values().any(|o| overlaps(o.inflate(10.0, 10.0), rect)) && guard < 100 {
            rect = rect + kurbo::Vec2::new(step.0 * 40.0, step.1 * 40.0);
            guard += 1;
        }
        g.rects.insert(n.eid, rect);
    }
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// Every group is the frame around its members; an empty group gets a default frame in a row below
/// everything.
fn group_frames(m: &Architecture, g: &mut Geometry, meas: &dyn TextMeasurer) {
    let depth = |id: &str| {
        let (mut d, mut cur) = (0, m.parent_of(id));
        while let Some(p) = cur {
            d += 1;
            if d > 64 {
                break;
            }
            cur = m.parent_of(p);
        }
        d
    };
    let mut order: Vec<&super::model::Group> = m.groups.iter().collect();
    order.sort_by_key(|grp| std::cmp::Reverse(depth(&grp.id)));
    let mut empty = Vec::new();
    for grp in order {
        let members = m
            .services
            .iter()
            .filter(|x| x.parent.as_deref() == Some(&grp.id))
            .map(|x| x.eid)
            .chain(m.junctions.iter().filter(|x| x.parent.as_deref() == Some(&grp.id)).map(|x| x.eid))
            .chain(m.groups.iter().filter(|x| x.parent.as_deref() == Some(&grp.id)).map(|x| x.eid));
        let union = members.filter_map(|id| g.rects.get(&id).copied()).reduce(|a, b| a.union(b));
        match union {
            Some(u) => {
                let mut r = Rect::new(u.x0 - GROUP_PAD, u.y0 - GROUP_PAD - GROUP_TITLE, u.x1 + GROUP_PAD, u.y1 + GROUP_PAD);
                // Wide enough for the title row (icon, gap and text).
                let title_w = grp.title.as_deref().map_or(0.0, |t| meas.measure(t, super::scene::FONT, false).width) + 24.0 + 18.0;
                if r.width() < title_w {
                    r.x1 = r.x0 + title_w;
                }
                g.rects.insert(grp.eid, r);
            }
            None => empty.push(grp.eid),
        }
    }
    let bottom = g.bounds().map_or(0.0, |b| b.y1 + 40.0);
    let mut x = g.bounds().map_or(0.0, |b| b.x0);
    for eid in empty {
        g.rects.insert(eid, Rect::from_origin_size((x, bottom), EMPTY_GROUP));
        x += EMPTY_GROUP.width + 40.0;
    }
}

/// The attachment point of `port` on rectangle `r` and the outward direction.
fn port_point(r: Rect, port: Port) -> (Point, (f64, f64)) {
    let c = r.center();
    match port {
        Port::L => (Point::new(r.x0, c.y), (-1.0, 0.0)),
        Port::R => (Point::new(r.x1, c.y), (1.0, 0.0)),
        Port::T => (Point::new(c.x, r.y0), (0.0, -1.0)),
        Port::B => (Point::new(c.x, r.y1), (0.0, 1.0)),
    }
}

/// An orthogonal route from `a`'s `pa` side to `b`'s `pb` side: a stub out of each port and
/// one or two bends between.
pub fn port_route(a: Rect, pa: Port, b: Rect, pb: Port) -> Vec<Point> {
    let (p0, n0) = port_point(a, pa);
    let (p1, n1) = port_point(b, pb);
    let s0 = Point::new(p0.x + n0.0 * STUB, p0.y + n0.1 * STUB);
    let s1 = Point::new(p1.x + n1.0 * STUB, p1.y + n1.1 * STUB);
    let mut pts = vec![p0, s0];
    match (horizontal(pa), horizontal(pb)) {
        (true, true) => {
            let mx = (s0.x + s1.x) / 2.0;
            pts.push(Point::new(mx, s0.y));
            pts.push(Point::new(mx, s1.y));
        }
        (false, false) => {
            let my = (s0.y + s1.y) / 2.0;
            pts.push(Point::new(s0.x, my));
            pts.push(Point::new(s1.x, my));
        }
        (true, false) => pts.push(Point::new(s1.x, s0.y)),
        (false, true) => pts.push(Point::new(s0.x, s1.y)),
    }
    pts.push(s1);
    pts.push(p1);
    simplify(pts)
}

/// Drop repeated and collinear points.
fn simplify(pts: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(pts.len());
    for p in pts {
        if out.last().is_some_and(|q| (q.x - p.x).abs() < 1e-6 && (q.y - p.y).abs() < 1e-6) {
            continue;
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let cross = (b.x - a.x) * (p.y - b.y) - (b.y - a.y) * (p.x - b.x);
            let same_way = (b.x - a.x) * (p.x - b.x) + (b.y - a.y) * (p.y - b.y) >= 0.0;
            if cross.abs() < 1e-6 && same_way {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// Recompute group frames, edge routes and label positions from the node rectangles in `g`.
pub fn reroute(m: &Architecture, g: &mut Geometry, meas: &dyn TextMeasurer) {
    group_frames(m, g, meas);
    g.routes.clear();
    g.label_pos.clear();
    let attach = |g: &Geometry, id: &str| -> Option<Rect> {
        let eid = m.eid_of(id)?;
        let r = *g.rects.get(&eid)?;
        Some(if m.service_by_eid(eid).is_some() { icon_box(r) } else { r })
    };
    let mut routes = Vec::new();
    for e in &m.edges {
        let (Some(a), Some(b)) = (attach(g, &e.lhs.id), attach(g, &e.rhs.id)) else {
            continue;
        };
        let route = port_route(a, e.lhs.port, b, e.rhs.port);
        if e.title.is_some() {
            if let Some(p) = longest_mid(&route) {
                g.label_pos.insert(e.eid, p);
            }
        }
        routes.push((e.eid, route));
    }
    g.routes.extend(routes);
}

/// Middle of the longest segment of `route`.
fn longest_mid(route: &[Point]) -> Option<Point> {
    route
        .windows(2)
        .max_by(|a, b| a[0].distance(a[1]).total_cmp(&b[0].distance(b[1])))
        .map(|w| w[0].midpoint(w[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_leave_and_enter_through_their_ports() {
        let a = Rect::new(0.0, 0.0, 80.0, 80.0);
        let b = Rect::new(200.0, 100.0, 280.0, 180.0);
        let r = port_route(a, Port::R, b, Port::L);
        assert_eq!(r.first(), Some(&Point::new(80.0, 40.0)));
        assert_eq!(r.last(), Some(&Point::new(200.0, 140.0)));
        assert!(r.windows(2).all(|w| w[0].x == w[1].x || w[0].y == w[1].y), "orthogonal: {r:?}");
        let r = port_route(a, Port::B, b, Port::T);
        assert_eq!(r.first(), Some(&Point::new(40.0, 80.0)));
        assert_eq!(r.last(), Some(&Point::new(240.0, 100.0)));
        let r = port_route(a, Port::R, b, Port::T);
        assert!(r.windows(2).all(|w| w[0].x == w[1].x || w[0].y == w[1].y), "orthogonal: {r:?}");
    }
}

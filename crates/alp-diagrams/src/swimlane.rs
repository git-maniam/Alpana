//! Swimlanes: header `swimlane-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/swimlanes.html>
//!
//! The grammar, model, serializer, edit planner and scene live in `alp-graphlike` (ADR-0010);
//! this file is the Swimlanes [`Dialect`] (flowchart syntax with the `swimlane-beta` header),
//! the lane layout (`alp_layout::layered_partitioned`, one partition per lane), the lane bands
//! and headers drawn under the scene, the palette and inspector, and the lane diagnostics.
//!
//! Supported: everything Flowchart supports (shapes, edges, labels, chains, `classDef`/`class`/
//! `style`/`linkStyle`, `accTitle`/`accDescr`, comments) under the header `swimlane-beta
//! [TB|TD|BT|LR|RL]` (default TB). Every top-level `subgraph [id] [title] ... end` is a lane;
//! nodes outside every lane stay where they are and are drawn in a trailing, dashed
//! "Unassigned" band. Lanes are full-height bands in TB/BT and full-width bands in LR/RL, each
//! with a header strip. Cross-lane edges show a small hand-off dot where they cross a band edge.
//! Dragging a lane past its neighbour reorders the lane block (`Reorder`); a node dropped on
//! another lane arrives as `Reparent` and is planned as a minimal edit when its declaration is
//! alone on its line.
//! Diagnostics (warnings): a node listed in two lanes (`node-in-two-lanes`, the first lane
//! wins), a lane left empty because of that (`lane-emptied`, Mermaid removes it) and a subgraph
//! nested in a lane (`nested-lane`, drawn as a plain box).
//! Limits: input of at most 10 MB, nesting of at most 1,000 (the shared parser's).
//! Unsupported: the "label cross-lane hand-offs" inspector suggestion, a lane `order` field in
//! the inspector (reorder by dragging the header), growing a lane when a node is added to it
//! incrementally (a full layout restores the bands), `direction` inside a lane (kept, ignored).
use alp_core::kind::Template;
use alp_core::model::{DiagramModel, ModelCommand, PropValue};
use alp_core::ElementId;
use alp_core::schema::{FieldType, InspectorSchema, Palette, PaletteSection};
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Geometry, LayoutOptions,
    ParseInput, ParseOutcome, SceneContext, Since, SyntaxStatus, TextMeasurerRef,
};
use alp_graphlike::model::{Direction, GraphModel, LineStyle, Node, Subgraph};
use alp_graphlike::palette::{
    animation_fields, container_item, diagram_section, direction_field, edge_fields, edge_items,
    field, icon_fields, node_fields, section, shape_sections,
};
use alp_graphlike::{ContainerKw, ContainerStyle, Dialect, IdRule, MetaPolicy, SceneHooks};
use alp_layout as lay;
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::{Severity, TextEdit};
use alp_mermaid_common::text::display_text;
use alp_mermaid_common::{Diagnostic, KindDefaults};
use alp_render::mermaid_theme::Theme;
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{Circle, Point, Rect, Shape, Size};
use std::collections::HashMap;

/// Words that must not be used as generated or renamed ids.
const RESERVED: &[&str] = &[
    "end",
    "graph",
    "flowchart",
    "swimlane-beta",
    "subgraph",
    "style",
    "class",
    "classDef",
    "click",
    "linkStyle",
    "direction",
    "default",
    "call",
    "href",
    "interpolate",
];

/// The Swimlanes grammar: the graph-like engine with flowchart's rules and lane containers.
pub static DIALECT: Dialect = Dialect {
    id: DiagramTypeId("swimlane"),
    headers: &["swimlane-beta"],
    new_header: "swimlane-beta",
    header_warnings: &[],
    containers: &[ContainerKw {
        keyword: "subgraph",
        id: IdRule::Optional,
        semantic: true,
        element_kind: "lane",
    }],
    keyword_nodes: &[],
    shape_aliases: &[],
    meta: MetaPolicy::Closed {
        node: &[
            "shape",
            "label",
            "icon",
            "form",
            "pos",
            "h",
            "w",
            "img",
            "constraint",
        ],
        edge: &["animate", "animation", "curve", "step"],
        container: &["view"],
    },
    grid_inline: false,
    reserved_ids: RESERVED,
    id_prefix: ("n", "lane"),
    validate_extra: Some(validate_lanes),
    edge_operators: None,
};

const TEMPLATES: &[Template] = &[
    Template {
        name: "Service request",
        source: "swimlane-beta LR\n    subgraph customer [Customer]\n        request[Request service]\n        receive[Receive answer]\n    end\n    subgraph support [Support]\n        triage{Known issue?}\n        answer[Send answer]\n    end\n    subgraph engineering [Engineering]\n        fix[Prepare fix]\n    end\n    request --> triage\n    triage -->|Yes| answer\n    triage -->|No| fix\n    fix --> answer\n    answer --> receive\n",
    },
    Template {
        name: "Approval (top to bottom)",
        source: "swimlane-beta TB\n    subgraph requester [Requester]\n        submit([Submit request])\n    end\n    subgraph manager [Manager]\n        review{Approve?}\n    end\n    subgraph finance [Finance]\n        pay[Pay out]\n    end\n    submit --> review\n    review -->|Yes| pay\n    review -->|No| submit\n",
    },
];

// ---- lanes -----------------------------------------------------------------------------------

/// Header strip thickness: the height in TB/BT, the width in LR/RL.
const HDR_H: f64 = 36.0;
const HDR_W: f64 = 120.0;
/// Width (TB) or height (LR) of a lane added without a full layout.
const NEW_LANE_W: f64 = 200.0;
const NEW_LANE_H: f64 = 140.0;
/// Space around nodes inside a nested box.
const BOX_PAD: f64 = 14.0;
const BOX_TITLE: f64 = 34.0;
/// Walks up a parent chain never go further than this many steps.
const MAX_WALK: usize = 2000;

fn is_horizontal(f: &GraphModel) -> bool {
    matches!(f.direction, Some(Direction::LR | Direction::RL))
}

/// The lanes: top-level semantic subgraphs, in source order.
fn lanes(f: &GraphModel) -> Vec<&Subgraph> {
    f.subgraphs
        .iter()
        .filter(|s| s.semantic && s.parent.is_none())
        .collect()
}

/// The top-level subgraph that contains `start` (a subgraph id), or `start` itself when it is
/// top level.
fn top_lane<'a>(f: &'a GraphModel, start: Option<&'a str>) -> Option<&'a str> {
    let mut cur = start?;
    for _ in 0..MAX_WALK {
        match f.subgraph(cur).and_then(|s| s.parent.as_deref()) {
            Some(p) => cur = p,
            None => return Some(cur),
        }
    }
    Some(cur)
}

/// Index of the lane of `n`, or `lanes.len()` for a node outside every lane.
fn lane_index(f: &GraphModel, lanes: &[&Subgraph], n: &Node) -> usize {
    top_lane(f, n.parent.as_deref())
        .and_then(|name| lanes.iter().position(|l| l.name == name))
        .unwrap_or(lanes.len())
}

/// The lane whose block contains byte offset `pos` (`lanes` is in source order).
fn lane_at<'a>(lanes: &[&'a Subgraph], pos: usize) -> Option<&'a Subgraph> {
    let i = lanes.partition_point(|l| l.spans.block.end <= pos);
    lanes
        .get(i)
        .copied()
        .filter(|l| l.spans.block.start <= pos)
}

/// Lane diagnostics (all warnings): nodes listed in two lanes, lanes emptied by that, and
/// subgraphs nested in a lane.
fn validate_lanes(f: &GraphModel) -> Vec<Diagnostic> {
    use alp_graphlike::model::MentionRole;
    let lane_list = lanes(f);
    let mut out = Vec::new();
    let mut has_mention = vec![false; lane_list.len()];
    let mut has_node = vec![false; lane_list.len()];
    for n in f.nodes.values() {
        let own = top_lane(f, n.parent.as_deref());
        if let Some(i) = own.and_then(|o| lane_list.iter().position(|l| l.name == o)) {
            has_node[i] = true;
        }
        let mentions = f.mentions.get(&n.name).into_iter().flatten();
        let mut reported = false;
        for m in mentions.filter(|m| m.role == MentionRole::Vertex) {
            let Some(lane) = lane_at(&lane_list, m.span.start) else {
                continue;
            };
            if let Some(i) = lane_list.iter().position(|l| l.name == lane.name) {
                has_mention[i] = true;
            }
            if Some(lane.name.as_str()) != own && !reported {
                reported = true;
                out.push(Diagnostic::new(
                    Severity::Warning,
                    m.span.clone(),
                    "node-in-two-lanes",
                    format!(
                        "Node `{}` is listed in lane `{}` and in lane `{}`. It belongs to the first lane that lists it.",
                        n.name,
                        own.unwrap_or("?"),
                        lane.name
                    ),
                ));
            }
        }
    }
    for (i, l) in lane_list.iter().enumerate() {
        if has_mention[i] && !has_node[i] {
            out.push(Diagnostic::new(
                Severity::Warning,
                l.spans.header.clone(),
                "lane-emptied",
                format!(
                    "Lane `{}` is empty because its nodes belong to earlier lanes; Mermaid removes it.",
                    l.name
                ),
            ));
        }
    }
    for s in f.subgraphs.iter().filter(|s| s.semantic && s.parent.is_some()) {
        out.push(Diagnostic::new(
            Severity::Warning,
            s.spans.header.clone(),
            "nested-lane",
            format!(
                "Subgraph `{}` is nested in a lane: it is drawn as a plain box, not as a lane.",
                s.name
            ),
        ));
    }
    out
}

// ---- layout ----------------------------------------------------------------------------------

fn layout_options(opts: &LayoutOptions<'_>) -> lay::Options {
    lay::Options {
        node_spacing: opts.node_spacing,
        rank_spacing: opts.rank_spacing,
        coord: lay::CoordAlgo::BrandesKoepf,
        routing: lay::Routing::Orthogonal,
        ..lay::Options::default()
    }
}

/// The flow and cross extents of `r`: `(flow, cross)` as `(lo, hi)` pairs.
fn axes(r: Rect, horizontal: bool) -> ((f64, f64), (f64, f64)) {
    if horizontal {
        ((r.x0, r.x1), (r.y0, r.y1))
    } else {
        ((r.y0, r.y1), (r.x0, r.x1))
    }
}

/// A rectangle from flow and cross extents.
fn from_axes(flow: (f64, f64), cross: (f64, f64), horizontal: bool) -> Rect {
    if horizontal {
        Rect::new(flow.0, cross.0, flow.1, cross.1)
    } else {
        Rect::new(cross.0, flow.0, cross.1, flow.1)
    }
}

/// The band `b` of a lane with the header strip added on the flow-start side.
fn with_header(b: Rect, horizontal: bool) -> Rect {
    if horizontal {
        Rect::new(b.x0 - HDR_W, b.y0, b.x1, b.y1)
    } else {
        Rect::new(b.x0, b.y0 - HDR_H, b.x1, b.y1)
    }
}

/// The header strip of the lane rectangle `r`.
fn header_rect(r: Rect, horizontal: bool) -> Rect {
    if horizontal {
        Rect::new(r.x0, r.y0, (r.x0 + HDR_W).min(r.x1), r.y1)
    } else {
        Rect::new(r.x0, r.y0, r.x1, (r.y0 + HDR_H).min(r.y1))
    }
}

/// Full layout: every node in its lane's band, lanes in source order, nodes outside every lane
/// in a trailing partition.
fn full_layout(f: &GraphModel, opts: &LayoutOptions<'_>) -> Geometry {
    let horizontal = is_horizontal(f);
    let lane_list = lanes(f);
    let mut p = alp_graphlike::prepare(f, opts.measurer);
    p.graph.clusters.clear();
    for n in &mut p.graph.nodes {
        n.cluster = None;
    }
    let mut partition: HashMap<u64, u32> = HashMap::new();
    let mut used = vec![false; lane_list.len() + 1];
    for n in f.nodes.values() {
        let i = lane_index(f, &lane_list, n);
        used[i] = true;
        partition.insert(n.eid.0, i as u32);
    }
    // An empty lane still needs a band: a hidden placeholder node holds its place.
    let mut holders: Vec<u64> = Vec::new();
    for (i, _) in lane_list.iter().enumerate().filter(|(i, _)| !used[*i]) {
        let id = u64::MAX - 1 - i as u64;
        p.graph.nodes.push(lay::Node {
            id,
            size: Size::new(140.0, 40.0),
            cluster: None,
        });
        partition.insert(id, i as u32);
        holders.push(id);
    }
    let result = lay::layered_partitioned(&p.graph, &partition, &layout_options(opts));
    let mut layout = result.layout;
    for h in &holders {
        layout.rects.remove(h);
    }
    let mut g = alp_graphlike::to_geometry(&p, layout);
    for (i, l) in lane_list.iter().enumerate() {
        if let Some(b) = result.bands.get(&(i as u32)) {
            g.rects.insert(l.eid, with_header(*b, horizontal));
        }
    }
    nested_boxes(f, &mut g);
    g
}

/// Rectangles of the subgraphs nested in lanes: the box around their members.
fn nested_boxes(f: &GraphModel, g: &mut Geometry) {
    let grow = |name: &str, r: Rect, acc: &mut HashMap<String, Rect>| {
        acc.entry(name.to_string())
            .and_modify(|a| *a = a.union(r))
            .or_insert(r);
    };
    let mut boxes: HashMap<String, Rect> = HashMap::new();
    for n in f.nodes.values() {
        let (Some(parent), Some(r)) = (n.parent.as_deref(), g.rects.get(&n.eid)) else {
            continue;
        };
        if f.subgraph(parent).is_some_and(|s| s.parent.is_some()) {
            grow(parent, *r, &mut boxes);
        }
    }
    let mut nested: Vec<(usize, &Subgraph)> = f
        .subgraphs
        .iter()
        .filter(|s| s.semantic && s.parent.is_some())
        .map(|s| (f.ancestors_of_subgraph(&s.name).len(), s))
        .collect();
    nested.sort_by_key(|(d, _)| std::cmp::Reverse(*d));
    for (_, s) in nested {
        let r = match boxes.get(&s.name) {
            Some(r) => Rect::new(
                r.x0 - BOX_PAD,
                r.y0 - BOX_TITLE,
                r.x1 + BOX_PAD,
                r.y1 + BOX_PAD,
            ),
            None => {
                let anchor = top_lane(f, Some(s.name.as_str()))
                    .and_then(|n| f.subgraph(n))
                    .and_then(|l| g.rects.get(&l.eid))
                    .map_or(Point::ORIGIN, |l| Point::new(l.x0 + 12.0, l.y0 + 12.0));
                Rect::new(anchor.x, anchor.y, anchor.x + 120.0, anchor.y + 50.0)
            }
        };
        g.rects.insert(s.eid, r);
        if let Some(parent) = s.parent.as_deref() {
            if f.subgraph(parent).is_some_and(|p| p.parent.is_some()) {
                grow(parent, r, &mut boxes);
            }
        }
    }
}

/// Place only the elements in `opts.place`: new lanes after the last lane, new nodes in the
/// middle of their lane, after their already placed predecessors, clear of every placed node.
fn incremental(f: &GraphModel, opts: &LayoutOptions<'_>) -> Geometry {
    let horizontal = is_horizontal(f);
    let lane_list = lanes(f);
    let placing: std::collections::HashSet<ElementId> = opts.place.iter().copied().collect();
    let fixed = &opts.fixed.rects;
    let lane_rects: Vec<Rect> = lane_list
        .iter()
        .filter(|l| !placing.contains(&l.eid))
        .filter_map(|l| fixed.get(&l.eid).copied())
        .collect();
    let Some(first) = lane_rects.first() else {
        return full_layout(f, opts);
    };
    let ((mut flow_lo, mut flow_hi), mut cross_end) = (axes(*first, horizontal).0, f64::MIN);
    for r in &lane_rects {
        let (fl, cr) = axes(*r, horizontal);
        flow_lo = flow_lo.min(fl.0);
        flow_hi = flow_hi.max(fl.1);
        cross_end = cross_end.max(cr.1);
    }
    let mut g = Geometry::default();
    let mut lane_rect: HashMap<ElementId, Rect> = HashMap::new();
    for l in &lane_list {
        if let Some(r) = fixed.get(&l.eid).filter(|_| !placing.contains(&l.eid)) {
            lane_rect.insert(l.eid, *r);
        } else if placing.contains(&l.eid) {
            let w = if horizontal { NEW_LANE_H } else { NEW_LANE_W };
            let r = from_axes((flow_lo, flow_hi), (cross_end, cross_end + w), horizontal);
            cross_end += w;
            lane_rect.insert(l.eid, r);
            g.rects.insert(l.eid, r);
        }
    }
    let mut placed: Vec<Rect> = f
        .nodes
        .values()
        .filter(|n| !placing.contains(&n.eid))
        .filter_map(|n| fixed.get(&n.eid).copied())
        .collect();
    let reverse = matches!(f.direction, Some(Direction::BT | Direction::RL));
    let sizes: HashMap<u64, Size> = alp_graphlike::prepare(f, opts.measurer)
        .graph
        .nodes
        .iter()
        .map(|n| (n.id, n.size))
        .collect();
    let gap = opts.node_spacing.max(8.0);
    for n in f.nodes.values().filter(|n| placing.contains(&n.eid)) {
        let size = sizes.get(&n.eid.0).copied().unwrap_or(Size::new(120.0, 40.0));
        let lane = top_lane(f, n.parent.as_deref())
            .and_then(|name| f.subgraph(name))
            .and_then(|l| lane_rect.get(&l.eid));
        let (cross_mid, start) = match lane {
            Some(r) => {
                let (fl, cr) = axes(*r, horizontal);
                let hdr = if horizontal { HDR_W } else { HDR_H };
                let s = if reverse { fl.1 - 25.0 } else { fl.0 + hdr + 25.0 };
                ((cr.0 + cr.1) / 2.0, s)
            }
            None => {
                let s = if reverse { flow_hi } else { flow_lo };
                (cross_end + 25.0 + if horizontal { size.height } else { size.width } / 2.0, s)
            }
        };
        let mut t = start;
        for e in f.edges.iter().filter(|e| f.resolve(&e.to) == Some(n.eid)) {
            if let Some(r) = f.resolve(&e.from).and_then(|id| fixed.get(&id)) {
                let (fl, _) = axes(*r, horizontal);
                t = if reverse {
                    t.min(fl.0 - gap)
                } else {
                    t.max(fl.1 + gap)
                };
            }
        }
        let extent = if horizontal { size.width } else { size.height };
        let mut rect = Rect::ZERO;
        for _ in 0..2000 {
            let flow = if reverse { (t - extent, t) } else { (t, t + extent) };
            let cross_half = (if horizontal { size.height } else { size.width }) / 2.0;
            rect = from_axes(flow, (cross_mid - cross_half, cross_mid + cross_half), horizontal);
            let probe = rect.inflate(gap / 2.0, gap / 2.0);
            if !placed.iter().any(|p| overlaps(*p, probe)) {
                break;
            }
            t += if reverse { -(extent + gap) } else { extent + gap };
        }
        placed.push(rect);
        g.rects.insert(n.eid, rect);
    }
    let mut all = Geometry::default();
    all.rects.extend(fixed.iter().map(|(k, v)| (*k, *v)));
    all.rects.extend(g.rects.iter().map(|(k, v)| (*k, *v)));
    let new_boxes: Vec<ElementId> = f
        .subgraphs
        .iter()
        .filter(|s| s.semantic && s.parent.is_some() && placing.contains(&s.eid))
        .map(|s| s.eid)
        .collect();
    if !new_boxes.is_empty() {
        nested_boxes(f, &mut all);
        for id in new_boxes {
            if let Some(r) = all.rects.get(&id) {
                g.rects.insert(id, *r);
            }
        }
    }
    g
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// Recompute routes and label positions from the rectangles in `g`.
fn reroute_lanes(f: &GraphModel, g: &mut Geometry, m: TextMeasurerRef<'_>) {
    let mut p = alp_graphlike::prepare(f, m);
    p.graph.clusters.clear();
    for n in &mut p.graph.nodes {
        n.cluster = None;
    }
    let rects: HashMap<u64, Rect> = f
        .nodes
        .values()
        .filter_map(|n| g.rects.get(&n.eid).map(|r| (n.eid.0, *r)))
        .collect();
    let o = lay::Options {
        routing: lay::Routing::Orthogonal,
        coord: lay::CoordAlgo::BrandesKoepf,
        ..lay::Options::default()
    };
    let (routes, labels) = lay::route_edges(&p.graph, &rects, &HashMap::new(), &o);
    g.routes.clear();
    g.label_pos.clear();
    for (i, route) in routes.into_iter().enumerate() {
        if let (Some(eid), true) = (p.edge_ids.get(i), route.len() >= 2) {
            g.routes.insert(*eid, route);
        }
    }
    for (i, pos) in labels.into_iter().enumerate() {
        if let (Some(eid), Some(pos)) = (p.edge_ids.get(i), pos) {
            g.label_pos.insert(*eid, pos);
        }
    }
}

// ---- scene -----------------------------------------------------------------------------------

/// Text size of lane headers.
const HEADER_FONT: f64 = 14.0;
/// Radius of a hand-off dot.
const DOT_R: f64 = 3.5;
/// Title of the band of nodes outside every lane.
const UNASSIGNED: &str = "Unassigned";

fn rect_prim(r: Rect, fill: Option<Color>, stroke: Option<Stroke>) -> Prim {
    Prim::Path {
        path: r.to_path(0.1),
        fill,
        stroke,
    }
}

/// A header title inside `r`, centred when it fits and clipped when it does not.
fn header_text(r: Rect, text: &str, t: &Theme, cx: &SceneContext<'_>) -> Prim {
    let text = display_text(text);
    let size = cx.measurer.measure(&text, HEADER_FONT, true);
    let avail = r.width() - 12.0;
    let x = if size.width <= avail {
        r.center().x
    } else {
        r.x0 + 6.0 + size.width / 2.0
    };
    Prim::Group {
        clip: Some(r),
        children: vec![Prim::Text {
            center: Point::new(x, r.center().y),
            text,
            size: HEADER_FONT,
            color: t.text,
            bold: true,
        }],
    }
}

/// Lane bands, header strips, the "Unassigned" band and the hand-off dots.
fn underlay(f: &GraphModel, g: &Geometry, cx: &SceneContext<'_>, t: &Theme) -> Vec<Prim> {
    let horizontal = is_horizontal(f);
    let lane_list = lanes(f);
    let visible = |id: ElementId| cx.visible.is_none_or(|v| v.contains(&id));
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| g.rects.get(&id)).copied();
    let plain = cx.lod == Lod::Plain;
    let outline = Stroke {
        color: t.lane_stroke,
        width: 1.0,
        dash: None,
    };
    let mut out = Vec::new();
    let mut bounds: Vec<f64> = Vec::new();
    let mut flow_span: Option<(f64, f64)> = None;
    for (i, l) in lane_list.iter().enumerate() {
        let Some(r) = rect_of(l.eid) else {
            continue;
        };
        let (fl, cr) = axes(r, horizontal);
        flow_span = Some(flow_span.map_or(fl, |s| (s.0.min(fl.0), s.1.max(fl.1))));
        bounds.push(cr.1);
        if !visible(l.eid) {
            continue;
        }
        let fill = if i % 2 == 0 {
            t.lane_fill_odd
        } else {
            t.lane_fill_even
        };
        out.push(rect_prim(r, Some(fill), Some(outline)));
        if plain {
            continue;
        }
        let h = header_rect(r, horizontal);
        out.push(rect_prim(h, Some(t.cluster_fill), Some(outline)));
        if cx.lod == Lod::Full {
            out.push(header_text(h, &l.title.text, t, cx));
        }
    }
    if let Some(fs) = flow_span {
        out.extend(unassigned_band(f, g, cx, t, &lane_list, fs, outline));
    }
    if !plain {
        out.extend(hand_off_dots(f, g, cx, t, bounds, horizontal));
    }
    out
}

/// The dashed band behind the nodes that are outside every lane.
fn unassigned_band(
    f: &GraphModel,
    g: &Geometry,
    cx: &SceneContext<'_>,
    t: &Theme,
    lane_list: &[&Subgraph],
    flow: (f64, f64),
    outline: Stroke,
) -> Vec<Prim> {
    let horizontal = is_horizontal(f);
    let rects: Vec<Rect> = f
        .nodes
        .values()
        .filter(|n| lane_index(f, lane_list, n) == lane_list.len())
        .filter_map(|n| cx.preview.get(&n.eid).or_else(|| g.rects.get(&n.eid)).copied())
        .collect();
    let Some(union) = rects.iter().copied().reduce(|a, b| a.union(b)) else {
        return Vec::new();
    };
    let (_, cr) = axes(union, horizontal);
    let band = from_axes(flow, (cr.0 - 25.0, cr.1 + 25.0), horizontal);
    let dashed = Stroke {
        dash: Some((6.0, 4.0)),
        ..outline
    };
    let mut out = vec![rect_prim(band, None, Some(dashed))];
    if cx.lod != Lod::Plain {
        let strip = header_rect(band, horizontal);
        out.push(rect_prim(strip, Some(t.cluster_fill), Some(dashed)));
        if cx.lod == Lod::Full {
            out.push(header_text(strip, UNASSIGNED, t, cx));
        }
    }
    out
}

/// A dot where a route crosses the edge between two lanes.
fn hand_off_dots(
    f: &GraphModel,
    g: &Geometry,
    cx: &SceneContext<'_>,
    t: &Theme,
    mut bounds: Vec<f64>,
    horizontal: bool,
) -> Vec<Prim> {
    bounds.pop();
    bounds.sort_by(f64::total_cmp);
    let mut out = Vec::new();
    if bounds.is_empty() {
        return out;
    }
    let cross = |p: Point| if horizontal { p.y } else { p.x };
    for e in &f.edges {
        if e.line == LineStyle::Invisible || cx.visible.is_some_and(|v| !v.contains(&e.eid)) {
            continue;
        }
        let Some(route) = g.routes.get(&e.eid) else {
            continue;
        };
        for w in route.windows(2) {
            let (a, b) = (cross(w[0]), cross(w[1]));
            let (lo, hi) = (a.min(b), a.max(b));
            let first = bounds.partition_point(|c| *c <= lo);
            for c in bounds[first..].iter().take_while(|c| **c < hi) {
                let k = (c - a) / (b - a);
                let at = w[0] + (w[1] - w[0]) * k;
                out.push(Prim::Path {
                    path: Circle::new(at, DOT_R).to_path(0.1),
                    fill: Some(t.line),
                    stroke: None,
                });
            }
        }
    }
    out
}

/// Lanes are drawn by the underlay: their own rectangle keeps only the outline, and nested
/// boxes keep the plain subgraph look.
fn container_style(_: &GraphModel, s: &Subgraph, t: &Theme) -> ContainerStyle {
    if s.parent.is_some() || !s.semantic {
        return ContainerStyle::default();
    }
    let c = t.lane_fill_even;
    ContainerStyle {
        fill: Some(Color(c.0, c.1, c.2, u8::MIN)),
        stroke: Some(t.lane_stroke),
        dashed: false,
        title: Some(String::new()),
    }
}

const HOOKS: SceneHooks = SceneHooks {
    underlay: Some(underlay),
    node_badges: None,
    container_style: Some(container_style),
};

// ---- the kind --------------------------------------------------------------------------------

/// The lane move that a finished drag of a lane stands for: `Reorder` before the lane that now
/// follows it along the cross axis.
fn lane_reorder(
    f: &GraphModel,
    geometry: &Geometry,
    moved: &[(ElementId, Rect)],
) -> Option<ModelCommand> {
    let horizontal = is_horizontal(f);
    let lane_list = lanes(f);
    let centre = |r: Rect| {
        let (_, cr) = axes(r, horizontal);
        (cr.0 + cr.1) / 2.0
    };
    for (id, rect) in moved {
        let Some(current) = lane_list.iter().position(|l| l.eid == *id) else {
            continue;
        };
        let mine = centre(*rect);
        let others: Vec<&&Subgraph> = lane_list.iter().filter(|l| l.eid != *id).collect();
        let target = others
            .iter()
            .filter(|l| geometry.rects.get(&l.eid).is_some_and(|r| centre(*r) < mine))
            .count();
        if target == current {
            continue;
        }
        return Some(ModelCommand::Reorder {
            id: *id,
            before: others.get(target).map(|l| l.eid),
        });
    }
    None
}

/// The Swimlanes diagram type.
struct Swimlane;

impl DiagramKind for Swimlane {
    fn id(&self) -> DiagramTypeId {
        DIALECT.id
    }
    fn display_name(&self) -> &'static str {
        "Swimlanes"
    }
    fn python_target(&self) -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::FlowAndProcess
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["swimlane-beta"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["subgraph", "end", "direction", "classDef", "class", "style", "linkStyle", "click"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["swimlanes", "lanes", "swim lane"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "swimlane",
            theme: "redux-color",
            look: "neo",
            layout: "swimlane",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 16, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/swimlanes.html"
    }
    fn parse(&self, input: &ParseInput<'_>) -> ParseOutcome {
        alp_graphlike::parse(&DIALECT, input)
    }
    fn plan_edits(
        &self,
        before: &dyn DiagramModel,
        cst: &Cst,
        cmd: &ModelCommand,
    ) -> Option<Vec<TextEdit>> {
        alp_graphlike::plan(before, cst, cmd)
    }
    fn templates(&self) -> &'static [Template] {
        TEMPLATES
    }
    fn palette(&self) -> Palette {
        let lanes = PaletteSection {
            title: "Lanes".to_string(),
            items: vec![container_item(
                "lane:lane",
                "Lane",
                &["swimlane", "band", "owner"],
                "subgraph … end",
                "lane",
                vec![("title".to_string(), PropValue::Str("Lane".to_string()))],
            )],
        };
        let more = PaletteSection {
            title: "More shapes…".to_string(),
            items: shape_sections(&["extended", "special"])
                .into_iter()
                .flat_map(|s| s.items)
                .collect(),
        };
        let edges = PaletteSection {
            title: "Edges".to_string(),
            items: edge_items(&[]),
        };
        let mut sections = vec![lanes];
        sections.extend(shape_sections(&["basic"]));
        sections.push(more);
        sections.push(edges);
        Palette { sections }
    }
    fn icon_scene(&self, icon_shape: &str) -> Option<Scene> {
        let key = if icon_shape == "lane:lane" {
            "subgraph"
        } else {
            icon_shape
        };
        alp_graphlike::icon_scene(key)
    }
    fn inspector_schema(&self) -> InspectorSchema {
        let lane_fields = vec![
            field("id", "Id", FieldType::Identifier),
            field("title", "Label", FieldType::Text),
            field("markdown", "Markdown label", FieldType::Bool),
        ];
        InspectorSchema {
            sections: vec![
                section("Node", &["node"], node_fields()),
                section("Icon and image", &["node"], icon_fields()),
                section("Edge", &["edge"], edge_fields()),
                section("Animation", &["edge"], animation_fields()),
                section("Lane", &["lane"], lane_fields),
                diagram_section("Swimlanes", vec![direction_field()]),
            ],
        }
    }
    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        match model.as_any().downcast_ref::<GraphModel>() {
            Some(f) if opts.place.is_empty() => full_layout(f, opts),
            Some(f) => incremental(f, opts),
            None => Geometry::default(),
        }
    }
    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        measurer: TextMeasurerRef<'_>,
    ) {
        if let Some(f) = model.as_any().downcast_ref::<GraphModel>() {
            reroute_lanes(f, geometry, measurer);
        }
    }
    fn placement_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        lane_reorder(model.as_any().downcast_ref::<GraphModel>()?, geometry, moved)
    }
    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        match model.as_any().downcast_ref::<GraphModel>() {
            Some(f) => alp_graphlike::build_scene(f, geometry, cx, &HOOKS),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Swimlane;

#[cfg(test)]
mod tests {
    use super::*;
    use alp_core::kind::ParseOutcome;
    use alp_core::ParseInput;
    use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
    use alp_mermaid_common::preamble::parse_preamble;
    use alp_mermaid_common::{apply_edits, Severity};
    use alp_render::text::ApproxMeasurer;

    const SRC: &str = "swimlane-beta LR\n    subgraph a [Alpha]\n        a1[First]\n        a2[Second]\n    end\n    subgraph b [Beta]\n        b1{Check?}\n    end\n    subgraph c [Gamma]\n        c1[Last]\n    end\n    a1 --> a2 --> b1\n    b1 -->|yes| c1\n";

    fn parse(src: &str) -> (GraphModel, Cst, Vec<Diagnostic>) {
        let pre = parse_preamble(src);
        let empty = serde_json::json!({});
        let cfg = EffectiveConfig::resolve(
            ConfigSources {
                frontmatter: &empty,
                directives: &empty,
                site: &empty,
            },
            &KIND.defaults(),
        );
        let input = ParseInput {
            src,
            body_start: pre.body_start,
            preamble: &pre,
            config: &cfg,
            base: None,
        };
        match KIND.parse(&input) {
            ParseOutcome::Parsed(o) => {
                let m = o.model.expect("model");
                let f = m.as_any().downcast_ref::<GraphModel>().expect("graph").clone();
                let mut diags = o.diagnostics;
                diags.extend(f.validate());
                (f, o.cst.expect("cst"), diags)
            }
            ParseOutcome::NotYetImplemented => panic!("parse"),
        }
    }

    fn run(src: &str, cmd: &ModelCommand) -> String {
        let (f, cst, _) = parse(src);
        let edits = KIND
            .plan_edits(&f, &cst, cmd)
            .unwrap_or_else(|| panic!("no minimal plan for {cmd:?}"));
        apply_edits(src, &edits).expect("edits apply")
    }

    fn eid(f: &GraphModel, name: &str) -> ElementId {
        f.nodes
            .get(name)
            .map(|n| n.eid)
            .or_else(|| f.subgraph(name).map(|s| s.eid))
            .expect(name)
    }

    fn layout(f: &GraphModel) -> Geometry {
        let empty = Geometry::default();
        let opts = LayoutOptions {
            measurer: &ApproxMeasurer,
            node_spacing: 50.0,
            rank_spacing: 50.0,
            fixed: &empty,
            place: &[],
        };
        let mut g = KIND.auto_layout(f, &opts);
        KIND.reroute(f, &mut g, &ApproxMeasurer);
        g
    }

    fn codes(d: &[Diagnostic]) -> Vec<&'static str> {
        d.iter().map(|d| d.code).collect()
    }

    #[test]
    fn a_node_listed_in_two_lanes_warns_and_the_first_lane_wins() {
        let src = "swimlane-beta LR\n    subgraph a\n        x[X]\n    end\n    subgraph b\n        x\n    end\n";
        let (f, _, d) = parse(src);
        assert_eq!(f.nodes["x"].parent.as_deref(), Some("a"));
        assert_eq!(codes(&d), ["node-in-two-lanes", "lane-emptied"]);
        assert!(d.iter().all(|d| d.severity == Severity::Warning));
    }

    #[test]
    fn a_nested_subgraph_warns_and_an_empty_lane_does_not() {
        let src = "swimlane-beta TB\n    subgraph a\n        subgraph inner\n            x\n        end\n    end\n    subgraph idle\n    end\n";
        let (_, _, d) = parse(src);
        assert_eq!(codes(&d), ["nested-lane"]);
    }

    #[test]
    fn clean_documents_have_no_diagnostics() {
        assert!(parse(SRC).2.is_empty());
        for t in KIND.templates() {
            assert!(parse(t.source).2.is_empty(), "{}", t.name);
        }
    }

    #[test]
    fn every_node_lies_inside_its_lane_band_and_lanes_follow_source_order() {
        for dir in ["LR", "RL", "TB", "BT"] {
            let src = SRC.replace("LR", dir);
            let (f, _, _) = parse(&src);
            let g = layout(&f);
            let horizontal = matches!(dir, "LR" | "RL");
            let mut last = f64::MIN;
            for l in lanes(&f) {
                let band = g.rects[&l.eid];
                let (_, cr) = axes(band, horizontal);
                assert!(cr.0 >= last - 1e-6, "{dir}: lanes overlap");
                last = cr.1;
                for n in f.nodes.values().filter(|n| n.parent.as_deref() == Some(&l.name)) {
                    let r = g.rects[&n.eid];
                    assert!(
                        r.x0 >= band.x0 - 1e-6
                            && r.x1 <= band.x1 + 1e-6
                            && r.y0 >= band.y0 - 1e-6
                            && r.y1 <= band.y1 + 1e-6,
                        "{dir}: {} outside {}: {r:?} vs {band:?}",
                        n.name,
                        l.name
                    );
                }
            }
        }
    }

    #[test]
    fn the_corpus_lays_out_with_every_node_in_its_lane() {
        for file in alp_testkit::corpus::list("swimlane") {
            let (f, _, d) = parse(&file.text);
            if d.iter().any(|d| d.severity == Severity::Error) {
                continue;
            }
            let g = layout(&f);
            let lane_list = lanes(&f);
            for n in f.nodes.values() {
                assert!(g.rects.contains_key(&n.eid), "{}: {} has no rect", file.name, n.name);
                if let Some(l) = top_lane(&f, n.parent.as_deref()).and_then(|x| f.subgraph(x)) {
                    let (b, r) = (g.rects[&l.eid], g.rects[&n.eid]);
                    assert!(
                        b.inflate(1e-6, 1e-6).contains_rect(r),
                        "{}: {} outside lane {}",
                        file.name,
                        n.name,
                        l.name
                    );
                }
            }
            for l in &lane_list {
                assert!(g.rects.contains_key(&l.eid), "{}: lane {} has no rect", file.name, l.name);
            }
        }
    }

    #[test]
    fn lane_reorder_moves_the_block_and_nothing_else() {
        let (f, _, _) = parse(SRC);
        let cmd = ModelCommand::Reorder {
            id: eid(&f, "c"),
            before: Some(eid(&f, "a")),
        };
        let out = run(SRC, &cmd);
        let want = "swimlane-beta LR\n    subgraph c [Gamma]\n        c1[Last]\n    end\n    subgraph a [Alpha]\n        a1[First]\n        a2[Second]\n    end\n    subgraph b [Beta]\n        b1{Check?}\n    end\n    a1 --> a2 --> b1\n    b1 -->|yes| c1\n";
        assert_eq!(out, want);
        let (g, _, _) = parse(&out);
        assert_eq!(lanes(&g).iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["c", "a", "b"]);
    }

    #[test]
    fn a_node_alone_on_its_line_moves_into_another_lane() {
        let src = "swimlane-beta LR\n    subgraph a\n        a1[First]\n    end\n    subgraph b\n        b1[Second]\n    end\n    orphan[Loose]\n";
        let (f, _, _) = parse(src);
        let cmd = ModelCommand::Reparent {
            ids: vec![eid(&f, "orphan")],
            parent: Some(eid(&f, "b")),
        };
        assert_eq!(
            run(src, &cmd),
            "swimlane-beta LR\n    subgraph a\n        a1[First]\n    end\n    subgraph b\n        b1[Second]\n        orphan[Loose]\n    end\n"
        );
    }

    #[test]
    fn a_new_lane_gets_a_lane_id_and_the_label_lane() {
        let cmd = ModelCommand::AddElement {
            kind: alp_core::model::ElementKind::new("lane"),
            id_hint: None,
            props: vec![("title".into(), PropValue::Str("Lane".into()))],
            parent: None,
        };
        let out = run(SRC, &cmd);
        assert!(out.contains("subgraph lane1 [Lane]\n    end\n"), "{out}");
        assert_eq!(out.lines().count(), SRC.lines().count() + 2, "{out}");
    }

    #[test]
    fn dragging_a_lane_past_its_neighbour_reorders_it() {
        let (f, _, _) = parse(SRC);
        let g = layout(&f);
        let a = g.rects[&eid(&f, "a")];
        let b = g.rects[&eid(&f, "b")];
        // Lane `a` dropped so that its centre is below lane `b`'s centre (LR: lanes are rows).
        let moved = a + kurbo::Vec2::new(0.0, b.center().y - a.center().y + 10.0);
        let mut g2 = g.clone();
        g2.rects.insert(eid(&f, "a"), moved);
        let cmd = KIND.placement_command(&f, &g2, &[(eid(&f, "a"), moved)], &ApproxMeasurer);
        assert_eq!(
            cmd,
            Some(ModelCommand::Reorder {
                id: eid(&f, "a"),
                before: Some(eid(&f, "c"))
            })
        );
        // Dropped where it was: no command.
        assert_eq!(KIND.placement_command(&f, &g, &[(eid(&f, "a"), a)], &ApproxMeasurer), None);
    }

    fn scene_of(f: &GraphModel, g: &Geometry, lod: Lod) -> Scene {
        let empty = std::collections::HashMap::new();
        let pre = parse_preamble("");
        let _ = pre;
        let json = serde_json::json!({});
        let cfg = EffectiveConfig::resolve(
            ConfigSources {
                frontmatter: &json,
                directives: &json,
                site: &json,
            },
            &KIND.defaults(),
        );
        let cx = SceneContext {
 styles: alp_core::no_styles(),
            lod,
            visible: None,
            preview: &empty,
            measurer: &ApproxMeasurer,
            config: &cfg,
        };
        KIND.build_scene(f, g, &cx)
    }

    #[test]
    fn the_scene_draws_bands_headers_and_hand_off_dots() {
        let (f, _, _) = parse(SRC);
        let g = layout(&f);
        let full = scene_of(&f, &g, Lod::Full);
        let texts: Vec<String> = full
            .prims
            .iter()
            .filter_map(|p| match p {
                Prim::Group { children, .. } => children.iter().find_map(|c| match c {
                    Prim::Text { text, .. } => Some(text.clone()),
                    _ => None,
                }),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["Alpha", "Beta", "Gamma"]);
        // a1 --> a2 stays in a lane, a2 --> b1 and b1 --> c1 cross one band edge each.
        let dots = full
            .prims
            .iter()
            .filter(|p| matches!(p, Prim::Path { fill: Some(_), stroke: None, path } if path.bounding_box().width() < 8.0))
            .count();
        assert_eq!(dots, 2, "hand-off dots");
        assert!(scene_of(&f, &g, Lod::Plain).len() < full.len());
    }

    #[test]
    fn nodes_outside_every_lane_get_a_trailing_unassigned_band() {
        let (f, _, _) = parse("swimlane-beta TB\n    subgraph a\n        x\n    end\n    y\n    x --> y\n");
        let g = layout(&f);
        let (x, y) = (g.rects[&eid(&f, "x")], g.rects[&eid(&f, "y")]);
        assert!(y.x0 >= x.x1, "the unassigned node sits in a band after the lane");
        let full = scene_of(&f, &g, Lod::Full);
        let has_title = full.prims.iter().any(|p| match p {
            Prim::Group { children, .. } => children
                .iter()
                .any(|c| matches!(c, Prim::Text { text, .. } if text == UNASSIGNED)),
            _ => false,
        });
        assert!(has_title);
    }

    #[test]
    fn an_empty_lane_still_gets_a_band_and_nested_boxes_a_rectangle() {
        let (f, _, _) = parse(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/swimlane/x-empty-lane.mmd")).unwrap());
        let g = layout(&f);
        assert_eq!(lanes(&f).len(), 3);
        assert!(lanes(&f).iter().all(|l| g.rects.contains_key(&l.eid)));
        let (f, _, _) = parse(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/swimlane/x-nested-box.mmd")).unwrap());
        let g = layout(&f);
        let (bx, r1) = (g.rects[&eid(&f, "review")], g.rects[&eid(&f, "r1")]);
        assert!(bx.contains_rect(r1));
    }

    #[test]
    fn a_new_node_is_placed_in_its_lane_clear_of_the_others() {
        let (f, _, _) = parse(SRC);
        let g = layout(&f);
        let src2 = SRC.replace("        b1{Check?}\n", "        b1{Check?}\n        b2[Extra]\n");
        let (f2, _, _) = parse(&src2);
        let new = eid(&f2, "b2");
        let mut fixed = Geometry::default();
        for n in f.nodes.values() {
            fixed.rects.insert(eid(&f2, &n.name), g.rects[&n.eid]);
        }
        for l in lanes(&f) {
            fixed.rects.insert(eid(&f2, &l.name), g.rects[&l.eid]);
        }
        let opts = LayoutOptions {
            measurer: &ApproxMeasurer,
            node_spacing: 50.0,
            rank_spacing: 50.0,
            fixed: &fixed,
            place: &[new],
        };
        let laid = KIND.auto_layout(&f2, &opts);
        let r = laid.rects[&new];
        let lane = g.rects[&eid(&f, "b")];
        assert!((r.center().y - lane.center().y).abs() < 1.0, "centred in the row of lane b");
        for n in f.nodes.values() {
            assert!(!overlaps(r, g.rects[&n.eid]), "overlaps {}", n.name);
        }
    }

    /// The element summary of every corpus document, kept in `swimlane/snapshots/
    /// corpus_summary.txt`. Review the diff after a change; regenerate with
    /// `ALPANA_UPDATE_SNAPSHOTS=1 cargo test -p alp-diagrams swimlane::`.
    #[test]
    fn corpus_model_summary_snapshot() {
        let mut out = String::new();
        for file in alp_testkit::corpus::list("swimlane") {
            let (f, _, d) = parse(&file.text);
            let errors = d.iter().filter(|d| d.severity == Severity::Error).count();
            out.push_str(&format!("== {} ({errors} errors, {} warnings)\n", file.name, d.len() - errors));
            out.push_str(&format!("direction {:?}\n", f.direction.map(|d| d.as_str()).unwrap_or("-")));
            for l in lanes(&f) {
                let members: Vec<&str> = f
                    .nodes
                    .values()
                    .filter(|n| top_lane(&f, n.parent.as_deref()) == Some(l.name.as_str()))
                    .map(|n| n.name.as_str())
                    .collect();
                out.push_str(&format!("lane {} {:?}: {}\n", l.name, l.title.text, members.join(" ")));
            }
            let loose: Vec<&str> = f.nodes.values().filter(|n| n.parent.is_none()).map(|n| n.name.as_str()).collect();
            if !loose.is_empty() {
                out.push_str(&format!("unassigned: {}\n", loose.join(" ")));
            }
            for e in &f.edges {
                out.push_str(&format!("edge {} -> {} {:?}\n", e.from, e.to, e.label.as_ref().map(|l| l.text.as_str()).unwrap_or("")));
            }
        }
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/swimlane/snapshots/corpus_summary.txt");
        if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
            std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
            std::fs::write(path, &out).unwrap();
        }
        let want = std::fs::read_to_string(path).expect("run with ALPANA_UPDATE_SNAPSHOTS=1 to create the snapshot");
        assert!(want == out, "the corpus summary changed; review it, then regenerate the snapshot\n{out}");
    }
}

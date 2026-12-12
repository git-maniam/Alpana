//! Layout tests: ports decide placement, `align` and groups behave, incremental placement keeps
//! what is fixed.

use super::layout::auto_layout;
use super::model::Architecture;
use super::KIND;
use alp_core::layout::{Geometry, LayoutOptions};
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::preamble::parse_preamble;
use alp_render::text::ApproxMeasurer;
use kurbo::Rect;

fn parse(src: &str) -> Architecture {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &KIND.defaults(),
    );
    let input = ParseInput { src, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    let alp_core::kind::ParseOutcome::Parsed(out) = KIND.parse(&input) else { panic!() };
    out.model.unwrap().as_any().downcast_ref::<Architecture>().unwrap().clone()
}

fn layout(m: &Architecture) -> Geometry {
    let fixed = Geometry::default();
    auto_layout(m, &LayoutOptions { measurer: &ApproxMeasurer, node_spacing: 50.0, rank_spacing: 50.0, fixed: &fixed, place: &[] })
}

fn rect(m: &Architecture, g: &Geometry, id: &str) -> Rect {
    g.rects[&m.eid_of(id).unwrap()]
}

#[test]
fn sides_decide_placement() {
    let m = parse("architecture-beta\n    service a(server)\n    service b(server)\n    service c(server)\n    service d(server)\n    a:R -- L:b\n    a:B -- T:c\n    c:L -- R:d\n");
    let g = layout(&m);
    let (a, b, c, d) = (rect(&m, &g, "a"), rect(&m, &g, "b"), rect(&m, &g, "c"), rect(&m, &g, "d"));
    assert!(b.x0 > a.x1 && (b.center().y - a.center().y).abs() < 1.0, "b right of a: {a:?} {b:?}");
    assert!(c.y0 > a.y1 && (c.center().x - a.center().x).abs() < 1.0, "c below a");
    assert!(d.x1 < c.x0 && (d.center().y - c.center().y).abs() < 1.0, "d left of c");
}

#[test]
fn align_puts_members_on_a_row_and_a_column() {
    let m = parse("architecture-beta\n    service a(server)\n    service b(server)\n    service c(server)\n    service p(server)\n    a:B --> T:p\n    b:B --> T:p\n    align row a b c\n");
    let g = layout(&m);
    let ys: Vec<f64> = ["a", "b", "c"].iter().map(|i| rect(&m, &g, i).center().y).collect();
    assert!(ys.iter().all(|y| (y - ys[0]).abs() < 1.0), "one row: {ys:?}");
    let xs: Vec<f64> = ["a", "b", "c"].iter().map(|i| rect(&m, &g, i).x0).collect();
    assert!(xs[0] != xs[1] && xs[1] != xs[2] && xs[0] != xs[2], "distinct columns: {xs:?}");
    let m = parse("architecture-beta\n    service a(server)\n    service b(server)\n    align column a b\n");
    let g = layout(&m);
    assert!((rect(&m, &g, "a").center().x - rect(&m, &g, "b").center().x).abs() < 1.0);
}

#[test]
fn nodes_never_overlap_and_groups_frame_their_members() {
    for src in [
        "architecture-beta\n    group g[G]\n    service a(server) in g\n    service b(server) in g\n    service c(server)\n    a:R -- L:b\n    b:R -- L:c\n    c:R -- L:a\n",
        include_str!("../../../../corpus/architecture/x-hld-aws-three-tier.mmd"),
        include_str!("../../../../corpus/architecture/x-hld-gcp-data-platform.mmd"),
        include_str!("../../../../corpus/architecture/004-grid-layouts-combining-row-and-column.mmd"),
    ] {
        let m = parse(src);
        let g = layout(&m);
        let nodes: Vec<(String, Rect)> = m.services.iter().map(|s| s.id.clone()).chain(m.junctions.iter().map(|j| j.id.clone())).map(|id| { let r = rect(&m, &g, &id); (id, r) }).collect();
        for (i, (ia, a)) in nodes.iter().enumerate() {
            for (ib, b) in &nodes[i + 1..] {
                let overlap = a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;
                assert!(!overlap, "{ia} overlaps {ib} in\n{src}");
            }
        }
        for grp in &m.groups {
            let fr = g.rects[&grp.eid];
            for s in m.services.iter().filter(|s| s.parent.as_deref() == Some(&grp.id)) {
                let r = rect(&m, &g, &s.id);
                assert!(fr.x0 <= r.x0 && fr.y0 <= r.y0 && fr.x1 >= r.x1 && fr.y1 >= r.y1, "{} outside {}", s.id, grp.id);
            }
        }
        // A frame holds only its own members: no overlap with a sibling frame or a foreign service.
        let inside = |id: &str, gid: &str| {
            let mut cur = m.parent_of(id);
            while let Some(p) = cur {
                if p == gid {
                    return true;
                }
                cur = m.parent_of(p);
            }
            false
        };
        let overlap = |a: Rect, b: Rect| a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;
        for grp in &m.groups {
            let fr = g.rects[&grp.eid];
            for (id, r) in &nodes {
                if !inside(id, &grp.id) {
                    assert!(!overlap(fr, *r), "frame {} overlaps {id} in\n{src}", grp.id);
                }
            }
            for other in &m.groups {
                if other.id != grp.id && !inside(&other.id, &grp.id) && !inside(&grp.id, &other.id) {
                    assert!(!overlap(fr, g.rects[&other.eid]), "frames {} and {} overlap in\n{src}", grp.id, other.id);
                }
            }
        }
        assert!(m.edges.iter().all(|e| g.routes.contains_key(&e.eid)));
    }
}

#[test]
fn groups_follow_dragged_nodes_on_reroute() {
    let m = parse("architecture-beta\n    group g[G]\n    service a(server) in g\n    service b(server)\n    a:R -- L:b\n");
    let mut g = layout(&m);
    let a = m.eid_of("a").unwrap();
    let moved = g.rects[&a] + kurbo::Vec2::new(0.0, 300.0);
    g.rects.insert(a, moved);
    KIND.reroute(&m, &mut g, &ApproxMeasurer);
    let fr = g.rects[&m.eid_of("g").unwrap()];
    assert!(fr.y1 >= moved.y1, "frame grew to hold the moved node");
}

#[test]
fn incremental_placement_keeps_fixed_nodes_and_uses_the_named_side() {
    let m0 = parse("architecture-beta\n    service a(server)\n    service b(server)\n    a:R -- L:b\n");
    let g0 = layout(&m0);
    let m1 = parse("architecture-beta\n    service a(server)\n    service b(server)\n    service c(server)\n    a:R -- L:b\n    b:B -- T:c\n");
    let mut fixed = Geometry::default();
    for id in ["a", "b"] {
        fixed.rects.insert(m1.eid_of(id).unwrap(), rect(&m0, &g0, id));
    }
    let c = m1.eid_of("c").unwrap();
    let g1 = auto_layout(&m1, &LayoutOptions { measurer: &ApproxMeasurer, node_spacing: 50.0, rank_spacing: 50.0, fixed: &fixed, place: &[c] });
    assert_eq!(g1.rects[&m1.eid_of("a").unwrap()], rect(&m0, &g0, "a"));
    let (b, cr) = (rect(&m1, &g1, "b"), g1.rects[&c]);
    assert!(cr.y0 > b.y1, "c is below b: {b:?} {cr:?}");
}

/// Frames are nested or apart, never crossing; a service sits only in its own groups' frames.
#[test]
fn nested_frames_never_cross_each_other() {
    for file in [
        include_str!("../../../../corpus/architecture/x-hld-aws-three-tier.mmd"),
        include_str!("../../../../corpus/architecture/x-hld-azure-web-app.mmd"),
        include_str!("../../../../corpus/architecture/x-hld-gcp-data-platform.mmd"),
    ] {
        let m = parse(file);
        let g = layout(&m);
        let frames: Vec<(&str, Rect)> = m.groups.iter().map(|x| (x.id.as_str(), rect(&m, &g, &x.id))).collect();
        let inside = |a: Rect, b: Rect| a.x0 >= b.x0 - 0.5 && a.y0 >= b.y0 - 0.5 && a.x1 <= b.x1 + 0.5 && a.y1 <= b.y1 + 0.5;
        let apart = |a: Rect, b: Rect| a.x1 <= b.x0 || b.x1 <= a.x0 || a.y1 <= b.y0 || b.y1 <= a.y0;
        for (i, (ia, ra)) in frames.iter().enumerate() {
            for (ib, rb) in &frames[i + 1..] {
                assert!(inside(*ra, *rb) || inside(*rb, *ra) || apart(*ra, *rb), "{ia} and {ib} cross: {ra:?} {rb:?}");
            }
        }
        for s in &m.services {
            let r = rect(&m, &g, &s.id);
            for (gid, fr) in &frames {
                let mine = {
                    let mut cur = s.parent.as_deref();
                    let mut hit = false;
                    while let Some(p) = cur {
                        if p == *gid {
                            hit = true;
                        }
                        cur = m.parent_of(p);
                    }
                    hit
                };
                assert!(mine || apart(r, *fr), "{} intrudes into {gid}", s.id);
            }
        }
    }
}

//! Layout, gestures, scene and refusal tests for Timeline.

use super::layout::layout;
use super::model::Timeline;
use super::place;
use super::scene::build_scene;
use super::tests::parse;
use alp_core::layout::{DragAxis, Geometry, SceneContext};
use alp_core::model::{DiagramModel, ElementKind, ModelCommand, ModelError, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_render::text::ApproxMeasurer;
use alp_render::{Lod, Prim};
use kurbo::{Point, Vec2};
use std::collections::HashMap;

const SRC: &str = "timeline\n    section A\n        2002 : LinkedIn\n        2004 : Facebook : Google\n    section B\n        2010 : Instagram\n    section C\n";
const TD: &str = "timeline TD\n    section A\n        2002 : LinkedIn\n        2004 : Facebook : Google\n    section B\n        2010 : Instagram\n";

fn model(src: &str) -> (Timeline, Geometry) {
    let (t, _) = parse(src);
    let g = layout(&t, &ApproxMeasurer);
    (t, g)
}

fn id(t: &Timeline, label: &str) -> ElementId {
    t.elements()
        .iter()
        .find(|e| e.label == label)
        .unwrap_or_else(|| panic!("no {label}"))
        .id
}

#[test]
fn left_to_right_columns_sections_over_periods_events_stacked() {
    let (t, g) = model(SRC);
    let (a, p2002, p2004, p2010) = (
        g.rects[&id(&t, "A")],
        g.rects[&id(&t, "2002")],
        g.rects[&id(&t, "2004")],
        g.rects[&id(&t, "2010")],
    );
    assert!(p2002.x1 < p2004.x0 && p2004.x1 < p2010.x0, "one column per period");
    assert!(a.x0 == p2002.x0 && a.x1 >= p2004.x1, "a section spans its periods");
    assert!(a.y1 < p2002.y0, "sections sit above the periods");
    assert_eq!(p2002.y0, p2004.y0, "periods share a row");
    let (fb, gg) = (g.rects[&id(&t, "Facebook")], g.rects[&id(&t, "Google")]);
    assert!(p2004.y1 < fb.y0 && fb.y1 < gg.y0 && fb.x0 == p2004.x0);
    // An empty section still has a column.
    let c = g.rects[&id(&t, "C")];
    assert!(c.x0 > p2010.x1 && c.width() > 100.0);
}

#[test]
fn top_to_bottom_rows_with_events_to_the_right() {
    let (t, g) = model(TD);
    let (a, p2002, p2004) = (g.rects[&id(&t, "A")], g.rects[&id(&t, "2002")], g.rects[&id(&t, "2004")]);
    assert!(a.x1 < p2002.x0, "sections are a column on the left");
    assert!(p2002.y1 < p2004.y0 && p2002.x0 == p2004.x0);
    assert!(a.y0 == p2002.y0 && a.y1 >= p2004.y1);
    let (fb, gg) = (g.rects[&id(&t, "Facebook")], g.rects[&id(&t, "Google")]);
    assert!(fb.x0 > p2004.x1 && fb.y0 == p2004.y0 && gg.x0 > fb.x1);
}

#[test]
fn rectangles_are_unique_positive_and_deterministic() {
    for src in [SRC, TD, "timeline\n    1 : a\n    2\n    section S\n"] {
        let (t, g) = model(src);
        for e in t.elements() {
            let r = g.rects.get(&e.id).unwrap_or_else(|| panic!("{}", e.label));
            assert!(r.width() > 0.0 && r.height() > 0.0);
        }
        assert_eq!(g, layout(&t, &ApproxMeasurer));
    }
    assert!(layout(&Timeline::new(), &ApproxMeasurer).rects.is_empty());
}

#[test]
fn behaviour_per_element() {
    let (t, _) = model(SRC);
    for who in ["A", "2002"] {
        let b = place::behaviour(&t, id(&t, who));
        assert_eq!(b.drag, DragAxis::Horizontal);
        assert!(b.resize.is_empty());
    }
    let e = place::behaviour(&t, id(&t, "Google"));
    assert_eq!(e.drag, DragAxis::Free);
    assert!(e.resize.is_empty());
    let (t, _) = model(TD);
    assert_eq!(place::behaviour(&t, id(&t, "2002")).drag, DragAxis::Vertical);
}

#[test]
fn a_dragged_period_reorders_or_changes_section() {
    let (t, g) = model(SRC);
    let (p2002, p2004, p2010) = (id(&t, "2002"), id(&t, "2004"), id(&t, "2010"));
    let r = g.rects[&p2002];
    // Past 2004 but still in section A: the end of A.
    let to = r + Vec2::new(g.rects[&p2004].center().x - r.center().x + 20.0, 0.0);
    assert_eq!(
        place::placement(&t, &g, &[(p2002, to)]),
        Some(ModelCommand::Reorder { id: p2002, before: None })
    );
    // Over 2010 in section B, left of its centre: in front of it.
    let to = r + Vec2::new(g.rects[&p2010].x0 + 10.0 - r.center().x, 0.0);
    assert_eq!(
        place::placement(&t, &g, &[(p2002, to)]),
        Some(ModelCommand::Reorder { id: p2002, before: Some(p2010) })
    );
    // Over 2010, right of its centre: the end of section B.
    let to = r + Vec2::new(g.rects[&p2010].x1 - 10.0 - r.center().x, 0.0);
    assert_eq!(
        place::placement(&t, &g, &[(p2002, to)]),
        Some(ModelCommand::Reparent { ids: vec![p2002], parent: Some(id(&t, "B")) })
    );
    // Into the empty section C.
    let to = r + Vec2::new(g.rects[&id(&t, "C")].center().x - r.center().x, 0.0);
    assert_eq!(
        place::placement(&t, &g, &[(p2002, to)]),
        Some(ModelCommand::Reparent { ids: vec![p2002], parent: Some(id(&t, "C")) })
    );
    // Not moved: no command.
    assert_eq!(place::placement(&t, &g, &[(p2002, r + Vec2::new(3.0, 0.0))]), None);
}

#[test]
fn a_dragged_section_is_reordered_by_its_centre() {
    let (t, g) = model(SRC);
    let (a, b) = (id(&t, "A"), id(&t, "B"));
    let ra = g.rects[&a];
    let to = ra + Vec2::new(g.rects[&b].center().x - ra.center().x + 5.0, 0.0);
    assert_eq!(
        place::placement(&t, &g, &[(a, to)]),
        Some(ModelCommand::Reorder { id: a, before: Some(id(&t, "C")) })
    );
    let rc = g.rects[&id(&t, "C")];
    let c = id(&t, "C");
    let to = rc + Vec2::new(g.rects[&a].x0 - rc.center().x, 0.0);
    assert_eq!(
        place::placement(&t, &g, &[(c, to)]),
        Some(ModelCommand::Reorder { id: c, before: Some(a) })
    );
}

#[test]
fn a_dragged_event_reorders_or_moves_to_another_period() {
    let (t, g) = model(SRC);
    let (fb, gg, ig) = (id(&t, "Facebook"), id(&t, "Google"), id(&t, "Instagram"));
    // Below Google in its own period: the end.
    let r = g.rects[&fb];
    let to = r + Vec2::new(0.0, g.rects[&gg].y1 - r.center().y + 5.0);
    assert_eq!(
        place::placement(&t, &g, &[(fb, to)]),
        Some(ModelCommand::Reorder { id: fb, before: None })
    );
    // Onto the column of 2010, above its event: in front of Instagram.
    let ri = g.rects[&ig];
    let to = r + Vec2::new(ri.center().x - r.center().x, ri.y0 + 2.0 - r.center().y);
    assert_eq!(
        place::placement(&t, &g, &[(fb, to)]),
        Some(ModelCommand::Reorder { id: fb, before: Some(ig) })
    );
    // Onto the column of 2002 (one event), below it: the end of that period.
    let r02 = g.rects[&id(&t, "LinkedIn")];
    let to = r + Vec2::new(r02.center().x - r.center().x, r02.y1 + 40.0 - r.center().y);
    assert_eq!(
        place::placement(&t, &g, &[(fb, to)]),
        Some(ModelCommand::Reparent { ids: vec![fb], parent: Some(id(&t, "2002")) })
    );
}

fn add(kind: &str) -> ModelCommand {
    ModelCommand::AddElement {
        kind: ElementKind::new(kind),
        id_hint: None,
        props: vec![("label".into(), PropValue::Str("N".into()))],
        parent: None,
    }
}

fn slot_of(cmd: &ModelCommand) -> (Option<i64>, Option<ElementId>, bool) {
    match cmd {
        ModelCommand::AddElement { props, parent, .. } => (
            props.iter().find_map(|(k, v)| match (k.as_str(), v) {
                ("index", PropValue::Int(i)) => Some(*i),
                _ => None,
            }),
            *parent,
            props.iter().any(|(k, _)| k == "loose"),
        ),
        _ => panic!("not an add"),
    }
}

#[test]
fn slot_command_reads_group_and_index_from_the_point() {
    let (t, g) = model(SRC);
    let (p2002, p2004) = (g.rects[&id(&t, "2002")], g.rects[&id(&t, "2004")]);
    // A period between 2002 and 2004.
    let at = Point::new((p2002.x1 + p2004.x0) / 2.0, p2002.center().y);
    let cmd = place::slot(&t, &g, &add("period"), at).unwrap();
    assert_eq!(slot_of(&cmd), (Some(1), Some(id(&t, "A")), false));
    // A period in the empty section C.
    let at = Point::new(g.rects[&id(&t, "C")].center().x, 0.0);
    let cmd = place::slot(&t, &g, &add("period"), at).unwrap();
    assert_eq!(slot_of(&cmd), (Some(0), Some(id(&t, "C")), false));
    // A section after B (the point is past B's middle).
    let rb = g.rects[&id(&t, "B")];
    let cmd = place::slot(&t, &g, &add("section"), Point::new(rb.x1 - 5.0, 0.0)).unwrap();
    assert_eq!(slot_of(&cmd), (Some(2), None, false));
    // An event between Facebook and Google, and one below the last.
    let (fb, gg) = (g.rects[&id(&t, "Facebook")], g.rects[&id(&t, "Google")]);
    let at = Point::new(fb.center().x, (fb.y1 + gg.y0) / 2.0);
    let cmd = place::slot(&t, &g, &add("event"), at).unwrap();
    assert_eq!(slot_of(&cmd), (Some(1), Some(id(&t, "2004")), false));
    let at = Point::new(fb.center().x, gg.y1 + 30.0);
    assert_eq!(slot_of(&place::slot(&t, &g, &add("event"), at).unwrap()).0, Some(2));
    // Other commands are left alone.
    let del = ModelCommand::RemoveElements { ids: vec![], keep_children: false };
    assert_eq!(place::slot(&t, &g, &del, at), None);
}

#[test]
fn slot_for_loose_periods_and_empty_diagrams() {
    let (t, g) = model("timeline\n    1 : a\n    2\n");
    let r = g.rects[&id(&t, "2")];
    let cmd = place::slot(&t, &g, &add("period"), Point::new(r.x1 + 50.0, 10.0)).unwrap();
    assert_eq!(slot_of(&cmd), (Some(2), None, true));
    let (t, g) = model("timeline\n");
    let cmd = place::slot(&t, &g, &add("period"), Point::ZERO).unwrap();
    assert_eq!(slot_of(&cmd), (Some(0), None, true));
    // No period: the event command is left as it is, and apply refuses it.
    let cmd = place::slot(&t, &g, &add("event"), Point::ZERO).unwrap();
    let mut m = t.clone();
    assert_eq!(m.apply(&cmd), Err(ModelError::Invalid("Add a time period first.".into())));
}

#[test]
fn top_to_bottom_slots_use_y() {
    let (t, g) = model(TD);
    let (p2002, p2004) = (g.rects[&id(&t, "2002")], g.rects[&id(&t, "2004")]);
    let at = Point::new(p2002.center().x, (p2002.y1 + p2004.y0) / 2.0);
    let cmd = place::slot(&t, &g, &add("period"), at).unwrap();
    assert_eq!(slot_of(&cmd), (Some(1), Some(id(&t, "A")), false));
    let (fb, gg) = (g.rects[&id(&t, "Facebook")], g.rects[&id(&t, "Google")]);
    let at = Point::new((fb.x1 + gg.x0) / 2.0, p2004.center().y);
    let cmd = place::slot(&t, &g, &add("event"), at).unwrap();
    assert_eq!(slot_of(&cmd), (Some(1), Some(id(&t, "2004")), false));
}

#[test]
fn the_indicator_follows_the_slot() {
    let (t, g) = model(SRC);
    let (fb, gg) = (g.rects[&id(&t, "Facebook")], g.rects[&id(&t, "Google")]);
    let (p, q) = place::indicator(&t, &g, None, Point::new(fb.center().x, gg.y0 - 1.0)).unwrap();
    assert!(p.y > fb.y1 && p.y < gg.y0 && p.y == q.y && p.x < q.x);
    let b = g.rects[&id(&t, "B")];
    let (p, q) = place::indicator(&t, &g, Some(id(&t, "A")), Point::new(b.center().x, 0.0)).unwrap();
    assert!(p.x == q.x && p.y < q.y);
    let (p, q) = place::indicator(&t, &g, Some(id(&t, "2002")), Point::new(fb.center().x, 0.0)).unwrap();
    assert!(p.x == q.x && p.y < q.y);
    assert!(place::indicator(&Timeline::new(), &Geometry::default(), None, Point::ZERO).is_none());
}

#[test]
fn refusals_carry_a_reason() {
    let (mut t, _) = model(SRC);
    for (who, key, v) in [
        ("2002", "label", ""),
        ("2002", "label", "a#b"),
        ("A", "label", "x: y"),
        ("Google", "label", "ends with:"),
    ] {
        let bad = ModelCommand::SetProperty { ids: vec![id(&t, who)], key: key.into(), value: PropValue::Str(v.into()) };
        assert!(matches!(t.apply(&bad), Err(ModelError::Invalid(_))), "{who} {v:?}");
    }
    // A section cannot be reparented; a period cannot go under a period; an event needs a period.
    let r = ModelCommand::Reparent { ids: vec![id(&t, "A")], parent: None };
    assert_eq!(t.apply(&r), Err(ModelError::Unsupported));
    let r = ModelCommand::Reparent { ids: vec![id(&t, "2002")], parent: Some(id(&t, "2004")) };
    assert!(matches!(t.apply(&r), Err(ModelError::Invalid(_))));
    let r = ModelCommand::Reparent { ids: vec![id(&t, "Google")], parent: Some(id(&t, "A")) };
    assert!(matches!(t.apply(&r), Err(ModelError::Invalid(_))));
    let c = ModelCommand::Connect { from: id(&t, "A"), to: id(&t, "B"), props: vec![] };
    assert_eq!(t.apply(&c), Err(ModelError::Unsupported));
    // A failed batch leaves the model unchanged.
    let before = t.clone();
    let batch = ModelCommand::Batch(vec![
        ModelCommand::RemoveElements { ids: vec![id(&t, "2002")], keep_children: false },
        ModelCommand::Reorder { id: ElementId(999), before: None },
    ]);
    assert!(t.apply(&batch).is_err());
    assert_eq!(t, before);
}

fn scene_of(src: &str, lod: Lod) -> alp_render::Scene {
    let (t, g) = model(src);
    let empty = serde_json::json!({});
    let fm = parse_preamble_config(src);
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &fm, directives: &empty, site: &empty },
        &super::KIND.defaults(),
    );
    let preview = HashMap::new();
    let cx = SceneContext {
 styles: alp_core::no_styles(), lod, visible: None, preview: &preview, measurer: &ApproxMeasurer, config: &cfg };
    build_scene(&t, &g, &cx)
}

fn parse_preamble_config(src: &str) -> serde_json::Value {
    alp_mermaid_common::preamble::parse_preamble(src)
        .frontmatter
        .map_or(serde_json::Value::Null, |f| f.config)
}

fn fills(scene: &alp_render::Scene) -> Vec<alp_render::Color> {
    scene
        .prims
        .iter()
        .filter_map(|p| match p {
            Prim::Path { fill: Some(f), .. } => Some(*f),
            _ => None,
        })
        .collect()
}

#[test]
fn scene_draws_text_colours_and_the_axis() {
    let theme = alp_render::mermaid_theme::theme_for("default", "classic");
    let scene = scene_of(SRC, Lod::Full);
    let texts: Vec<&str> = scene
        .prims
        .iter()
        .filter_map(|p| match p {
            Prim::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    for want in ["A", "2002", "Facebook", "Instagram"] {
        assert!(texts.contains(&want), "{want} in {texts:?}");
    }
    let f = fills(&scene);
    assert!(f.contains(&theme.c_scale[0]) && f.contains(&theme.c_scale[1]), "one colour per section");
    for lod in [Lod::Bars, Lod::Plain] {
        assert!(!scene_of(SRC, lod).is_empty());
    }
    assert!(scene_of("timeline\n", Lod::Full).is_empty());
}

#[test]
fn without_sections_each_period_has_its_colour_unless_multicolor_is_off() {
    let theme = alp_render::mermaid_theme::theme_for("default", "classic");
    let src = "timeline\n    1 : a\n    2 : b\n    3 : c\n";
    let f = fills(&scene_of(src, Lod::Full));
    for (i, c) in theme.c_scale.iter().take(3).enumerate() {
        assert!(f.contains(c), "colour {i}");
    }
    let off = format!("---\nconfig:\n  timeline:\n    disableMulticolor: true\n---\n{src}");
    let f = fills(&scene_of(&off, Lod::Full));
    assert!(f.contains(&theme.c_scale[0]) && !f.contains(&theme.c_scale[1]));
}

#[test]
fn a_dragged_section_takes_its_periods_along_in_the_preview() {
    let (t, g) = model(SRC);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &super::KIND.defaults(),
    );
    let a = id(&t, "A");
    let mut preview = HashMap::new();
    preview.insert(a, g.rects[&a] + Vec2::new(500.0, 0.0));
    let cx = SceneContext {
 styles: alp_core::no_styles(), lod: Lod::Full, visible: None, preview: &preview, measurer: &ApproxMeasurer, config: &cfg };
    let moved = build_scene(&t, &g, &cx);
    let still = scene_of(SRC, Lod::Full);
    let x_of = |s: &alp_render::Scene, want: &str| {
        s.prims.iter().find_map(|p| match p {
            Prim::Text { text, center, .. } if text == want => Some(center.x),
            _ => None,
        })
    };
    assert_eq!(x_of(&moved, "2002").unwrap(), x_of(&still, "2002").unwrap() + 500.0);
    assert_eq!(x_of(&moved, "Google").unwrap(), x_of(&still, "Google").unwrap() + 500.0);
    assert_eq!(x_of(&moved, "Instagram"), x_of(&still, "Instagram"));
}

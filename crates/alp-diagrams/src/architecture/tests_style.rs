//! Canvas-only styles in the scene (spec §5): they change drawing, never the model or the text.

use super::model::Architecture;
use super::KIND;
use alp_core::layout::{Geometry, LayoutOptions, SceneContext, StyleMap};
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::preamble::parse_preamble;
use alp_render::text::ApproxMeasurer;
use alp_render::{Lod, Prim, Scene};
use std::collections::HashMap;

const DOC: &str = "architecture-beta\n    group g[Group]\n    service a(shape:diamond)[A] in g\n    service b(server)[B]\n    a:R -[hello]-> T:b\n";

fn scene_with(styles: &StyleMap) -> Scene {
    let pre = parse_preamble(DOC);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &KIND.defaults(),
    );
    let input = ParseInput { src: DOC, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    let alp_core::kind::ParseOutcome::Parsed(out) = KIND.parse(&input) else { panic!() };
    let model = out.model.unwrap();
    let m = model.as_any().downcast_ref::<Architecture>().unwrap();
    let fixed = Geometry::default();
    let g = KIND.auto_layout(m, &LayoutOptions { measurer: &ApproxMeasurer, node_spacing: 50.0, rank_spacing: 50.0, fixed: &fixed, place: &[] });
    let preview = HashMap::new();
    KIND.build_scene(m, &g, &SceneContext { styles, lod: Lod::Full, visible: None, preview: &preview, measurer: &ApproxMeasurer, config: &cfg })
}

fn style(key: &str, props: &[(&str, &str)]) -> StyleMap {
    let mut s = StyleMap::default();
    s.insert(key.into(), props.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect());
    s
}

fn paths(s: &Scene) -> Vec<(Option<alp_render::Stroke>, usize)> {
    s.prims
        .iter()
        .filter_map(|p| match p {
            Prim::Path { stroke, path, .. } => Some((*stroke, path.elements().len())),
            _ => None,
        })
        .collect()
}

#[test]
fn dotted_dashed_width_and_colour() {
    let key = "a\u{2192}b#0";
    let plain = scene_with(&StyleMap::default());
    assert!(paths(&plain).iter().all(|(s, _)| s.is_none_or(|s| s.dash != Some((1.5, 3.0)))));
    let dotted = scene_with(&style(key, &[("line", "dotted"), ("width", "3"), ("color", "#ff0000")]));
    let hit = paths(&dotted)
        .into_iter()
        .filter_map(|(s, _)| s)
        .find(|s| s.dash == Some((1.5, 3.0)))
        .expect("a dotted stroke");
    assert_eq!((hit.width, (hit.color.0, hit.color.1, hit.color.2)), (3.0, (255, 0, 0)));
    let dashed = scene_with(&style(key, &[("line", "dashed")]));
    assert!(paths(&dashed).iter().any(|(s, _)| s.is_some_and(|s| s.dash == Some((6.0, 4.0)))));
}

#[test]
fn straight_and_curved_change_the_shape_of_the_line() {
    let key = "a\u{2192}b#0";
    let count = |props: &[(&str, &str)]| {
        let s = scene_with(&style(key, props));
        // Edge line plus its arrow head, as the path elements drawn with the edge stroke.
        paths(&s).into_iter().filter(|(st, _)| st.is_some_and(|s| s.width == 1.5 && s.dash.is_none())).map(|(_, n)| n).sum::<usize>()
    };
    let orthogonal = count(&[]);
    let straight = count(&[("curve", "straight")]);
    let curved = count(&[("curve", "curved")]);
    assert!(straight < orthogonal, "{straight} < {orthogonal}");
    assert!(curved > orthogonal, "a sampled curve has many segments: {curved}");
}

#[test]
fn label_position_follows_label_t() {
    let key = "a\u{2192}b#0";
    let at = |t: &str| {
        let s = scene_with(&style(key, &[("labelT", t)]));
        s.prims.iter().find_map(|p| match p {
            Prim::Text { center, text, .. } if text == "hello" => Some(*center),
            _ => None,
        })
        .expect("label")
    };
    let (start, end) = (at("0.1"), at("0.9"));
    assert!(end.x > start.x + 1.0, "{start:?} {end:?}");
}

#[test]
fn edge_label_has_a_background_behind_its_text() {
    let scene = scene_with(&StyleMap::default());
    let index = scene.prims.iter().position(|p| matches!(p, Prim::Text { text, .. } if text == "hello")).unwrap();
    assert!(matches!(&scene.prims[index - 1], Prim::Path { fill: Some(color), stroke: None, .. } if color.3 == 255));
}

#[test]
fn group_frame_and_shape_tint() {
    let s = scene_with(&style("g", &[("frame.stroke", "#00aa00"), ("frame.dash", "solid"), ("frame.fill", "#00aa0020")]));
    let frame = s.prims.iter().find_map(|p| match p {
        Prim::Path { fill: Some(f), stroke: Some(st), .. } if f.3 == 0x20 => Some(*st),
        _ => None,
    });
    let st = frame.expect("a filled frame");
    assert_eq!((st.color.1, st.dash), (0xaa, None));
    let s = scene_with(&style("a", &[("shape.stroke", "#0000ff")]));
    assert!(s.prims.iter().any(|p| matches!(p, Prim::Icon { code, tint, .. } if code == "shape:diamond" && tint.2 == 255 && tint.0 == 0)));
}

#[test]
fn bad_values_are_ignored() {
    let key = "a\u{2192}b#0";
    let s = scene_with(&style(key, &[("line", "wavy"), ("width", "x"), ("color", "red-ish"), ("curve", "?"), ("labelT", "nan")]));
    assert!(!s.prims.is_empty());
}

//! Parser, serializer and model tests of the Use Case kind.

use super::doc::Usecase;
use super::parser;
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{Diagnostic, Severity};

pub(super) fn parse_full(src: &str) -> (Usecase, Cst, Vec<Diagnostic>) {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &super::KIND.defaults(),
    );
    let input = ParseInput {
        src,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    match parser::parse(&input) {
        ParseOutcome::Parsed(o) => {
            let m = o.model.expect("model");
            let u = m.as_any().downcast_ref::<Usecase>().expect("usecase").clone();
            (u, o.cst.expect("cst"), o.diagnostics)
        }
        ParseOutcome::NotYetImplemented => panic!("parse"),
    }
}

pub(super) fn parse_ok(src: &str) -> Usecase {
    let (u, cst, d) = parse_full(src);
    let errs: Vec<_> = d.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(errs.is_empty(), "{errs:?}\n{src}");
    assert_eq!(cst.to_text(), src);
    u
}

pub(super) fn errors(src: &str) -> Vec<&'static str> {
    let (_, cst, d) = parse_full(src);
    assert_eq!(cst.to_text(), src, "CST is lossless");
    d.iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code)
        .collect()
}

pub(super) fn canon(u: &Usecase) -> String {
    u.serialize(&SerializeStyle::default())
}

#[test]
fn corpus_parses_without_errors_and_serializes_idempotently() {
    let mut failures = Vec::new();
    for file in alp_testkit::corpus::list("usecase") {
        let (u, _, d) = parse_full(&file.text);
        let errs: Vec<_> = d.iter().filter(|d| d.severity == Severity::Error).collect();
        if !errs.is_empty() {
            failures.push(format!("{}: {errs:?}", file.name));
            continue;
        }
        let s1 = canon(&u);
        let (u2, _, d2) = parse_full(&s1);
        let s2 = canon(&u2);
        if s1 != s2 || d2.iter().any(|d| d.severity == Severity::Error) {
            failures.push(format!("{}: unstable\n--- first\n{s1}\n--- second\n{s2}\n{d2:?}", file.name));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn header_is_required() {
    assert_eq!(errors("flowchart TD\n"), ["missing-header"]);
}

#[test]
fn nothing_may_follow_the_header() {
    assert!(errors("usecase-beta A\n").contains(&"unexpected-text"));
}

fn summary(u: &Usecase) -> String {
    use alp_core::model::PropValue;
    let m: &dyn DiagramModel = u;
    let els = m.elements();
    let name = |id| els.iter().find(|e| e.id == id).and_then(|e| e.mermaid_id.clone()).unwrap_or_default();
    let mut out = String::new();
    for e in &els {
        let ends = e.ends.map(|(a, b)| format!(" {} -> {}", name(a), name(b))).unwrap_or_default();
        let parent = e.parent.map(|p| format!(" in {}", name(p))).unwrap_or_default();
        let id = e.mermaid_id.as_deref().unwrap_or("-");
        let label = e.label.replace('\n', "\\n");
        out.push_str(&format!("  {} {id} {label:?}{parent}{ends}", e.kind.0));
        for key in ["variant", "shape", "kind", "arrow", "type", "business", "stereotype", "classes", "animation"] {
            match m.property(e.id, key) {
                Some(PropValue::Str(s)) if !s.is_empty() && s != "normal" && s != "ellipse" && s != "association" && s != "forward" && s != "rect" => out.push_str(&format!(" {key}={s}")),
                Some(PropValue::Bool(true)) if key == "business" => out.push_str(" business"),
                _ => {}
            }
        }
        out.push('\n');
    }
    out
}

/// The model of every corpus file, as a committed text file. `ALPANA_UPDATE_SNAPSHOTS=1`
/// rewrites it after an intended change.
#[test]
fn corpus_models_match_the_committed_snapshot() {
    let mut got = String::new();
    for file in alp_testkit::corpus::list("usecase") {
        got.push_str(&format!("{}\n{}", file.name, summary(&parse_full(&file.text).0)));
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/usecase/snapshots/corpus_models.txt");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(path, &got).expect("write snapshot");
    }
    let want = std::fs::read_to_string(path).unwrap_or_default();
    assert!(got == want, "corpus models changed; rerun with ALPANA_UPDATE_SNAPSHOTS=1 if intended\n--- got\n{got}");
}

fn laid_out(u: &Usecase) -> alp_core::Geometry {
    use alp_core::{Geometry, LayoutOptions};
    let fixed = Geometry::default();
    let opts = LayoutOptions {
        measurer: &alp_render::text::ApproxMeasurer,
        node_spacing: 50.0,
        rank_spacing: 50.0,
        fixed: &fixed,
        place: &[],
    };
    super::KIND.auto_layout(u, &opts)
}

#[test]
fn layout_places_every_node_apart_and_members_inside_their_boundary() {
    for file in alp_testkit::corpus::list("usecase") {
        let u = parse_full(&file.text).0;
        let g = laid_out(&u);
        let nodes: Vec<_> = u
            .entities
            .values()
            .map(|e| e.eid)
            .chain(u.jsons.iter().map(|j| j.eid))
            .chain(u.notes.iter().map(|n| n.eid))
            .collect();
        for (i, a) in nodes.iter().enumerate() {
            let ra = g.rects.get(a).unwrap_or_else(|| panic!("{}: no rect", file.name));
            for b in &nodes[i + 1..] {
                let rb = g.rects[b];
                assert!(ra.intersect(rb).area() < 1.0, "{}: nodes overlap", file.name);
            }
        }
        for e in u.entities.values() {
            if let Some(b) = e.parent.as_deref().and_then(|p| u.boundaries.iter().find(|b| b.id == p)) {
                assert!(g.rects[&b.eid].contains_rect(g.rects[&e.eid]), "{}: {} outside {}", file.name, e.id, b.id);
            }
        }
        for r in &u.rels {
            assert!(g.routes.get(&r.eid).is_some_and(|p| p.len() >= 2), "{}: no route", file.name);
        }
    }
}

#[test]
fn the_scene_draws_every_theme_and_level_of_detail() {
    use alp_core::SceneContext;
    use alp_render::Lod;
    use std::collections::HashMap;
    let src = "usecase-beta\nactor A@{ type: hollow }\nactor B\nsystemBoundary S@{ type: package }\n    U(\"Use\")\n    R[\"Rect\"]\nend\nA --> U\nU ..> : include R\nB --|> A\nA -- \"x\" --o R\nnote for U \"n\"\njson J@{ \"k\": [1, 2] }\nclassDef hot stroke-width:3px\nclass U hot\nstyle R stroke-width:4px\n";
    let (u, _, _) = parse_full(src);
    let g = laid_out(&u);
    let preview = HashMap::new();
    for theme in ["default", "dark", "forest", "neutral", "redux-color"] {
        let empty = serde_json::json!({});
        let fm = serde_json::json!({ "config": { "theme": theme } });
        let cfg = EffectiveConfig::resolve(
            ConfigSources { frontmatter: &fm["config"], directives: &empty, site: &empty },
            &super::KIND.defaults(),
        );
        let mut sizes = Vec::new();
        for lod in [Lod::Full, Lod::Bars, Lod::Plain] {
            let cx = SceneContext {
 styles: alp_core::no_styles(),
                lod,
                visible: None,
                preview: &preview,
                measurer: &alp_render::text::ApproxMeasurer,
                config: &cfg,
            };
            let scene = super::KIND.build_scene(&u, &g, &cx);
            assert!(!scene.is_empty(), "{theme} {lod:?}");
            sizes.push(scene.len());
        }
        assert!(sizes[0] > sizes[2], "{theme}: full detail draws more than plain");
    }
}

#[test]
fn every_template_parses_cleanly_and_lays_out() {
    for t in super::KIND.templates() {
        let u = parse_ok(t.source);
        assert!(!u.entities.is_empty(), "{}", t.name);
        let g = laid_out(&u);
        assert!(g.rects.len() >= u.entities.len(), "{}", t.name);
        assert_eq!(canon(&parse_ok(&canon(&u))), canon(&u), "{}", t.name);
    }
}

mod props {
    use super::*;
    use proptest::prelude::*;

    const PIECES: &[&str] = &[
        "actor ", "systemBoundary ", "end", "note for ", "json ", "classDef ", "class ", "style ",
        "A", "B", "x_1", "\"q\"", "\"`m`\"", "(", ")", "[", "]", "@{", "}", "{", ":", ",", " ",
        "\n", "\r\n", "-->", "--", "..> : include ", "--|>", "<--", "o--", "--x", "<<", ">>",
        ":::", "%%", "#40;", "<br/>", "direction LR", "accTitle: t", "accDescr {", "\u{e9}",
    ];

    proptest! {
        #[test]
        fn arbitrary_token_soup_never_panics_and_keeps_the_text(
            parts in proptest::collection::vec(0..PIECES.len(), 0..60)
        ) {
            let body: String = parts.iter().map(|i| PIECES[*i]).collect();
            let src = format!("usecase-beta\n{body}");
            let (u, cst, _) = parse_full(&src);
            prop_assert_eq!(cst.to_text(), src.clone());
            // Whatever parsed serializes to something that parses again without a panic.
            let again = canon(&u);
            let _ = parse_full(&again);
        }
    }
}

#[test]
fn actor_looks_draw_differently() {
    use alp_core::SceneContext;
    use alp_render::{Lod, Prim};
    use std::collections::HashMap;
    let count = |decl: &str| {
        let src = format!("usecase-beta\n{decl}\nU\nA --> U\n");
        let (u, _, _) = parse_full(&src);
        let g = laid_out(&u);
        let preview = HashMap::new();
        let empty = serde_json::json!({});
        let cfg = EffectiveConfig::resolve(
            ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
            &super::KIND.defaults(),
        );
        let cx = SceneContext {
            styles: alp_core::no_styles(),
            lod: Lod::Full,
            visible: None,
            preview: &preview,
            measurer: &alp_render::text::ApproxMeasurer,
            config: &cfg,
        };
        let scene = super::KIND.build_scene(&u, &g, &cx);
        let icons = scene.prims.iter().filter(|p| matches!(p, Prim::Icon { .. })).count();
        (scene.len(), icons)
    };
    let (plain, _) = count("actor A");
    let (awesome, _) = count("actor A@{ type: awesome }");
    let (business, _) = count("actor A@{ business: true }");
    assert!(awesome > plain, "awesome adds a body");
    assert_eq!(business, plain + 1, "business adds the slash");
    // An icon of a bundled pack is drawn as an icon; an unknown code keeps the figure.
    assert_eq!(count("actor A@{ icon: \"aws:arch-amazon-ec2\" }").1, 1);
    assert_eq!(count("actor A@{ icon: \"fa:user\" }"), (plain, 0));
}

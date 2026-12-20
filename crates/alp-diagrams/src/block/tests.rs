//! Tests of the Block kind: parser, serializer, corpus, layout goldens, placement and the
//! model snapshot. Minimal-edit tests are in `tests_edits.rs`; the shared conformance suites run
//! from `alp-sync`.

use super::layout;
use super::model::{Block, Kind};
use super::parser;
use super::place;
use alp_core::kind::ParseOutcome;
use alp_core::layout::Geometry;
use alp_core::model::{DiagramModel, ModelCommand, PropValue, SerializeStyle};
use alp_core::{ElementId, ParseInput};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::Severity;
use alp_render::text::ApproxMeasurer;
use kurbo::Rect;
use std::fmt::Write as _;

/// A parsed document: model, CST and the diagnostics.
pub(super) struct Parsed {
    pub b: Block,
    pub cst: Cst,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

pub(super) fn parse(src: &str) -> Parsed {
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
    let ParseOutcome::Parsed(o) = parser::parse(&input) else {
        panic!("the Block kind parses")
    };
    let pick = |sev| {
        o.diagnostics
            .iter()
            .filter(|d| d.severity == sev)
            .map(|d| d.code.to_string())
            .collect::<Vec<_>>()
    };
    let (errors, warnings) = (pick(Severity::Error), pick(Severity::Warning));
    let m = o.model.expect("model");
    let b = m.as_any().downcast_ref::<Block>().expect("a Block model").clone();
    Parsed {
        b,
        cst: o.cst.expect("cst"),
        errors,
        warnings,
    }
}

pub(super) fn canon(src: &str) -> (String, Vec<String>) {
    let p = parse(src);
    (p.b.serialize(&SerializeStyle::default()), p.errors)
}

fn names(b: &Block) -> Vec<String> {
    b.root
        .children
        .iter()
        .map(|c| {
            let it = &b.items[c];
            it.id.clone().unwrap_or_else(|| format!("<{:?}>", it.kind))
        })
        .collect()
}

#[test]
fn corpus_serialization_is_idempotent_and_error_free() {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("block")
        .into_iter()
        .map(|(f, _)| f)
        .collect();
    let mut failures = Vec::new();
    let mut n = 0;
    for file in alp_testkit::corpus::list("block") {
        if invalid.contains(&file.name) {
            continue;
        }
        n += 1;
        let (s1, e1) = canon(&file.text);
        let (s2, e2) = canon(&s1);
        if !e1.is_empty() || !e2.is_empty() || s1 != s2 {
            failures.push(format!(
                "{}: {e1:?} {e2:?}\n--- first\n{s1}\n--- second\n{s2}",
                file.name
            ));
        }
    }
    assert!(n >= 30, "the corpus is there: {n} files");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn invalid_corpus_files_report_their_code() {
    for (name, code) in alp_testkit::corpus::invalid("block") {
        let file = alp_testkit::corpus::list("block")
            .into_iter()
            .find(|f| f.name == name)
            .expect(&name);
        let p = parse(&file.text);
        assert!(p.errors.contains(&code), "{name}: {:?}", p.errors);
    }
}

#[test]
fn spans_and_container_order_follow_the_source() {
    let p = parse("block\n  columns 3\n  a[\"A label\"] b:2 c:2 d\n");
    assert!(p.errors.is_empty());
    assert_eq!(names(&p.b), ["a", "b", "c", "d"]);
    assert_eq!(p.b.items[&p.b.by_id["b"]].span, Some(2));
    assert_eq!(p.b.items[&p.b.by_id["a"]].label.as_deref(), Some("A label"));
    assert_eq!(
        canon("block\n  columns 3\n  a[\"A label\"] b:2 c:2 d\n").0,
        "block\n    columns 3\n    a[\"A label\"]\n    b:2\n    c:2\n    d\n"
    );
}

#[test]
fn composites_nest_and_own_their_columns() {
    let src = "block\n  columns 3\n  a:3\n  block:g1:2\n    columns 2\n    h i j k\n  end\n  g\n";
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let g1 = &p.b.items[&p.b.by_id["g1"]];
    assert_eq!(g1.kind, Kind::Composite);
    assert_eq!(g1.span, Some(2));
    assert_eq!(g1.scope.children.len(), 4);
    assert_eq!(g1.scope.columns, Some(super::syntax::Cols::N(2)));
    let (c, e) = canon(src);
    assert!(e.is_empty());
    assert_eq!(
        c,
        "block\n    columns 3\n    a:3\n    block:g1:2\n        columns 2\n        h\n        i\n        j\n        k\n    end\n    g\n"
    );
}

#[test]
fn a_mention_in_a_link_declares_the_block_in_the_container_of_the_statement() {
    let p = parse("block\n  x\n  block:g\n    a --> b\n  end\n  x --> a\n");
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(p.b.items[&p.b.by_id["a"]].parent, Some(p.b.by_id["g"]));
    assert_eq!(p.b.items[&p.b.by_id["b"]].parent, Some(p.b.by_id["g"]));
    assert_eq!(p.b.edges.len(), 2);
    assert_eq!(names(&p.b), ["x", "g"]);
    // Edges are written at the end of the top level.
    assert_eq!(
        canon("block\n  x\n  block:g\n    a --> b\n  end\n  x --> a\n").0,
        "block\n    x\n    block:g\n        a\n        b\n    end\n    a --> b\n    x --> a\n"
    );
}

#[test]
fn every_link_form_round_trips() {
    for op in ["-->", "---", "--o", "--x", "<-->", "==>", "===", "-.->", "-.-", "<==>", "--->"] {
        let (c, e) = canon(&format!("block\n  a b\n  a {op} b\n"));
        assert!(e.is_empty(), "{op}: {e:?}");
        let (c2, _) = canon(&c);
        assert_eq!(c, c2, "{op}");
    }
    let (c, e) = canon("block\n  a b\n  a -- \"yes\" --> b\n  a == \"two\" ==> b\n  a -. \"dots\" .-> b\n");
    assert!(e.is_empty(), "{e:?}");
    assert!(c.contains("a -- \"yes\" --> b"), "{c}");
    assert!(c.contains("a == \"two\" ==> b"), "{c}");
    assert!(c.contains("a -. \"dots\" .-> b"), "{c}");
}

#[test]
fn block_arrows_and_spaces() {
    let p = parse("block\n  columns 3\n  a<[\"x\"]>(x, down) space:2 b\n");
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let a = &p.b.items[&p.b.by_id["a"]];
    assert_eq!(a.kind, Kind::Arrow);
    assert_eq!(a.dirs.len(), 2);
    let kinds: Vec<Kind> = p.b.root.children.iter().map(|c| p.b.items[c].kind).collect();
    assert_eq!(kinds, [Kind::Arrow, Kind::Space, Kind::Node]);
    assert_eq!(p.b.items[&p.b.root.children[1]].span, Some(2));
}

#[test]
fn mermaid_quirks_are_followed() {
    // Unquoted labels, a blank after the bracket, `a:2["x"]`, `x--x` starts and empty
    // composites are errors in Mermaid 12.3; the rest are blocks.
    for bad in [
        "block\n a[hello]\n",
        "block\n a[ \"x\" ]\n",
        "block\n a:2[\"x\"]\n",
        "block\n block:g\n end\n",
        "block\n columns 0\n a\n",
        "block\n a\n end\n",
        "block\n block:g\n a\n",
        "block\n a<[\"x\"]>\n",
        "block\n a-b\n",
        "block\n a[\"`md`\"]\n",
        "block\n space:2:3\n",
    ] {
        assert!(!parse(bad).errors.is_empty(), "{bad:?} should be an error");
    }
    for ok in [
        "block\n a [\"x\"]\n",
        "block\n a[\"x\"] :2\n",
        "block\n direction LR\n a\n",
        "block\n a ~~~ b\n",
        "block\n a; b\n",
        "block\n a:0\n",
        "block\n columns 2 a b\n",
        "block\n é1 日本\n",
        "block-beta\n a\n",
        "block\n a\n %% note\n b\n",
        "block\n a\n style a\n",
    ] {
        let p = parse(ok);
        assert!(p.errors.is_empty(), "{ok:?}: {:?}", p.errors);
    }
    // The ids of `a ~~~ b` and `a; b`.
    assert_eq!(names(&parse("block\n a ~~~ b\n").b), ["a", "~~~", "b"]);
    assert_eq!(names(&parse("block\n a; b\n").b), ["a;", "b"]);
}

#[test]
fn repeated_mentions_refine_the_first_block() {
    let p = parse("block\n  a[\"x\"]\n  a((\"y\"))\n  b\n");
    assert_eq!(p.b.root.children.len(), 2);
    let a = &p.b.items[&p.b.by_id["a"]];
    assert_eq!((a.shape.as_str(), a.label.as_deref()), ("circle", Some("y")));
}

#[test]
fn a_trailing_comment_is_drawn_as_blocks_with_a_warning() {
    let p = parse("block\n  a --> b %% note\n");
    assert!(p.errors.is_empty());
    assert!(p.warnings.contains(&"trailing-comment".to_owned()), "{:?}", p.warnings);
    assert!(p.b.by_id.contains_key("%%"));
}

#[test]
fn empty_diagram_is_a_warning_not_an_error() {
    let p = parse("block\n");
    assert!(p.errors.is_empty());
    assert!(p.b.validate().iter().any(|d| d.code == "empty-diagram"));
}

#[test]
fn hostile_input_does_not_panic() {
    let deep = format!("block\n{}a\n{}", "block:g\n".repeat(3000), "end\n".repeat(3000));
    let p = parse(&deep);
    assert!(p.errors.iter().any(|c| c == "nesting-too-deep"));
    for s in ["", "block", "block\n\"", "block\n a[\"", "block\n a<[", "block\n a --", "block\n a -- \"x", "block\n \u{feff}a\r\n b"] {
        let _ = parse(s);
    }
    let wide = format!("block\n{}", "a:99999999999 ".repeat(50));
    let _ = layout::auto_layout(&parse(&wide).b, &ApproxMeasurer);
}

#[test]
fn input_over_the_limit_is_refused() {
    let big = format!("block\n{}", "a ".repeat((10 << 20) / 2 + 8));
    let pre = parse_preamble(&big);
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
        src: &big,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    let ParseOutcome::Parsed(o) = parser::parse(&input) else {
        panic!("parses")
    };
    assert!(o.diagnostics.iter().any(|d| d.code == "input-too-large"));
}

// ---- layout goldens ----------------------------------------------------------------------

fn rects(src: &str) -> (Block, Geometry) {
    let b = parse(src).b;
    let g = layout::auto_layout(&b, &ApproxMeasurer);
    (b, g)
}

fn rect_of(b: &Block, g: &Geometry, id: &str) -> Rect {
    g.rects[&b.by_id[id]]
}

#[test]
fn three_columns_wrap_and_rows_share_a_height() {
    let (b, g) = rects("block\n columns 3\n a b c d\n");
    let (a, bb, c, d) = (rect_of(&b, &g, "a"), rect_of(&b, &g, "b"), rect_of(&b, &g, "c"), rect_of(&b, &g, "d"));
    assert!((a.y0 - bb.y0).abs() < 1e-9 && (bb.y0 - c.y0).abs() < 1e-9);
    assert!(a.x1 < bb.x0 && bb.x1 < c.x0);
    assert!(d.y0 > a.y1 && (d.x0 - a.x0).abs() < 1e-9);
    assert!((a.width() - d.width()).abs() < 1e-9, "uniform columns");
}

#[test]
fn a_span_covers_whole_columns_and_gaps() {
    let (b, g) = rects("block\n columns 3\n a b c\n w:3\n x:2 y\n");
    let (a, w, x, y) = (rect_of(&b, &g, "a"), rect_of(&b, &g, "w"), rect_of(&b, &g, "x"), rect_of(&b, &g, "y"));
    let col = a.width();
    let gap = layout::GAP;
    assert!((w.width() - (3.0 * col + 2.0 * gap)).abs() < 1e-6);
    assert!((x.width() - (2.0 * col + gap)).abs() < 1e-6);
    assert!((y.x0 - x.x1 - gap).abs() < 1e-6);
}

#[test]
fn spaces_keep_their_cell() {
    let (b, g) = rects("block\n columns 3\n a space b\n");
    let (a, bb) = (rect_of(&b, &g, "a"), rect_of(&b, &g, "b"));
    assert!((bb.x0 - a.x1 - (a.width() + 2.0 * layout::GAP)).abs() < 1e-6, "{a:?} {bb:?}");
}

#[test]
fn auto_columns_put_everything_in_one_row() {
    let (b, g) = rects("block\n a b c d e\n");
    let y = rect_of(&b, &g, "a").y0;
    assert!(["b", "c", "d", "e"].iter().all(|i| (rect_of(&b, &g, i).y0 - y).abs() < 1e-9));
}

#[test]
fn a_composite_is_sized_from_its_children_and_encloses_them() {
    let (b, g) = rects("block\n columns 2\n block:g\n columns 1\n h i j\n end\n k\n");
    let gr = rect_of(&b, &g, "g");
    for id in ["h", "i", "j"] {
        let r = rect_of(&b, &g, id);
        assert!(gr.x0 < r.x0 && r.x1 < gr.x1 && gr.y0 < r.y0 && r.y1 < gr.y1, "{id}");
    }
    let (h, i) = (rect_of(&b, &g, "h"), rect_of(&b, &g, "i"));
    assert!(i.y0 > h.y1, "columns 1 stacks");
    let k = rect_of(&b, &g, "k");
    assert!(k.x0 > gr.x1, "the next column is to the right");
}

#[test]
fn a_wide_cell_stretches_the_composite_content() {
    let (b, g) = rects("block\n columns 2\n x y\n block:g:2\n columns 2\n h i\n end\n");
    let gr = rect_of(&b, &g, "g");
    let (h, i) = (rect_of(&b, &g, "h"), rect_of(&b, &g, "i"));
    assert!((i.x1 + layout::PAD - gr.x1).abs() < 1e-6, "{gr:?} {i:?}");
    assert!((h.x0 - layout::PAD - gr.x0).abs() < 1e-6);
}

#[test]
fn every_edge_gets_a_route() {
    let (b, g) = rects("block\n columns 3\n a b c\n a --> c\n a -- \"x\" --> b\n");
    for e in &b.edges {
        assert!(g.routes.get(&e.eid).is_some_and(|r| r.len() >= 2), "{:?}", e.eid);
    }
    assert!(g.label_pos.contains_key(&b.edges[1].eid));
}

// ---- placement ---------------------------------------------------------------------------

fn drop(src: &str, id: &str, to: impl Fn(Rect) -> Rect) -> Option<ModelCommand> {
    let (b, g) = rects(src);
    let r = rect_of(&b, &g, id);
    place::placement(&b, &g, &[(b.by_id[id], to(r))], &ApproxMeasurer)
}

fn centered_on(target: Rect) -> impl Fn(Rect) -> Rect {
    move |r| Rect::from_center_size(target.center(), r.size())
}

#[test]
fn dropping_on_a_block_puts_the_item_before_it() {
    let src = "block\n columns 3\n a b c\n d e f\n";
    let (b, g) = rects(src);
    let e = rect_of(&b, &g, "e");
    let cmd = drop(src, "a", centered_on(e + kurbo::Vec2::new(-12.0, 0.0))).unwrap();
    assert_eq!(
        cmd,
        ModelCommand::Reorder {
            id: b.by_id["a"],
            before: Some(b.by_id["e"])
        }
    );
    let _ = g;
}

#[test]
fn dropping_where_the_item_already_is_does_nothing() {
    let src = "block\n columns 3\n a b c\n";
    let (b, g) = rects(src);
    assert_eq!(drop(src, "b", |r| r + kurbo::Vec2::new(3.0, 0.0)), None);
    let _ = (b, g);
}

#[test]
fn dropping_after_the_last_block_moves_to_the_end() {
    let src = "block\n columns 3\n a b c\n d\n";
    let (b, g) = rects(src);
    let c = rect_of(&b, &g, "d");
    let cmd = drop(src, "a", |r| Rect::from_center_size((c.x1 + 4.0, c.center().y), r.size())).unwrap();
    assert!(matches!(cmd, ModelCommand::Reorder { before: None, .. }), "{cmd:?}");
}

#[test]
fn dropping_a_column_past_the_end_pads_with_a_space() {
    let src = "block\n columns 4\n a b c\n";
    let (b, g) = rects(src);
    let last = rect_of(&b, &g, "c");
    let unit = last.width() + layout::GAP;
    let cmd = drop(src, "a", |r| Rect::from_center_size((last.x1 + unit * 1.2, last.center().y), r.size())).unwrap();
    let ModelCommand::Batch(v) = cmd else { panic!("{cmd:?}") };
    assert!(matches!(&v[0], ModelCommand::AddElement { props, .. } if props == &vec![("span".to_owned(), PropValue::Int(1))]), "{v:?}");
    assert!(matches!(&v[1], ModelCommand::Reorder { before: None, .. }));
}

#[test]
fn dropping_on_an_empty_cell_inside_the_grid_pads_up_to_it() {
    // `c:4` does not fit beside `a b`, so cells (0,2) and (0,3) are empty.
    let src = "block\n columns 4\n a b\n c:4\n d\n";
    let (b, g) = rects(src);
    let a = rect_of(&b, &g, "a");
    let unit = a.width() + layout::GAP;
    let at = |col: f64| move |r: Rect| Rect::from_center_size((a.center().x + unit * col, a.center().y), r.size());
    let cmd = drop(src, "d", at(3.0)).unwrap();
    let ModelCommand::Batch(v) = cmd else { panic!("{cmd:?}") };
    assert!(
        matches!(&v[0], ModelCommand::AddElement { props, .. } if props.contains(&("span".to_owned(), PropValue::Int(1)))
            && props.contains(&("before".to_owned(), PropValue::Int(b.by_id["c"].0 as i64)))),
        "{v:?}"
    );
    assert_eq!(v[1], ModelCommand::Reorder { id: b.by_id["d"], before: Some(b.by_id["c"]) });
    // The next cell needs no space.
    let cmd = drop(src, "d", at(2.0)).unwrap();
    assert_eq!(cmd, ModelCommand::Reorder { id: b.by_id["d"], before: Some(b.by_id["c"]) });
}

#[test]
fn dropping_into_a_composite_reparents() {
    let src = "block\n columns 2\n a\n block:g\n x y\n end\n";
    let (b, g) = rects(src);
    let y = rect_of(&b, &g, "y");
    let cmd = drop(src, "a", |r| Rect::from_center_size((y.x0 + 2.0, y.center().y), r.size())).unwrap();
    let ModelCommand::Batch(v) = cmd else { panic!("{cmd:?}") };
    assert_eq!(v[0], ModelCommand::Reparent { ids: vec![b.by_id["a"]], parent: Some(b.by_id["g"]) });
    assert_eq!(v[1], ModelCommand::Reorder { id: b.by_id["a"], before: Some(b.by_id["y"]) });
}

#[test]
fn resizing_a_block_sets_its_span_and_a_composite_its_columns() {
    let src = "block\n columns 3\n a b c\n block:g\n x y z\n end\n";
    let (b, g) = rects(src);
    let a = rect_of(&b, &g, "a");
    let cmd = place::placement(&b, &g, &[(b.by_id["a"], Rect::new(a.x0, a.y0, a.x1 + a.width() + layout::GAP, a.y1))], &ApproxMeasurer).unwrap();
    assert_eq!(cmd, ModelCommand::SetProperty { ids: vec![b.by_id["a"]], key: "span".into(), value: PropValue::Int(2) });
    let gr = rect_of(&b, &g, "g");
    let cmd = place::placement(&b, &g, &[(b.by_id["g"], Rect::new(gr.x0, gr.y0, gr.x1 - 40.0, gr.y1))], &ApproxMeasurer);
    assert!(matches!(cmd, Some(ModelCommand::SetProperty { ref key, .. }) if key == "columns"), "{cmd:?}");
    let _ = ElementId(0);
}

// ---- snapshot ----------------------------------------------------------------------------

/// A committed text snapshot of what the parser makes of every valid corpus file. Review the
/// diff against the docs page when it changes; `ALPANA_UPDATE_SNAPSHOTS=1` rewrites it.
#[test]
fn corpus_model_snapshot() {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("block")
        .into_iter()
        .map(|(f, _)| f)
        .collect();
    let mut out = String::new();
    for file in alp_testkit::corpus::list("block") {
        if invalid.contains(&file.name) {
            continue;
        }
        let p = parse(&file.text);
        let _ = writeln!(out, "== {}", file.name);
        let name_of = |id: ElementId| {
            p.b.items
                .get(&id)
                .map(|i| i.id.clone().unwrap_or_else(|| format!("<{:?}>", i.kind)))
                .unwrap_or_default()
        };
        for e in p.b.elements() {
            let parent = e.parent.map(&name_of).map(|n| format!(" in {n}")).unwrap_or_default();
            match e.ends {
                Some((a, b)) => {
                    let st = p.b.edge_by_eid(e.id).map(|(_, x)| x.style.op_text()).unwrap_or_default();
                    let _ = writeln!(out, "  edge {} {st} {} : {:?}", name_of(a), name_of(b), e.label);
                }
                None => {
                    let it = &p.b.items[&e.id];
                    let cols = it.scope.columns.map(|c| format!(" columns={}", c.text())).unwrap_or_default();
                    let span = it.span.map(|s| format!(" span={s}")).unwrap_or_default();
                    let _ = writeln!(
                        out,
                        "  {} {} {:?} shape={}{span}{cols}{parent}",
                        e.kind.0,
                        e.mermaid_id.clone().unwrap_or_default(),
                        e.label,
                        it.shape
                    );
                }
            }
        }
        if let Some(c) = p.b.root.columns {
            let _ = writeln!(out, "  root columns={}", c.text());
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/block/snapshots/corpus_model.txt");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &out).unwrap();
    }
    let want = std::fs::read_to_string(&path).expect("snapshot file (run with ALPANA_UPDATE_SNAPSHOTS=1)");
    assert_eq!(out, want, "snapshot changed; review and rerun with ALPANA_UPDATE_SNAPSHOTS=1");
}

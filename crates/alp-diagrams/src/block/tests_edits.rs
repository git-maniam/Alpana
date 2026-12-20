//! Minimal-edit tests of the Block planner: each canvas command rewrites only the tokens and
//! lines it names.

use super::model::Block;
use super::plan;
use super::tests::parse;
use alp_core::model::{DiagramModel, EdgeEnd, ElementKind, ModelCommand, PropValue, SerializeStyle};
use alp_core::ElementId;

const SRC: &str = "block\n    columns 3\n    a[\"Alpha\"] b:2\n    c d e\n    block:g\n        columns 2\n        x y\n    end\n    a --> c\n    classDef k fill:#f00\n    class a k\n";

fn s(x: &str) -> PropValue {
    PropValue::Str(x.into())
}

fn eid(b: &Block, id: &str) -> ElementId {
    b.by_id[id]
}

fn set(id: ElementId, key: &str, v: PropValue) -> ModelCommand {
    ModelCommand::SetProperty {
        ids: vec![id],
        key: key.into(),
        value: v,
    }
}

fn run(src: &str, cmd: &ModelCommand) -> String {
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let edits = plan::plan(&p.b, &p.cst, cmd).unwrap_or_else(|| panic!("no minimal plan for {cmd:?}"));
    let mut out = src.to_string();
    for e in edits.iter().rev() {
        out.replace_range(e.range.clone(), &e.new_text);
    }
    let mut want = p.b.clone();
    want.apply(cmd).unwrap();
    let got = parse(&out);
    assert!(got.errors.is_empty(), "{out}");
    assert_eq!(
        got.b.serialize(&SerializeStyle::default()),
        want.serialize(&SerializeStyle::default())
    );
    out
}

fn declines(src: &str, cmd: &ModelCommand) -> bool {
    let p = parse(src);
    plan::plan(&p.b, &p.cst, cmd).is_none()
}

#[test]
fn clearing_a_block_label_writes_a_blank_not_the_id() {
    let b = parse(SRC).b;
    let want = SRC.replace("\"Alpha\"", "\" \"");
    assert_eq!(run(SRC, &set(eid(&b, "a"), "label", s(""))), want);
    assert_eq!(run(SRC, &set(eid(&b, "a"), "label", PropValue::None)), want);
    let mut cleared = b.clone();
    cleared.apply(&set(eid(&b, "a"), "label", s(""))).unwrap();
    assert_eq!(cleared.property(eid(&b, "a"), "label"), Some(s("")));
}

#[test]
fn label_edits_touch_one_token() {
    let b = parse(SRC).b;
    assert_eq!(
        run(SRC, &set(eid(&b, "a"), "label", s("Beta"))),
        SRC.replace("\"Alpha\"", "\"Beta\"")
    );
    assert_eq!(
        run(SRC, &set(eid(&b, "c"), "label", s("See"))),
        SRC.replacen("c d e", "c[\"See\"] d e", 1)
    );
}

#[test]
fn shape_edits_replace_the_delimiters() {
    let b = parse(SRC).b;
    assert_eq!(
        run(SRC, &set(eid(&b, "a"), "shape", s("circle"))),
        SRC.replace("a[\"Alpha\"]", "a((\"Alpha\"))")
    );
    assert_eq!(
        run(SRC, &set(eid(&b, "d"), "shape", s("diam"))),
        SRC.replacen("c d e", "c d{\"d\"} e", 1)
    );
}

#[test]
fn span_edits_insert_replace_and_remove_the_suffix() {
    let b = parse(SRC).b;
    assert_eq!(run(SRC, &set(eid(&b, "b"), "span", PropValue::Int(3))), SRC.replace("b:2", "b:3"));
    assert_eq!(run(SRC, &set(eid(&b, "b"), "span", PropValue::Int(1))), SRC.replace("b:2", "b"));
    assert_eq!(run(SRC, &set(eid(&b, "d"), "span", PropValue::Int(2))), SRC.replacen("c d e", "c d:2 e", 1));
    assert_eq!(run(SRC, &set(eid(&b, "g"), "span", PropValue::Int(2))), SRC.replace("block:g\n", "block:g:2\n"));
}

#[test]
fn columns_edits_replace_insert_and_remove() {
    let b = parse(SRC).b;
    assert_eq!(
        run(SRC, &ModelCommand::SetDiagramProperty { key: "columns".into(), value: PropValue::Int(4) }),
        SRC.replacen("columns 3", "columns 4", 1)
    );
    assert_eq!(
        run(SRC, &set(eid(&b, "g"), "columns", PropValue::Int(3))),
        SRC.replace("columns 2", "columns 3")
    );
    let bare = "block\n    a b\n    block:g\n        x\n    end\n";
    assert_eq!(
        run(bare, &ModelCommand::SetDiagramProperty { key: "columns".into(), value: PropValue::Int(2) }),
        "block\n    columns 2\n    a b\n    block:g\n        x\n    end\n"
    );
    let g = parse(bare).b.by_id["g"];
    assert_eq!(
        run(bare, &set(g, "columns", PropValue::Int(2))),
        "block\n    a b\n    block:g\n        columns 2\n        x\n    end\n"
    );
    assert_eq!(
        run(SRC, &ModelCommand::SetDiagramProperty { key: "columns".into(), value: PropValue::None }),
        SRC.replacen("    columns 3\n", "", 1)
    );
}

#[test]
fn arrow_direction_and_rename() {
    let src = "block\n    a<[\"go\"]>(right) b\n    style b fill:#f00\n    a --> b\n";
    let b = parse(src).b;
    assert_eq!(
        run(src, &set(eid(&b, "a"), "direction", s("x, down"))),
        src.replace("(right)", "(x, down)")
    );
    assert_eq!(
        run(src, &set(eid(&b, "b"), "id", s("beta"))),
        "block\n    a<[\"go\"]>(right) beta\n    style beta fill:#f00\n    a --> beta\n"
    );
    assert!(declines(src, &set(eid(&b, "b"), "id", s("a"))));
}

#[test]
fn link_properties_rewrite_only_the_link() {
    let b = parse(SRC).b;
    let e = b.edges[0].eid;
    assert_eq!(run(SRC, &set(e, "label", s("yes"))), SRC.replace("a --> c", "a -- \"yes\" --> c"));
    assert_eq!(run(SRC, &set(e, "line", s("thick"))), SRC.replace("a --> c", "a ==> c"));
    assert_eq!(run(SRC, &set(e, "end_marker", s("none"))), SRC.replace("a --> c", "a --- c"));
    assert_eq!(run(SRC, &set(e, "start_marker", s("arrow"))), SRC.replace("a --> c", "a <--> c"));
}

#[test]
fn adding_appends_a_line_at_the_end_of_the_container() {
    let add = |kind: &str, parent: Option<ElementId>, props: Vec<(&str, PropValue)>| ModelCommand::AddElement {
        kind: ElementKind::new(kind),
        id_hint: None,
        props: props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        parent,
    };
    let b = parse(SRC).b;
    assert_eq!(run(SRC, &add("block", None, vec![("label", s("New"))])), format!("{SRC}    b1[\"New\"]\n"));
    assert_eq!(
        run(SRC, &add("space", Some(eid(&b, "g")), vec![("span", PropValue::Int(2))])),
        SRC.replace("        x y\n", "        x y\n        space:2\n")
    );
    let out = run(SRC, &add("composite", None, vec![]));
    assert!(out.ends_with("    block:blk1\n        b1\n    end\n"), "{out}");
}

#[test]
fn connecting_appends_a_link() {
    let b = parse(SRC).b;
    let cmd = ModelCommand::Connect {
        from: eid(&b, "d"),
        to: eid(&b, "e"),
        props: vec![("label".into(), s("go"))],
    };
    let out = run(SRC, &cmd);
    assert!(out.ends_with("    d -- \"go\" --> e\n"), "{out}");
    assert!(out.starts_with(&SRC[..SRC.len() - 1]), "existing lines are untouched");
}

#[test]
fn reconnecting_swaps_the_id() {
    let b = parse(SRC).b;
    let e = b.edges[0].eid;
    assert_eq!(
        run(SRC, &ModelCommand::Reconnect { edge: e, end: EdgeEnd::To, to: eid(&b, "d") }),
        SRC.replace("a --> c", "a --> d")
    );
}

#[test]
fn removing_deletes_tokens_lines_and_attached_links() {
    let b = parse(SRC).b;
    let rm = |id| ModelCommand::RemoveElements { ids: vec![id], keep_children: false };
    assert_eq!(
        run(SRC, &rm(eid(&b, "d"))),
        SRC.replacen("c d e", "c e", 1)
    );
    assert_eq!(
        run(SRC, &rm(eid(&b, "e"))),
        SRC.replacen("c d e", "c d", 1)
    );
    // The link and the declaration of `c`: `c` is a plain block above, so only the link goes.
    assert_eq!(run(SRC, &rm(b.edges[0].eid)), SRC.replace("    a --> c\n", ""));
    assert_eq!(run(SRC, &rm(eid(&b, "c"))), SRC.replacen("c d e", "d e", 1).replace("    a --> c\n", ""));
    let out = run(SRC, &rm(eid(&b, "g")));
    assert!(!out.contains("block:g") && !out.contains("end"), "{out}");
    // Removing the only child of a composite is refused.
    let p = parse(SRC);
    let mut m = p.b.clone();
    m.apply(&rm(eid(&b, "x"))).unwrap();
    assert!(m.apply(&rm(eid(&b, "y"))).is_err());
}

#[test]
fn removing_a_block_declared_in_a_link_keeps_the_other_end() {
    let src = "block\n    a --> b\n    c\n";
    let b = parse(src).b;
    let rm = |id| ModelCommand::RemoveElements { ids: vec![id], keep_children: false };
    assert_eq!(run(src, &rm(eid(&b, "a"))), "block\n    b\n    c\n");
    assert_eq!(run(src, &rm(eid(&b, "b"))), "block\n    a\n    c\n");
    assert_eq!(run(src, &rm(b.edges[0].eid)), "block\n    a b\n    c\n");
}

#[test]
fn reorder_moves_one_token() {
    let b = parse(SRC).b;
    let mv = |id, before| ModelCommand::Reorder { id, before };
    assert_eq!(
        run(SRC, &mv(eid(&b, "e"), Some(eid(&b, "c")))),
        SRC.replacen("    c d e\n", "    e\n    c d\n", 1)
    );
    let two = "block\n    a\n    b\n    c\n";
    let t = parse(two).b;
    assert_eq!(run(two, &mv(eid(&t, "c"), Some(eid(&t, "a")))), "block\n    c\n    a\n    b\n");
    assert_eq!(run(two, &mv(eid(&t, "a"), None)), "block\n    b\n    c\n    a\n");
}

#[test]
fn reparent_moves_the_token_into_the_composite() {
    let b = parse(SRC).b;
    let out = run(
        SRC,
        &ModelCommand::Reparent { ids: vec![eid(&b, "d")], parent: Some(eid(&b, "g")) },
    );
    assert!(out.contains("c e\n") && out.contains("        d\n    end"), "{out}");
}

#[test]
fn batches_and_composite_moves_fall_back() {
    let b = parse(SRC).b;
    let batch = ModelCommand::Batch(vec![set(eid(&b, "a"), "label", s("x"))]);
    assert!(declines(SRC, &batch));
    assert!(declines(
        SRC,
        &ModelCommand::Reorder { id: eid(&b, "g"), before: Some(eid(&b, "a")) }
    ));
}

/// Everything the palette and the templates can write renders in the pinned `mmdc`.
#[test]
#[ignore = "oracle"]
fn oracle_palette_and_template_output_renders() {
    use alp_core::schema::PaletteAction;
    if !alp_testkit::oracle_available() {
        eprintln!("SKIP: oracle not installed");
        return;
    }
    let base = "block\n    columns 3\n    a b c\n    d\n";
    let mut sources: Vec<String> = Vec::new();
    for t in super::palette::templates() {
        sources.push(t.source.to_owned());
    }
    for item in super::palette::palette().sections.iter().flat_map(|s| s.items.iter()) {
        let mut b = parse(base).b;
        let cmd = match &item.action {
            PaletteAction::AddElement { kind, props } => ModelCommand::AddElement {
                kind: kind.clone(),
                id_hint: None,
                props: props.clone(),
                parent: None,
            },
            PaletteAction::EdgeStyle { props } => ModelCommand::Connect {
                from: eid(&b, "a"),
                to: eid(&b, "b"),
                props: props.clone(),
            },
        };
        b.apply(&cmd).unwrap_or_else(|e| panic!("{}: {e}", item.id));
        sources.push(b.serialize(&SerializeStyle::default()));
    }
    let results = alp_testkit::render_batch(&sources);
    let bad: Vec<String> = results
        .iter()
        .zip(&sources)
        .filter_map(|(r, s)| r.as_ref().err().map(|e| format!("{e}\n{s}")))
        .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n---\n"));
}

#[test]
fn a_space_can_be_added_before_a_sibling() {
    let src = "block\n    columns 4\n    a b\n    c:4\n    d\n";
    let b = parse(src).b;
    let cmd = ModelCommand::Batch(vec![
        ModelCommand::AddElement {
            kind: ElementKind::new("space"),
            id_hint: None,
            props: vec![
                ("span".to_owned(), PropValue::Int(1)),
                ("before".to_owned(), PropValue::Int(b.by_id["c"].0 as i64)),
            ],
            parent: None,
        },
        ModelCommand::Reorder { id: b.by_id["d"], before: Some(b.by_id["c"]) },
    ]);
    // A batch has no minimal plan: the canonical text is regenerated from the edited model.
    let mut edited = b.clone();
    edited.apply(&cmd).unwrap();
    let out = alp_core::model::DiagramModel::serialize(&edited, &SerializeStyle::default());
    let ids: Vec<&str> = out.split_whitespace().collect();
    let pos = |w: &str| ids.iter().position(|x| *x == w).unwrap();
    assert!(pos("b") < pos("space") && pos("space") < pos("d") && pos("d") < pos("c:4"), "{out}");
}

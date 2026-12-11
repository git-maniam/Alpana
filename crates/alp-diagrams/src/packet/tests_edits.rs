//! Minimal-edit tests of the Packet planner: one per planned command, asserting the exact text.

use super::tests::{canon, parse};
use alp_core::model::{DiagramModel, ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;

/// Plan and apply `cmd` on `src`; the planner must produce a plan.
fn run(src: &str, cmd: &ModelCommand) -> String {
    let p = parse(src);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let edits = super::plan::plan(&p.m, &p.cst, cmd).unwrap_or_else(|| panic!("no plan for {cmd:?}"));
    alp_mermaid_common::apply_edits(src, &edits).expect("edits apply")
}

fn id_of(src: &str, i: usize) -> ElementId {
    parse(src).m.fields[i].eid
}

fn set(src: &str, i: usize, key: &str, v: PropValue) -> String {
    run(
        src,
        &ModelCommand::SetProperty {
            ids: vec![id_of(src, i)],
            key: key.into(),
            value: v,
        },
    )
}

fn add(src: &str, index: i64, bits: i64) -> String {
    run(
        src,
        &ModelCommand::AddElement {
            kind: ElementKind::new("field"),
            id_hint: None,
            props: vec![
                ("label".into(), PropValue::Str("New".into())),
                ("bits".into(), PropValue::Int(bits)),
                ("index".into(), PropValue::Int(index)),
            ],
            parent: None,
        },
    )
}

const ABS: &str = "packet\n    0-7: \"a\"\n    8-15: \"b\" %% keep\n    16-23: \"c\"\n";
const REL: &str = "packet\n    +8: \"a\"\n    +8: \"b\"\n    +8: \"c\"\n";

#[test]
fn rename_changes_one_token() {
    assert_eq!(
        set(ABS, 1, "label", PropValue::Str("B2".into())),
        "packet\n    0-7: \"a\"\n    8-15: \"B2\" %% keep\n    16-23: \"c\"\n"
    );
}

#[test]
fn resize_rewrites_absolute_followers_and_keeps_relative_ones() {
    assert_eq!(
        set(ABS, 0, "bits", PropValue::Int(16)),
        "packet\n    0-15: \"a\"\n    16-23: \"b\" %% keep\n    24-31: \"c\"\n"
    );
    assert_eq!(
        set(REL, 0, "bits", PropValue::Int(16)),
        "packet\n    +16: \"a\"\n    +8: \"b\"\n    +8: \"c\"\n"
    );
    // The last field has no followers: one line.
    assert_eq!(
        set(ABS, 2, "end", PropValue::Int(31)),
        "packet\n    0-7: \"a\"\n    8-15: \"b\" %% keep\n    16-31: \"c\"\n"
    );
}

#[test]
fn width_one_changes_the_notation_word() {
    let one = set(ABS, 2, "bits", PropValue::Int(1));
    assert!(one.ends_with("    16: \"c\"\n"), "{one}");
    let wide = set(&one, 2, "bits", PropValue::Int(4));
    assert!(wide.ends_with("    16-19: \"c\"\n"), "{wide}");
}

#[test]
fn notation_switch_is_one_token() {
    assert_eq!(
        set(ABS, 1, "notation", PropValue::Str("relative".into())),
        "packet\n    0-7: \"a\"\n    +8: \"b\" %% keep\n    16-23: \"c\"\n"
    );
    assert_eq!(
        set(REL, 1, "notation", PropValue::Str("absolute".into())),
        "packet\n    +8: \"a\"\n    8-15: \"b\"\n    +8: \"c\"\n"
    );
}

#[test]
fn add_inserts_a_line_and_shifts_absolute_followers() {
    assert_eq!(
        add(ABS, 3, 4),
        "packet\n    0-7: \"a\"\n    8-15: \"b\" %% keep\n    16-23: \"c\"\n    24-27: \"New\"\n"
    );
    assert_eq!(
        add(ABS, 1, 4),
        "packet\n    0-7: \"a\"\n    8-11: \"New\"\n    12-19: \"b\" %% keep\n    20-27: \"c\"\n"
    );
    // Relative neighbours: nothing else changes, and the new field is relative too.
    assert_eq!(
        add(REL, 1, 4),
        "packet\n    +8: \"a\"\n    +4: \"New\"\n    +8: \"b\"\n    +8: \"c\"\n"
    );
}

#[test]
fn add_to_an_empty_packet_and_without_a_final_newline() {
    assert_eq!(add("packet\n", 0, 8), "packet\n    0-7: \"New\"\n");
    assert_eq!(add("packet", 0, 1), "packet\n    0: \"New\"");
    assert_eq!(
        add("packet\n0-7: \"a\"", 1, 8),
        "packet\n0-7: \"a\"\n8-15: \"New\""
    );
    assert_eq!(add("packet\r\n0-7: \"a\"\r\n", 1, 8), "packet\r\n0-7: \"a\"\r\n8-15: \"New\"\r\n");
}

#[test]
fn remove_deletes_the_line_and_closes_the_gap() {
    let cmd = ModelCommand::RemoveElements {
        ids: vec![id_of(ABS, 0)],
        keep_children: false,
    };
    assert_eq!(
        run(ABS, &cmd),
        "packet\n    0-7: \"b\" %% keep\n    8-15: \"c\"\n"
    );
    let cmd = ModelCommand::RemoveElements {
        ids: vec![id_of(REL, 1)],
        keep_children: false,
    };
    assert_eq!(run(REL, &cmd), "packet\n    +8: \"a\"\n    +8: \"c\"\n");
}

#[test]
fn reorder_moves_one_line_and_renumbers() {
    let p = parse(ABS);
    let f = &p.m.fields;
    let cmd = ModelCommand::Reorder {
        id: f[2].eid,
        before: Some(f[0].eid),
    };
    assert_eq!(
        run(ABS, &cmd),
        "packet\n    0-7: \"c\"\n    8-15: \"a\"\n    16-23: \"b\" %% keep\n"
    );
    let cmd = ModelCommand::Reorder {
        id: f[0].eid,
        before: None,
    };
    assert_eq!(
        run(ABS, &cmd),
        "packet\n    0-7: \"b\" %% keep\n    8-15: \"c\"\n    16-23: \"a\"\n"
    );
    let r = parse(REL).m.fields;
    let cmd = ModelCommand::Reorder {
        id: r[0].eid,
        before: None,
    };
    assert_eq!(
        run(REL, &cmd),
        "packet\n    +8: \"b\"\n    +8: \"c\"\n    +8: \"a\"\n"
    );
}

#[test]
fn title_edits() {
    let t = |src: &str, v: PropValue| {
        run(
            src,
            &ModelCommand::SetDiagramProperty {
                key: "title".into(),
                value: v,
            },
        )
    };
    let s = |x: &str| PropValue::Str(x.into());
    assert_eq!(
        t("packet\n    title Old\n    +8: \"a\"\n", s("New")),
        "packet\n    title New\n    +8: \"a\"\n"
    );
    assert_eq!(t("packet\n    +8: \"a\"\n", s("T")), "packet\n    title T\n    +8: \"a\"\n");
    assert_eq!(
        t("packet\n    title Old\n    +8: \"a\"\n", PropValue::None),
        "packet\n    +8: \"a\"\n"
    );
    assert_eq!(t("packet title Old\n+8: \"a\"\n", s("New")), "packet title New\n+8: \"a\"\n");
    assert_eq!(t("packet title Old\n+8: \"a\"\n", PropValue::None), "packet\n+8: \"a\"\n");
}

#[test]
fn config_edits_go_to_the_frontmatter() {
    let out = run(
        "packet\n+8: \"a\"\n",
        &ModelCommand::SetDiagramProperty {
            key: "bitsPerRow".into(),
            value: PropValue::Int(16),
        },
    );
    assert!(out.starts_with("---\nconfig:\n  packet:\n    bitsPerRow: 16\n---\npacket\n"), "{out}");
    assert!(parse(&out).m.bits_per_row == 16);
}

#[test]
fn refusals_and_unsupported_commands() {
    let mut m = parse(ABS).m;
    let id = m.fields[0].eid;
    let bad = |m: &mut super::model::Packet, key: &str, v: PropValue| {
        m.apply(&ModelCommand::SetProperty {
            ids: vec![id],
            key: key.into(),
            value: v,
        })
    };
    assert!(bad(&mut m, "bits", PropValue::Int(0)).is_err());
    assert!(bad(&mut m, "end", PropValue::Int(-3)).is_err());
    assert!(bad(&mut m, "start", PropValue::Int(3)).is_err());
    assert!(bad(&mut m, "start", PropValue::Int(0)).is_ok());
    assert!(bad(&mut m, "bits", PropValue::Int(70_000)).is_err());
    assert_eq!(m, parse(ABS).m, "a refused command changes nothing");
    assert!(m
        .apply(&ModelCommand::Connect {
            from: id,
            to: id,
            props: Vec::new()
        })
        .is_err());
    let batch = ModelCommand::Batch(vec![]);
    let p = parse(ABS);
    assert!(super::plan::plan(&p.m, &p.cst, &batch).is_none());
}

#[test]
fn canonical_output_after_apply_matches_a_reparse() {
    let mut m = parse(ABS).m;
    let id = m.fields[1].eid;
    m.apply(&ModelCommand::SetProperty {
        ids: vec![id],
        key: "bits".into(),
        value: PropValue::Int(3),
    })
    .expect("apply");
    let (text, errs) = canon(&m.serialize(&Default::default()));
    assert!(errs.is_empty());
    assert!(text.contains("8-10: \"b\""), "{text}");
}

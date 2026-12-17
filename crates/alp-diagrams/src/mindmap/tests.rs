use super::KIND;
use crate::linedoc::testing::{canonical, edit, parse_doc};
use alp_core::model::{ElementKind, ModelCommand, PropValue};

fn ids(src: &str) -> Vec<alp_core::ElementId> {
    parse_doc(KIND, src).0.elements().iter().map(|e| e.id).collect()
}

#[test]
fn round_trips_shapes_and_decorations() {
    let src = "mindmap\n    root((R))\n        A[A]\n        ::icon(fa fa-book)\n        B(B)\n        :::urgent large\n        C\n";
    assert_eq!(canonical(KIND, src), src.replace("        ::icon", "            ::icon").replace("        :::urgent", "            :::urgent"));
}

#[test]
fn unaligned_indentation_nests_under_nearest_shallower() {
    let src = "mindmap\nRoot\n    A\n        B\n      C\n";
    let (m, _) = parse_doc(KIND, src);
    let e = m.elements();
    assert_eq!(e[3].parent, Some(e[1].id)); // C under A
}

#[test]
fn multi_line_markdown_string_is_one_node() {
    let src = "mindmap\n    id1[\"`**Root** with\na second line`\"]\n      id2[Regular]\n";
    let (m, _) = parse_doc(KIND, src);
    assert_eq!(m.elements().len(), 2);
}

#[test]
fn rename_edits_one_line_only() {
    let src = "mindmap\n  root((R))\n    A\n    %% keep\n    B\n";
    let id = ids(src)[2];
    let out = edit(
        KIND,
        src,
        &ModelCommand::SetProperty {
            ids: vec![id],
            key: "label".into(),
            value: PropValue::Str("Bee".into()),
        },
    );
    assert_eq!(out, "mindmap\n  root((R))\n    A\n    %% keep\n    Bee\n");
}

#[test]
fn add_child_goes_to_end_of_parent_subtree() {
    let src = "mindmap\n  root((R))\n    A\n      A1\n    B\n";
    let a = ids(src)[1];
    let out = edit(
        KIND,
        src,
        &ModelCommand::AddElement {
            kind: ElementKind::new("node"),
            id_hint: None,
            props: vec![],
            parent: Some(a),
        },
    );
    assert_eq!(out, "mindmap\n  root((R))\n    A\n      A1\n      Node\n    B\n");
}

#[test]
fn reparent_carries_the_subtree_and_decoration() {
    let src = "mindmap\n  root((R))\n    A\n      ::icon(x)\n      A1\n    B\n";
    let e = ids(src);
    let out = edit(
        KIND,
        src,
        &ModelCommand::Reparent {
            ids: vec![e[1]],
            parent: Some(e[3]),
        },
    );
    assert_eq!(
        out,
        "mindmap\n  root((R))\n    B\n      A\n        ::icon(x)\n        A1\n"
    );
}

#[test]
fn delete_removes_whole_branch() {
    let src = "mindmap\n  root((R))\n    A\n      A1\n    B\n";
    let a = ids(src)[1];
    let out = edit(
        KIND,
        src,
        &ModelCommand::RemoveElements {
            ids: vec![a],
            keep_children: false,
        },
    );
    assert_eq!(out, "mindmap\n  root((R))\n    B\n");
}

#[test]
fn corpus_icons_rename_root() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/mindmap/012-icons.mmd")).unwrap();
    let id = ids(&src)[0];
    let out = edit(
        KIND,
        &src,
        &ModelCommand::SetProperty {
            ids: vec![id],
            key: "label".into(),
            value: PropValue::Str("Root x".into()),
        },
    );
    assert!(out.contains("Root x"), "{out}");
}

fn branch(from: alp_core::ElementId, to: alp_core::ElementId) -> ModelCommand {
    ModelCommand::Connect { from, to, props: vec![] }
}

#[test]
fn branch_connect_moves_the_child_under_the_source() {
    let src = "mindmap\n  root((R))\n    A\n      ::icon(x)\n      A1\n    B\n";
    let e = ids(src);
    let out = edit(KIND, src, &branch(e[3], e[1]));
    assert_eq!(
        out,
        "mindmap\n  root((R))\n    B\n      A\n        ::icon(x)\n        A1\n"
    );
}

#[test]
fn branch_is_refused_for_cycles_self_and_no_ops() {
    use crate::linedoc::testing::refusal;
    let src = "mindmap\n  root((R))\n    A\n      A1\n    B\n";
    let e = ids(src);
    assert!(refusal(KIND, src, &branch(e[2], e[1])).unwrap().contains("ancestor"));
    assert!(refusal(KIND, src, &branch(e[1], e[1])).unwrap().contains("itself"));
    assert!(refusal(KIND, src, &branch(e[1], e[2])).unwrap().contains("already"));
}

#[test]
fn palette_has_a_branch_connector_after_the_nodes() {
    assert!(crate::linedoc::testing::has_branch_item(KIND));
    assert_eq!(KIND.palette().sections[0].title, "Nodes");
}

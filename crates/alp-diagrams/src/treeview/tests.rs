use super::KIND;
use crate::linedoc::testing::{canonical, edit, parse_doc};
use alp_core::model::{ElementKind, ModelCommand, PropValue};

fn ids(src: &str) -> Vec<alp_core::ElementId> {
    parse_doc(KIND, src).0.elements().iter().map(|e| e.id).collect()
}

#[test]
fn indentation_and_box_drawing_read_the_same_tree() {
    let a = "treeView-beta\n    src/\n        index.ts\n    README.md\n";
    let b = "treeView-beta\n├── src/\n│   └── index.ts\n└── README.md\n";
    let (ma, mb) = (parse_doc(KIND, a).0, parse_doc(KIND, b).0);
    let shape = |m: &dyn alp_core::model::DiagramModel| {
        m.elements().iter().map(|e| (e.label.clone(), e.parent.is_some())).collect::<Vec<_>>()
    };
    assert_eq!(shape(ma.as_ref()), shape(mb.as_ref()));
    assert_eq!(canonical(KIND, a), canonical(KIND, b));
}

#[test]
fn annotations_survive() {
    let src = "treeView-beta\n    App.tsx :::highlight icon(logos:react) ## main component\n";
    assert_eq!(canonical(KIND, src), src);
}

#[test]
fn rename_in_box_drawing_keeps_guides() {
    let src = "treeView-beta\n├── src/\n│   └── index.ts\n└── README.md\n";
    let id = ids(src)[1];
    let out = edit(
        KIND,
        src,
        &ModelCommand::SetProperty {
            ids: vec![id],
            key: "label".into(),
            value: PropValue::Str("main.ts".into()),
        },
    );
    assert_eq!(out, "treeView-beta\n├── src/\n│   └── main.ts\n└── README.md\n");
}

#[test]
fn add_file_into_folder() {
    let src = "treeView-beta\n    src/\n        index.ts\n    README.md\n";
    let src_dir = ids(src)[0];
    let out = edit(
        KIND,
        src,
        &ModelCommand::AddElement {
            kind: ElementKind::new("node"),
            id_hint: None,
            props: vec![],
            parent: Some(src_dir),
        },
    );
    assert_eq!(
        out,
        "treeView-beta\n    src/\n        index.ts\n        file.txt\n    README.md\n"
    );
}

#[test]
fn move_file_into_other_folder() {
    let src = "treeView-beta\n    a/\n        x.ts\n    b/\n";
    let e = ids(src);
    let out = edit(
        KIND,
        src,
        &ModelCommand::Reparent {
            ids: vec![e[1]],
            parent: Some(e[2]),
        },
    );
    assert_eq!(out, "treeView-beta\n    a/\n    b/\n        x.ts\n");
}

#[test]
fn highlight_and_description_toggle() {
    let src = "treeView-beta\n    a.ts\n";
    let id = ids(src)[0];
    let out = edit(
        KIND,
        src,
        &ModelCommand::Batch(vec![
            ModelCommand::SetProperty {
                ids: vec![id],
                key: "highlight".into(),
                value: PropValue::Bool(true),
            },
            ModelCommand::SetProperty {
                ids: vec![id],
                key: "description".into(),
                value: PropValue::Str("entry".into()),
            },
        ]),
    );
    assert_eq!(out, "treeView-beta\n    a.ts :::highlight ## entry\n");
}

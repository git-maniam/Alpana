//! Needs a Python with `diagrams` (`ALPANA_PYTHON`) and Graphviz; skipped when they are missing.
use alp_dac::render::{find_runtime, render_png};
use alp_dac::{Content, Document, Endpoint, Item, Link, Rect, ShapeKind, MAGIC, SCHEMA_VERSION};

fn item(id: &str, parent: Option<&str>, content: Content) -> Item {
    Item {
        id: id.into(),
        parent: parent.map(Into::into),
        rect: Rect {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        z: 0,
        style: None,
        content,
    }
}

#[test]
fn a_canvas_renders_to_a_png() {
    let Ok(runtime) = find_runtime() else {
        eprintln!("SKIP: no Python with diagrams or no Graphviz");
        return;
    };
    let shape = |id: &str, p: Option<&str>, s, l: &str| {
        item(
            id,
            p,
            Content::Shape {
                shape: s,
                label: l.into(),
            },
        )
    };
    let end = |i: &str| Endpoint::Item {
        item: i.into(),
        element: None,
    };
    let doc = Document {
        magic: MAGIC.into(),
        schema_version: SCHEMA_VERSION,
        id: "d".into(),
        revision: 0,
        items: vec![
            item(
                "g",
                None,
                Content::Group {
                    label: "VPC \"x\" <b>".into(),
                },
            ),
            shape("a", Some("g"), ShapeKind::Box, "API"),
            shape("b", Some("g"), ShapeKind::Ellipse, "Cache \u{e9}"),
            shape("c", None, ShapeKind::Box, "Client"),
        ],
        links: vec![
            Link {
                id: "l1".into(),
                from: end("c"),
                to: end("a"),
                label: "calls".into(),
                directed: true,
                style: None,
            },
            Link {
                id: "l2".into(),
                from: end("a"),
                to: end("b"),
                label: String::new(),
                directed: false,
                style: None,
            },
        ],
    };
    let png = render_png(&doc, &runtime).expect("render");
    assert!(png.len() > 1000 && png.starts_with(&[0x89, b'P', b'N', b'G']));
}

fn example() -> Document {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/examples/mixed.alpdiag"
    ))
    .expect("example file");
    match alp_dac::decode(&bytes).expect("example decodes") {
        alp_dac::OpenDocument::Editable(d) => d,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_shipped_example_is_valid_and_its_architecture_part_renders() {
    let doc = example();
    alp_dac::validate(&doc).unwrap();
    let generated = alp_dac::python::generate(&doc).unwrap();
    assert!(generated.code.contains("diagrams_aws_compute_EC2"));
    assert!(generated.code.contains("diagrams_aws_database_RDS"));
    let Ok(runtime) = find_runtime() else {
        eprintln!("SKIP: no Python with diagrams or no Graphviz");
        return;
    };
    let png = render_png(&doc, &runtime).expect("render");
    assert!(png.len() > 1000);
}

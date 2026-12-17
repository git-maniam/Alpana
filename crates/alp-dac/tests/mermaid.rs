use alp_dac::mermaid::{flowchart, label};
use alp_dac::{
    Content, Document, Endpoint, Item, Link, Rect, ShapeKind, Style, MAGIC, SCHEMA_VERSION,
};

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

fn shape(id: &str, parent: Option<&str>, s: ShapeKind, l: &str) -> Item {
    item(
        id,
        parent,
        Content::Shape {
            shape: s,
            label: l.into(),
        },
    )
}

fn to(id: &str) -> Endpoint {
    Endpoint::Item {
        item: id.into(),
        element: None,
    }
}

fn doc(items: Vec<Item>, links: Vec<Link>) -> Document {
    Document {
        magic: MAGIC.into(),
        schema_version: SCHEMA_VERSION,
        id: "d".into(),
        revision: 0,
        items,
        links,
    }
}

#[test]
fn shapes_groups_and_links_become_a_flowchart() {
    let mut icon = shape("c", None, ShapeKind::Box, "Cache");
    icon.style = Some(Style {
        icon: Some("aws:arch-amazon-ec2".into()),
        ..Style::default()
    });
    let d = doc(
        vec![
            item(
                "g",
                None,
                Content::Group {
                    label: "VPC".into(),
                },
            ),
            shape("a", Some("g"), ShapeKind::Box, "API"),
            shape("b", Some("g"), ShapeKind::Ellipse, "DB"),
            icon,
            shape("n", None, ShapeKind::Note, "see ADR"),
            item(
                "m",
                None,
                Content::Block {
                    kind: "gantt".into(),
                    text: "gantt\n".into(),
                },
            ),
        ],
        vec![
            Link {
                id: "l1".into(),
                from: to("a"),
                to: to("b"),
                label: "reads".into(),
                directed: true,
                style: None,
            },
            Link {
                id: "l2".into(),
                from: to("c"),
                to: to("g"),
                label: String::new(),
                directed: false,
                style: None,
            },
            Link {
                id: "l3".into(),
                from: to("a"),
                to: to("m"),
                label: String::new(),
                directed: true,
                style: None,
            },
            Link {
                id: "l4".into(),
                from: Endpoint::Item {
                    item: "m".into(),
                    element: Some("x".into()),
                },
                to: to("a"),
                label: String::new(),
                directed: true,
                style: None,
            },
        ],
    );
    let f = flowchart(&d).unwrap();
    assert_eq!(
        f.text.as_deref().unwrap(),
        "flowchart TD\n\
\x20   subgraph n0[\"VPC\"]\n\
\x20       n1[\"API\"]\n\
\x20       n2([\"DB\"])\n\
\x20   end\n\
\x20   n3[\"Cache\"]\n\
\x20   n4>\"see ADR\"]\n\
\x20   n1 -->|\"reads\"| n2\n\
\x20   n3 --- n0\n"
    );
    assert_eq!(f.left_out.len(), 4, "{:?}", f.left_out);
    assert!(f.left_out.iter().any(|l| l.starts_with("m:")));
    assert!(f
        .left_out
        .iter()
        .any(|l| l.starts_with("c:") && l.contains("icon")));
    assert!(f.left_out.iter().any(|l| l.starts_with("l3:")));
    assert!(f.left_out.iter().any(|l| l.starts_with("l4:")));
}

#[test]
fn only_blocks_gives_no_text_and_hostile_labels_stay_quoted() {
    let only_block = doc(
        vec![item(
            "m",
            None,
            Content::Block {
                kind: "gantt".into(),
                text: String::new(),
            },
        )],
        vec![],
    );
    let f = flowchart(&only_block).unwrap();
    assert!(f.text.is_none() && f.left_out.len() == 1);

    assert_eq!(label("a\"b<c>#d\ne"), "\"a#quot;b#lt;c#gt;#35;d<br/>e\"");
    assert_eq!(label("x\u{1}y"), "\"xy\"");
    let d = doc(
        vec![shape(
            "a",
            None,
            ShapeKind::Box,
            "\"]\n    A --> B\n    x[\"",
        )],
        vec![],
    );
    let text = flowchart(&d).unwrap().text.unwrap();
    assert_eq!(text.lines().count(), 2, "{text}");
    assert!(flowchart(&doc(
        vec![],
        vec![Link {
            id: "l".into(),
            from: to("x"),
            to: to("y"),
            label: String::new(),
            directed: true,
            style: None,
        }]
    ))
    .is_err());
}

/// Needs the `mmdc` oracle (`cargo xtask oracle`): the flowchart of the shipped example and of
/// hostile labels is accepted by real Mermaid.
#[test]
#[ignore = "oracle"]
fn oracle_flowchart_export_renders() {
    if !alp_testkit::oracle_available() {
        eprintln!("SKIP: oracle not installed");
        return;
    }
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/examples/mixed.alpdiag"
    ))
    .unwrap();
    let alp_dac::OpenDocument::Editable(example) = alp_dac::decode(&bytes).unwrap() else {
        panic!("example is not editable");
    };
    let hostile = doc(
        vec![
            item(
                "g",
                None,
                Content::Group {
                    label: "G \"x\" <b> #1".into(),
                },
            ),
            shape("a", Some("g"), ShapeKind::Box, "\"]\n    A --> B\n    x[\""),
            shape("b", None, ShapeKind::Ellipse, "end subgraph %% comment"),
            shape("c", None, ShapeKind::Note, "multi\nline"),
        ],
        vec![Link {
            id: "l".into(),
            from: to("a"),
            to: to("b"),
            label: "a|b \"q\"".into(),
            directed: true,
            style: None,
        }],
    );
    let mut sources = Vec::new();
    for d in [&example, &hostile] {
        sources.push(flowchart(d).unwrap().text.expect("has shapes"));
    }
    for (src, result) in sources.iter().zip(alp_testkit::render_batch(&sources)) {
        assert!(result.is_ok(), "mmdc rejected:\n{src}\n{result:?}");
    }
}

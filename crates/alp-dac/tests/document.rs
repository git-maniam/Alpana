use alp_dac::{
    decode, encode, validate, Content, Document, Endpoint, Error, Item, Link, OpenDocument, Rect,
    ShapeKind, Style, MAGIC, MAX_BLOCK_BYTES, MAX_BYTES, MAX_DEPTH, MAX_ITEMS, MAX_LINKS,
    SCHEMA_VERSION,
};

fn rect() -> Rect {
    Rect {
        x: -1.0,
        y: 0.0,
        w: 100.0,
        h: 30.0,
    }
}

fn item(id: &str, parent: Option<&str>, content: Content) -> Item {
    Item {
        id: id.into(),
        parent: parent.map(Into::into),
        rect: rect(),
        z: 0,
        style: None,
        content,
    }
}

fn group(id: &str, parent: Option<&str>) -> Item {
    item(id, parent, Content::Group { label: id.into() })
}

fn link(id: &str, from: Endpoint, to: Endpoint) -> Link {
    Link {
        id: id.into(),
        from,
        to,
        label: "reads".into(),
        directed: true,
        style: None,
    }
}

fn to_item(id: &str) -> Endpoint {
    Endpoint::Item {
        item: id.into(),
        element: None,
    }
}

fn document() -> Document {
    Document {
        magic: MAGIC.into(),
        schema_version: SCHEMA_VERSION,
        id: "doc".into(),
        revision: 2,
        items: vec![
            group("g", None),
            item(
                "flow",
                Some("g"),
                Content::Block {
                    kind: "flowchart".into(),
                    text: "flowchart TD\n    A --> B\n".into(),
                },
            ),
            item(
                "gantt",
                None,
                Content::Block {
                    kind: "gantt".into(),
                    text: "gantt\n    title T\n".into(),
                },
            ),
            item(
                "note",
                None,
                Content::Shape {
                    shape: ShapeKind::Note,
                    label: "hi".into(),
                },
            ),
        ],
        links: vec![
            link(
                "l1",
                Endpoint::Item {
                    item: "flow".into(),
                    element: Some("A".into()),
                },
                to_item("gantt"),
            ),
            link("l2", to_item("note"), Endpoint::Point { x: 1.0, y: 2.0 }),
        ],
    }
}

fn invalid(doc: &Document) -> bool {
    matches!(validate(doc), Err(Error::Invalid(_)))
}

#[test]
fn round_trips_deterministically() {
    let doc = document();
    let bytes = encode(&doc).unwrap();
    assert_eq!(encode(&doc).unwrap(), bytes);
    assert_eq!(decode(&bytes).unwrap(), OpenDocument::Editable(doc));
}

#[test]
fn future_version_is_read_only_with_exact_bytes() {
    let bytes = br#"{"magic":"alpana.diagram","schema_version":99,"anything":[1,2]}"#;
    match decode(bytes).unwrap() {
        OpenDocument::ReadOnlyFuture {
            schema_version,
            original,
        } => {
            assert_eq!(schema_version, 99);
            assert_eq!(original, bytes);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn bad_envelopes_are_rejected() {
    let good = String::from_utf8(encode(&document()).unwrap()).unwrap();
    let bad = |s: String| decode(s.as_bytes()).is_err();
    assert!(bad(good.replace("alpana.diagram", "other")));
    assert!(bad(
        good.replace("\"schema_version\":1", "\"schema_version\":0")
    ));
    assert!(bad(
        good.replace("\"revision\":2", "\"revision\":2,\"extra\":1")
    ));
    assert!(bad(good.replace("\"z\":0", "\"z\":0,\"extra\":1")));
    assert!(decode(b"[1]").is_err());
    assert!(decode(b"\xff").is_err());
    assert!(matches!(
        decode(&vec![b' '; MAX_BYTES + 1]),
        Err(Error::TooLarge)
    ));
}

#[test]
fn positional_arrays_are_rejected() {
    for text in [
        r#"{"magic":"alpana.diagram","schema_version":1,"id":"d","revision":0,"items":[["a"]],"links":[]}"#,
        r#"{"magic":"alpana.diagram","schema_version":1,"id":"d","revision":0,"items":[{"id":"a","parent":null,"rect":[0,0,1,1],"z":0,"content":{"type":"group","label":""}}],"links":[]}"#,
        r#"{"magic":"alpana.diagram","schema_version":1,"id":"d","revision":0,"items":[],"links":[{"id":"l","from":["x"],"to":{"type":"point","x":0,"y":0},"label":"","directed":true}]}"#,
    ] {
        assert!(
            matches!(decode(text.as_bytes()), Err(Error::InvalidShape)),
            "{text}"
        );
    }
}

#[test]
fn references_and_ids_are_checked() {
    let mut d = document();
    d.items[2].id = "flow".into();
    assert!(invalid(&d), "duplicate item id");

    let mut d = document();
    d.links[0].id = "note".into();
    assert!(invalid(&d), "link id collides with item id");

    let mut d = document();
    d.links[0].to = to_item("missing");
    assert!(invalid(&d), "missing endpoint");

    let mut d = document();
    d.links[1].from = Endpoint::Item {
        item: "note".into(),
        element: Some("x".into()),
    };
    assert!(invalid(&d), "element endpoint on a non-block");

    let mut d = document();
    d.items[2].parent = Some("note".into());
    assert!(invalid(&d), "parent that is not a group");

    let mut d = document();
    d.items[1].parent = Some("missing".into());
    assert!(invalid(&d), "missing parent");
}

#[test]
fn nesting_cycle_and_depth_limit() {
    let mut d = document();
    d.items = vec![group("a", Some("b")), group("b", Some("a"))];
    d.links.clear();
    assert!(invalid(&d), "cycle");

    let chain = |n: usize| {
        let mut d = document();
        d.links.clear();
        d.items = (0..n)
            .map(|i| {
                group(
                    &format!("g{i}"),
                    (i > 0).then(|| format!("g{}", i - 1)).as_deref(),
                )
            })
            .collect();
        d
    };
    assert!(validate(&chain(MAX_DEPTH)).is_ok());
    assert!(invalid(&chain(MAX_DEPTH + 1)));
}

#[test]
fn geometry_and_text_bounds() {
    for r in [
        Rect {
            x: f64::NAN,
            ..rect()
        },
        Rect { w: -1.0, ..rect() },
        Rect {
            h: f64::INFINITY,
            ..rect()
        },
    ] {
        let mut d = document();
        d.items[0].rect = r;
        assert!(invalid(&d));
    }
    let mut d = document();
    d.items[0].rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    };
    assert!(validate(&d).is_ok(), "zero size is allowed");

    let mut d = document();
    d.links[1].to = Endpoint::Point {
        x: f64::NAN,
        y: 0.0,
    };
    assert!(invalid(&d));

    let block = |len: usize| Content::Block {
        kind: "flowchart".into(),
        text: "a".repeat(len),
    };
    let mut d = document();
    d.items[1].content = block(MAX_BLOCK_BYTES);
    assert!(validate(&d).is_ok());
    d.items[1].content = block(MAX_BLOCK_BYTES + 1);
    assert!(invalid(&d));

    let mut d = document();
    d.items[3].content = Content::Shape {
        shape: ShapeKind::Box,
        label: "a\0b".into(),
    };
    assert!(invalid(&d));
    let mut d = document();
    d.items[1].content = Content::Block {
        kind: String::new(),
        text: String::new(),
    };
    assert!(invalid(&d), "empty kind");
}

#[test]
fn count_limits_accept_boundary_and_reject_one_over() {
    let mut d = document();
    d.links.clear();
    d.items = (0..MAX_ITEMS)
        .map(|i| group(&format!("i{i}"), None))
        .collect();
    assert!(validate(&d).is_ok());
    d.items.push(group("extra", None));
    assert!(invalid(&d));

    let mut d = document();
    d.links = (0..MAX_LINKS)
        .map(|i| link(&format!("l{i}"), to_item("note"), to_item("gantt")))
        .collect();
    assert!(validate(&d).is_ok());
    d.links
        .push(link("extra", to_item("note"), to_item("gantt")));
    assert!(invalid(&d));
}

#[test]
fn oversized_encoded_document_is_refused() {
    let mut d = document();
    d.items = (0..11)
        .map(|i| {
            item(
                &format!("b{i}"),
                None,
                Content::Block {
                    kind: "flowchart".into(),
                    text: "a".repeat(MAX_BLOCK_BYTES),
                },
            )
        })
        .collect();
    d.links.clear();
    assert!(matches!(encode(&d), Err(Error::TooLarge)));
}

fn styled(style: Style, content: Content) -> Document {
    let mut d = document();
    d.items.push(Item {
        id: "styled".into(),
        parent: None,
        rect: rect(),
        z: 0,
        style: Some(style),
        content,
    });
    d
}

fn shape_content() -> Content {
    Content::Shape {
        shape: ShapeKind::Box,
        label: String::new(),
    }
}

#[test]
fn styles_round_trip_and_old_files_without_them_still_open() {
    let d = styled(
        Style {
            fill: Some("#ff8800".into()),
            stroke: Some("#11223344".into()),
            icon: Some("aws:arch-amazon-ec2".into()),
        },
        shape_content(),
    );
    let bytes = encode(&d).unwrap();
    assert_eq!(decode(&bytes).unwrap(), OpenDocument::Editable(d));
    // A document written before styles existed has no `style` keys and is unchanged on save.
    let plain = document();
    let text = String::from_utf8(encode(&plain).unwrap()).unwrap();
    assert!(!text.contains("style"));
    assert_eq!(
        decode(text.as_bytes()).unwrap(),
        OpenDocument::Editable(plain)
    );
}

#[test]
fn bad_colours_icons_and_misplaced_icons_are_rejected() {
    let bad_fill = |f: &str| {
        styled(
            Style {
                fill: Some(f.into()),
                ..Style::default()
            },
            shape_content(),
        )
    };
    for f in [
        "red",
        "#fff",
        "#12345",
        "#gggggg",
        "ff8800",
        "#ff8800ff00",
        "",
    ] {
        assert!(invalid(&bad_fill(f)), "{f}");
    }
    for f in ["#ff8800", "#FF8800", "#ff880080"] {
        assert!(validate(&bad_fill(f)).is_ok(), "{f}");
    }
    let icon = |i: &str, c: Content| {
        styled(
            Style {
                icon: Some(i.into()),
                ..Style::default()
            },
            c,
        )
    };
    for i in ["ec2", "aws:", ":x", "AWS:ec2", "aws:a b", "aws:ec2\n"] {
        assert!(invalid(&icon(i, shape_content())), "{i:?}");
    }
    assert!(validate(&icon("aws:arch-amazon-ec2", shape_content())).is_ok());
    // Icons belong on shapes.
    assert!(invalid(&icon(
        "aws:arch-amazon-ec2",
        Content::Group {
            label: String::new()
        }
    )));
    // Unknown style keys are refused like any unknown field.
    let text =
        String::from_utf8(encode(&styled(Style::default(), shape_content())).unwrap()).unwrap();
    assert!(decode(
        text.replace("\"style\":{}", "\"style\":{\"glow\":1}")
            .as_bytes()
    )
    .is_err());
}

#[test]
fn link_styles_round_trip_and_old_files_have_none() {
    use alp_dac::{LineType, LinkStyle, CONNECTOR_PRESETS};
    let mut d = document();
    d.links[0].style = Some(LinkStyle::new(LineType::Dotted, true, true, true));
    let OpenDocument::Editable(back) = decode(&encode(&d).unwrap()).unwrap() else {
        panic!("editable");
    };
    assert_eq!(back, d);
    assert_eq!(
        back.links[0].effective_style(),
        LinkStyle::new(LineType::Dotted, true, true, true)
    );
    // A file written before CR-009 has no `style`: the arrow comes from `directed`.
    let old = r#"{"magic":"alpana.diagram","schema_version":1,"id":"d","revision":0,"items":[{"id":"a","parent":null,"rect":{"x":0,"y":0,"w":1,"h":1},"z":0,"content":{"type":"group","label":""}}],"links":[{"id":"l","from":{"type":"point","x":0,"y":0},"to":{"type":"item","item":"a","element":null},"label":"","directed":true}]}"#;
    let OpenDocument::Editable(old) = decode(old.as_bytes()).unwrap() else {
        panic!("editable");
    };
    assert_eq!(old.links[0].style, None);
    assert!(old.links[0].effective_style().end_arrow);
    assert!(!String::from_utf8(encode(&old).unwrap())
        .unwrap()
        .contains("\"style\":{"));
    // Unknown fields and values in a style are rejected.
    for bad in [r#""style":{"line":"wavy"}"#, r#""style":{"glow":true}"#] {
        let text = format!(
            r#"{{"magic":"alpana.diagram","schema_version":1,"id":"d","revision":0,"items":[],"links":[{{"id":"l","from":{{"type":"point","x":0,"y":0}},"to":{{"type":"point","x":1,"y":1}},"label":"","directed":false,{bad}}}]}}"#
        );
        assert!(decode(text.as_bytes()).is_err(), "{bad}");
    }
    assert_eq!(CONNECTOR_PRESETS.len(), 9);
    assert_eq!(
        LinkStyle::preset("thick-arrow"),
        Some(LinkStyle::new(LineType::Thick, false, true, false))
    );
    assert_eq!(LinkStyle::preset("nope"), None);
}

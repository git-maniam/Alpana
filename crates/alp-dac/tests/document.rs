use alp_dac::{
    decode, encode, validate, Cluster, Document, Edge, Error, Geometry, Graph, Node, OpenDocument,
    ENGINE, MAGIC, MAX_BYTES, MAX_CLUSTERS, MAX_CLUSTER_DEPTH, MAX_EDGES, MAX_NODES,
    SCHEMA_VERSION,
};

fn document() -> Document {
    Document {
        magic: MAGIC.into(),
        schema_version: SCHEMA_VERSION,
        engine: ENGINE.into(),
        generator_version: "1".into(),
        catalog_version: "1".into(),
        graph: Graph {
            id: "graph".into(),
            revision: 2,
            layout_revision: 1,
            nodes: vec![
                Node {
                    id: "a".into(),
                    resource: "generic.service".into(),
                    label: "API".into(),
                    parent: Some("group".into()),
                    geometry: Some(Geometry {
                        x: -1.0,
                        y: 0.0,
                        width: 100.0,
                        height: 30.0,
                    }),
                },
                Node {
                    id: "b".into(),
                    resource: "generic.database".into(),
                    label: "Store".into(),
                    parent: None,
                    geometry: None,
                },
            ],
            edges: vec![Edge {
                id: "e".into(),
                from: "a".into(),
                to: "b".into(),
                label: "reads".into(),
                directed: true,
            }],
            clusters: vec![Cluster {
                id: "group".into(),
                label: "Group".into(),
                parent: None,
                geometry: None,
            }],
        },
    }
}

#[test]
fn validated_document_round_trips_deterministically() {
    let doc = document();
    let bytes = encode(&doc).unwrap();
    assert_eq!(encode(&doc).unwrap(), bytes);
    assert_eq!(decode(&bytes).unwrap(), OpenDocument::Editable(doc));
}

#[test]
fn future_version_remains_read_only_with_exact_original_bytes() {
    let bytes = br#"{ "magic":"alpana.managed-diagram", "schema_version":2, "engine":"diagrams_python_managed", "unknown":{"data":true} }"#;
    assert_eq!(
        decode(bytes).unwrap(),
        OpenDocument::ReadOnlyFuture {
            schema_version: 2,
            original: bytes.to_vec()
        }
    );
}

#[test]
fn wrong_discriminators_unknown_fields_and_malformed_input_are_rejected() {
    let mut doc = document();
    doc.magic = "other".into();
    assert!(matches!(encode(&doc), Err(Error::InvalidMagic)));
    doc = document();
    doc.engine = "other".into();
    assert!(matches!(encode(&doc), Err(Error::UnknownEngine)));
    doc = document();
    doc.schema_version = 0;
    assert!(matches!(encode(&doc), Err(Error::UnsupportedVersion)));
    let mut value = serde_json::to_value(document()).unwrap();
    value["graph"]["nodes"][0]["unrecognized"] = true.into();
    assert!(matches!(
        decode(&serde_json::to_vec(&value).unwrap()),
        Err(Error::Json(_))
    ));
    assert!(matches!(decode(b"{\xff"), Err(Error::InvalidUtf8)));
    assert!(matches!(
        decode(&vec![b' '; MAX_BYTES + 1]),
        Err(Error::TooLarge)
    ));
}

#[test]
fn invalid_utf8_in_unknown_future_fields_cannot_bypass_validation() {
    let mut bytes = br#"{"magic":"alpana.managed-diagram","schema_version":2,"engine":"diagrams_python_managed","future":""#.to_vec();
    bytes.push(0xff);
    bytes.extend_from_slice(br#""}"#);
    assert!(matches!(decode(&bytes), Err(Error::InvalidUtf8)));
}

#[test]
fn positional_arrays_are_rejected_for_every_document_object() {
    let future_array = br#"["alpana.managed-diagram",2,"diagrams_python_managed"]"#;
    assert!(matches!(decode(future_array), Err(Error::InvalidShape)));

    let original = serde_json::to_value(document()).unwrap();
    for (collection, index) in [("nodes", 0), ("edges", 0), ("clusters", 0)] {
        let mut value = original.clone();
        value["graph"][collection][index] = serde_json::json!([]);
        assert!(
            matches!(
                decode(&serde_json::to_vec(&value).unwrap()),
                Err(Error::InvalidShape)
            ),
            "{collection}"
        );
    }
    let mut value = original.clone();
    value["graph"] = serde_json::json!([]);
    assert!(matches!(
        decode(&serde_json::to_vec(&value).unwrap()),
        Err(Error::InvalidShape)
    ));
    let mut value = original;
    value["graph"]["nodes"][0]["geometry"] = serde_json::json!([1, 2, 3, 4]);
    assert!(matches!(
        decode(&serde_json::to_vec(&value).unwrap()),
        Err(Error::InvalidShape)
    ));
}

#[test]
fn duplicate_ids_and_missing_references_are_rejected() {
    let mut doc = document();
    doc.graph.edges[0].id = "a".into();
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
    doc = document();
    doc.graph.edges[0].to = "missing".into();
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
    doc = document();
    doc.graph.nodes[0].parent = Some("missing".into());
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
    doc = document();
    doc.graph.clusters[0].parent = Some("missing".into());
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
}

#[test]
fn cluster_cycle_and_depth_limit_are_checked() {
    let mut doc = document();
    doc.graph.clusters[0].parent = Some("group".into());
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
    doc = document();
    doc.graph.clusters.clear();
    doc.graph.nodes[0].parent = None;
    for i in 0..MAX_CLUSTER_DEPTH {
        doc.graph.clusters.push(Cluster {
            id: format!("c{i}"),
            label: String::new(),
            parent: if i == 0 {
                None
            } else {
                Some(format!("c{}", i - 1))
            },
            geometry: None,
        });
    }
    assert!(validate(&doc).is_ok());
    doc.graph.clusters.push(Cluster {
        id: "too-deep".into(),
        label: String::new(),
        parent: Some(format!("c{}", MAX_CLUSTER_DEPTH - 1)),
        geometry: None,
    });
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
}

#[test]
fn invalid_geometry_and_element_counts_fail_before_serialization() {
    let mut doc = document();
    doc.graph.nodes[0].geometry.as_mut().unwrap().width = f64::NAN;
    assert!(matches!(encode(&doc), Err(Error::InvalidGraph(_))));
    doc = document();
    doc.graph.nodes[0].geometry.as_mut().unwrap().height = -1.0;
    assert!(matches!(encode(&doc), Err(Error::InvalidGraph(_))));
    doc = document();
    doc.graph
        .nodes
        .resize(MAX_NODES + 1, doc.graph.nodes[0].clone());
    assert!(matches!(encode(&doc), Err(Error::InvalidGraph(_))));
    doc = document();
    doc.graph
        .edges
        .resize(MAX_EDGES + 1, doc.graph.edges[0].clone());
    assert!(matches!(encode(&doc), Err(Error::InvalidGraph(_))));
}

#[test]
fn oversized_encoded_document_and_control_characters_are_rejected() {
    let mut doc = document();
    doc.graph.nodes[0].id = "\0bad".into();
    assert!(matches!(encode(&doc), Err(Error::InvalidGraph(_))));
    doc = document();
    doc.graph.nodes.clear();
    doc.graph.edges.clear();
    for i in 0..200 {
        doc.graph.nodes.push(Node {
            id: format!("n{i}"),
            resource: "generic.service".into(),
            label: "x".repeat(60_000),
            parent: None,
            geometry: None,
        });
    }
    assert!(matches!(encode(&doc), Err(Error::TooLarge)));
}

#[test]
fn identifier_and_text_limits_accept_the_boundary_and_reject_one_byte_over() {
    let mut doc = document();
    doc.graph.id = "g".repeat(256);
    doc.generator_version = "v".repeat(256);
    doc.graph.nodes[0].id = "n".repeat(256);
    doc.graph.nodes[0].resource = "r".repeat(256);
    doc.graph.edges[0].from = doc.graph.nodes[0].id.clone();
    doc.graph.nodes[0].label = "x".repeat(65_536);
    doc.graph.edges[0].label = "y".repeat(65_536);
    doc.graph.clusters[0].label = "z".repeat(65_536);
    assert!(encode(&doc).is_ok());

    doc.graph.nodes[0].id.push('n');
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
    doc.graph.nodes[0].id.pop();
    doc.graph.nodes[0].label.push('x');
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
}

#[test]
fn geometry_accepts_finite_extremes_and_zero_dimensions() {
    let mut doc = document();
    doc.graph.nodes[0].geometry = Some(Geometry {
        x: f64::MIN,
        y: f64::MAX,
        width: 0.0,
        height: 0.0,
    });
    assert!(validate(&doc).is_ok());

    doc.graph.nodes[0].geometry.as_mut().unwrap().width = f64::INFINITY;
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
    doc.graph.nodes[0].geometry.as_mut().unwrap().width = -f64::MIN_POSITIVE;
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
}

#[test]
fn each_element_count_limit_accepts_its_boundary_and_rejects_one_over() {
    let mut doc = document();
    doc.graph.nodes.clear();
    doc.graph.edges.clear();
    doc.graph.clusters.clear();
    for i in 0..MAX_NODES {
        doc.graph.nodes.push(Node {
            id: format!("n{i}"),
            resource: "generic.service".into(),
            label: String::new(),
            parent: None,
            geometry: None,
        });
    }
    for i in 0..MAX_EDGES {
        doc.graph.edges.push(Edge {
            id: format!("e{i}"),
            from: "n0".into(),
            to: "n1".into(),
            label: String::new(),
            directed: true,
        });
    }
    for i in 0..MAX_CLUSTERS {
        doc.graph.clusters.push(Cluster {
            id: format!("c{i}"),
            label: String::new(),
            parent: None,
            geometry: None,
        });
    }
    assert!(validate(&doc).is_ok());

    doc.graph.nodes.push(Node {
        id: "n-over".into(),
        resource: "generic.service".into(),
        label: String::new(),
        parent: None,
        geometry: None,
    });
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
    doc.graph.nodes.pop();
    doc.graph.edges.push(Edge {
        id: "e-over".into(),
        from: "n0".into(),
        to: "n1".into(),
        label: String::new(),
        directed: true,
    });
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
    doc.graph.edges.pop();
    doc.graph.clusters.push(Cluster {
        id: "c-over".into(),
        label: String::new(),
        parent: None,
        geometry: None,
    });
    assert!(matches!(validate(&doc), Err(Error::InvalidGraph(_))));
}

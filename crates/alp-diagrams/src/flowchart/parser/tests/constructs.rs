//! Spans and model content of every supported construct.

use super::*;

#[test]
fn nodes_with_classic_shapes() {
    let src = "flowchart TD\n  A[Rect text]\n  B([Stadium])\n  C[(DB)]\n  D(((Dbl)))\n  E>Flag]\n  F{{Hex}}\n  G[/Para/]\n  H[\\Alt\\]\n  I[/Trap\\]\n";
    let p = parse(src);
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    let shape = |n: &str| p.f.nodes[n].shape.clone();
    assert_eq!(shape("A"), "rect");
    assert_eq!(shape("B"), "stadium");
    assert_eq!(shape("C"), "cyl");
    assert_eq!(shape("D"), "dbl-circ");
    assert_eq!(shape("E"), "odd");
    assert_eq!(shape("F"), "hex");
    let a = &p.f.nodes["A"];
    let LabelSite::Classic(l) = &a.spans.label else {
        panic!()
    };
    assert_eq!(p.at(l), "Rect text");
    let ShapeSite::Classic { open, close } = &a.spans.shape else {
        panic!()
    };
    assert_eq!((p.at(open), p.at(close)), ("[", "]"));
    assert_eq!(p.at(&a.spans.id), "A");
    assert_eq!(p.at(&a.spans.stmt), "A[Rect text]");
    let b = &p.f.nodes["B"];
    let ShapeSite::Classic { open, close } = &b.spans.shape else {
        panic!()
    };
    assert_eq!((p.at(open), p.at(close)), ("([", "])"));
    assert_eq!(b.label.as_ref().unwrap().text, "Stadium");
}

#[test]
fn quoted_and_markdown_labels() {
    let p = parse(
        "flowchart LR\n  A[\"Say (hi)\"]\n  B[\"`**bold**`\"]\n  C[\"A double quote:#quot;\"]\n",
    );
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    let a = p.f.nodes["A"].label.as_ref().unwrap();
    assert_eq!((a.text.as_str(), a.quoted), ("Say (hi)", true));
    let LabelSite::Classic(l) = &p.f.nodes["A"].spans.label else {
        panic!()
    };
    assert_eq!(p.at(l), "\"Say (hi)\"");
    assert!(p.f.nodes["B"].label.as_ref().unwrap().markdown);
    assert_eq!(
        p.f.nodes["C"].label.as_ref().unwrap().text,
        "A double quote:\""
    );
}

#[test]
fn metadata_blocks() {
    let src = "flowchart TD\n  A@{ shape: cyl, label: \"Database\", icon: \"fa:db\" }\n  B@{ shape: diamond }\n  C@{ shape: question }\n";
    let p = parse(src);
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    let a = &p.f.nodes["A"];
    assert_eq!(a.shape, "cyl");
    assert_eq!(a.label.as_ref().unwrap().text, "Database");
    assert_eq!(a.meta["icon"].text, "fa:db");
    let ShapeSite::Data { value } = &a.spans.shape else {
        panic!()
    };
    assert_eq!(p.at(value), "cyl");
    let LabelSite::Data(l) = &a.spans.label else {
        panic!()
    };
    assert_eq!(p.at(l), "\"Database\"");
    let d = &a.spans.data[0];
    assert!(p.at(&d.block).starts_with("@{") && p.at(&d.block).ends_with('}'));
    assert_eq!(p.at(&d.stmt), p.at(&a.spans.stmt));
    let keys: Vec<&str> = d.entries.iter().map(|e| p.at(&e.key_span)).collect();
    assert_eq!(keys, ["shape", "label", "icon"]);
    assert_eq!(p.f.nodes["B"].shape, shapes_key("diamond"));
    assert_eq!(p.f.nodes["C"].shape, shapes_key("question"));
}

fn shapes_key(name: &str) -> String {
    super::super::super::shapes::canonical_key(name)
        .unwrap()
        .to_string()
}

#[test]
fn edge_operators() {
    let src = "flowchart LR\n A --> B\n A --- C\n A -.-> D\n A ==> E\n A ~~~ F\n A <--> G\n A --o H\n A --x I\n A ---> J\n";
    let p = parse(src);
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    let e = &p.f.edges;
    assert_eq!(e.len(), 9);
    assert_eq!(
        (e[0].line, e[0].end, e[0].min_len),
        (LineStyle::Solid, Marker::Arrow, 1)
    );
    assert_eq!((e[1].line, e[1].end), (LineStyle::Solid, Marker::None));
    assert_eq!((e[2].line, e[2].end), (LineStyle::Dotted, Marker::Arrow));
    assert_eq!(e[3].line, LineStyle::Thick);
    assert_eq!(e[4].line, LineStyle::Invisible);
    assert_eq!((e[5].start, e[5].end), (Marker::Arrow, Marker::Arrow));
    assert_eq!(e[6].end, Marker::Circle);
    assert_eq!(e[7].end, Marker::Cross);
    assert_eq!(e[8].min_len, 2);
    assert_eq!(p.at(&e[0].spans.op), "-->");
    assert_eq!(p.at(&e[0].spans.from), "A");
    assert_eq!(p.at(&e[0].spans.to), "B");
    assert_eq!(p.at(&e[0].spans.stmt), "A --> B");
    assert_eq!(p.at(&e[5].spans.link), "<-->");
}

#[test]
fn edge_labels_pipe_and_inline() {
    let p = parse("flowchart LR\n A -->|yes| B\n A -- no --> C\n A == \"thick text\" ==> D\n A -. dotted .-> E\n");
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    let e = &p.f.edges;
    assert_eq!(e[0].spans.label_form, LabelForm::Pipe);
    assert_eq!(p.at(e[0].spans.label.as_ref().unwrap()), "yes");
    assert_eq!(p.at(e[0].spans.label_with_pipes.as_ref().unwrap()), "|yes|");
    assert_eq!(p.at(&e[0].spans.op), "-->");
    assert_eq!(e[0].label.as_ref().unwrap().text, "yes");
    assert_eq!(e[1].spans.label_form, LabelForm::Inline);
    assert_eq!(p.at(&e[1].spans.op), "-- no -->");
    assert_eq!(p.at(e[1].spans.op_start.as_ref().unwrap()), "--");
    assert_eq!(p.at(&e[1].spans.link), "-->");
    assert_eq!(p.at(e[1].spans.label.as_ref().unwrap()), "no");
    assert_eq!(e[2].label.as_ref().unwrap().text, "thick text");
    assert_eq!(e[2].line, LineStyle::Thick);
    assert_eq!(p.at(&e[3].spans.op), "-. dotted .->");
    assert_eq!(e[3].line, LineStyle::Dotted);
}

#[test]
fn edge_ids_and_edge_metadata() {
    let p = parse("flowchart LR\n A e1@--> B\n e1@{ animate: true, curve: linear }\n");
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    let e = &p.f.edges[0];
    assert_eq!(e.name.as_deref(), Some("e1"));
    assert_eq!(p.at(e.spans.id.as_ref().unwrap()), "e1");
    assert_eq!(p.at(&e.spans.link), "-->");
    assert_eq!(e.meta["animate"].text, "true");
    assert_eq!(e.spans.data.len(), 1);
    assert!(!p.f.nodes.contains_key("e1"), "edge id is not a node");
    assert_eq!(
        p.at(&e.spans.data[0].stmt),
        "e1@{ animate: true, curve: linear }"
    );
}

#[test]
fn fans_and_chains() {
    let p = parse("flowchart TD\n A & B --> C & D\n X --> Y --> Z\n");
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    let pairs: Vec<(String, String)> =
        p.f.edges
            .iter()
            .map(|e| (e.from.clone(), e.to.clone()))
            .collect();
    let s = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(
        pairs,
        [
            s("A", "C"),
            s("A", "D"),
            s("B", "C"),
            s("B", "D"),
            s("X", "Y"),
            s("Y", "Z")
        ]
    );
    let e = &p.f.edges;
    assert_eq!(e[0].spans.from, e[1].spans.from);
    assert_ne!(e[0].spans.to, e[1].spans.to);
    assert_eq!(p.at(&e[0].spans.stmt), "A & B --> C & D");
    assert_eq!(e[0].spans.stmt, e[3].spans.stmt);
    assert_eq!(p.at(&e[5].spans.from), "Y");
    assert_eq!(e[4].spans.to, p.f.mentions["Y"][0].span);
}

#[test]
fn class_marks_and_mentions() {
    let p = parse("flowchart TD\n A:::hot --> B[x]:::c1:::c2\n");
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    assert_eq!(p.f.nodes["A"].classes, ["hot"]);
    assert_eq!(p.f.nodes["B"].classes, ["c1", "c2"]);
    let marks: Vec<&str> = p.f.nodes["B"]
        .spans
        .class_marks
        .iter()
        .map(|m| p.at(m))
        .collect();
    assert_eq!(marks, [":::c1", ":::c2"]);
    let m = &p.f.mentions["A"];
    assert_eq!(m.len(), 1);
    assert_eq!(p.at(&m[0].span), "A");
    assert_eq!(p.at(&m[0].stmt), "A:::hot --> B[x]:::c1:::c2");
    assert_eq!(m[0].role, MentionRole::Vertex);
}

#[test]
fn later_mention_overrides_label_and_keeps_statement() {
    let p = parse("flowchart TD\n A --> B\n B[Beta]\n");
    let b = &p.f.nodes["B"];
    assert_eq!(b.label.as_ref().unwrap().text, "Beta");
    assert_eq!(p.at(&b.spans.stmt), "B[Beta]");
    assert_eq!(p.at(&b.spans.id), "B");
    assert_eq!(p.f.mentions["B"].len(), 2);
}

#[test]
fn ox_hazard_is_flagged() {
    let p = parse("flowchart LR\n A---oB\n C --o D\n");
    let e = &p.f.edges;
    assert_eq!(p.at(e[0].spans.ox_hazard.as_ref().unwrap()), "o");
    assert!(e[1].spans.ox_hazard.is_none());
}

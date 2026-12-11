//! Subgraphs and the statement kinds that do not draw anything.

use super::*;

#[test]
fn subgraphs_nested_with_titles() {
    let src = "flowchart TB\n  subgraph one [First]\n    direction LR\n    a1 --> a2\n    subgraph inner\n      b\n    end\n  end\n  subgraph \"Quoted title\"\n    c\n  end\n  subgraph\n    d\n  end\n  x --> one\n";
    let p = parse(src);
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    assert_eq!(p.f.subgraphs.len(), 4);
    let one = p.f.subgraph("one").unwrap();
    assert_eq!(one.title.text, "First");
    assert_eq!(one.direction, Some(Direction::LR));
    assert_eq!(p.at(one.spans.id.as_ref().unwrap()), "one");
    assert_eq!(p.at(one.spans.title.as_ref().unwrap()), "First");
    assert_eq!(p.at(&one.spans.keyword), "subgraph");
    assert_eq!(p.at(&one.spans.header), "subgraph one [First]");
    assert_eq!(p.at(one.spans.end.as_ref().unwrap()), "end");
    assert!(
        p.at(&one.spans.block).starts_with("subgraph one")
            && p.at(&one.spans.block).ends_with("end")
    );
    assert!(p.at(&one.spans.block).contains("inner"));
    let (st, v) = one.spans.direction.clone().unwrap();
    assert_eq!((p.at(&st), p.at(&v)), ("direction LR", "LR"));
    let inner = p.f.subgraph("inner").unwrap();
    assert_eq!(inner.parent.as_deref(), Some("one"));
    assert_eq!(p.f.nodes["b"].parent.as_deref(), Some("inner"));
    assert_eq!(p.f.nodes["a1"].parent.as_deref(), Some("one"));
    assert_eq!(p.f.edges[0].scope.as_deref(), Some("one"));
    let q = &p.f.subgraphs[2];
    assert_eq!(
        (q.name.as_str(), q.explicit_id, q.title.text.as_str()),
        ("subGraph0", false, "Quoted title")
    );
    assert_eq!(p.f.subgraphs[3].name, "subGraph1");
    // The edge to a subgraph id does not create a node.
    assert!(!p.f.nodes.contains_key("one"));
    assert!(p.f.resolve("one").is_some());
    assert_eq!(p.f.edges[1].to, "one");
}

#[test]
fn node_belongs_to_the_subgraph_that_lists_it() {
    let p = parse("flowchart TB\n c1 --> a2\n subgraph one\n  a1 --> a2\n end\n");
    assert_eq!(p.f.nodes["c1"].parent, None);
    assert_eq!(p.f.nodes["a2"].parent.as_deref(), Some("one"));
}

#[test]
fn subgraph_metadata_block() {
    let p = parse("flowchart TB\n subgraph s\n  a\n end\n s@{ view: collapsed }\n");
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    let s = p.f.subgraph("s").unwrap();
    assert_eq!(s.meta["view"].text, "collapsed");
    assert_eq!(s.spans.data.len(), 1);
    assert!(!p.f.nodes.contains_key("s"));
}

#[test]
fn styling_statements() {
    let src = "flowchart TD\n A --> B\n classDef hot,cold fill:#f96,stroke:#333\n class A,B hot\n style A fill:#fff,stroke-width:2px;\n linkStyle 0 stroke:red\n linkStyle default interpolate basis\n linkStyle 0,1 interpolate linear stroke:blue\n";
    let p = parse(src);
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    let cd = &p.f.class_defs[0];
    assert_eq!(cd.names, ["hot", "cold"]);
    assert_eq!(cd.css, "fill:#f96,stroke:#333");
    assert_eq!(p.at(&cd.css_span), "fill:#f96,stroke:#333");
    assert_eq!(p.at(&cd.span), "classDef hot,cold fill:#f96,stroke:#333");
    let ca = &p.f.class_assigns[0];
    assert_eq!(
        (ca.targets.clone(), ca.class.as_str()),
        (vec!["A".to_string(), "B".to_string()], "hot")
    );
    assert_eq!(p.at(&ca.span), "class A,B hot");
    let m = p.f.mentions["A"]
        .iter()
        .find(|m| m.role == MentionRole::ClassTarget)
        .unwrap();
    assert_eq!(p.at(&m.span), "A");
    let st = &p.f.styles[0];
    assert_eq!(
        (st.target.as_str(), st.css.as_str()),
        ("A", "fill:#fff,stroke-width:2px")
    );
    assert_eq!(p.at(&st.span), "style A fill:#fff,stroke-width:2px");
    assert_eq!(p.f.link_styles.len(), 3);
    assert_eq!(p.f.link_styles[0].target, LinkTarget::Indices(vec![0]));
    assert_eq!(p.f.link_styles[1].target, LinkTarget::Default);
    assert_eq!(p.f.link_styles[1].interpolate.as_deref(), Some("basis"));
    assert_eq!(p.f.link_styles[1].css, "");
    assert_eq!(p.f.link_styles[2].target, LinkTarget::Indices(vec![0, 1]));
    assert_eq!(p.f.link_styles[2].css, "stroke:blue");
    assert_eq!(p.f.effective_classes("A"), ["hot"]);
}

#[test]
fn click_statements_are_recorded_not_run() {
    let src = "flowchart LR\n A --> B\n click A callback \"Tooltip\"\n click B call cb(1, 2)\n click A href \"https://x.org\" \"tip\" _blank\n click B \"https://y.org\" _self\n click A cb2\n";
    let p = parse(src);
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    let c = &p.f.clicks;
    assert_eq!(c.len(), 5);
    assert_eq!(
        c[0].action,
        ClickAction::Callback {
            name: "callback".into(),
            args: None
        }
    );
    assert_eq!(c[0].tooltip.as_deref(), Some("Tooltip"));
    assert_eq!(
        c[1].action,
        ClickAction::Callback {
            name: "cb".into(),
            args: Some("1, 2".into())
        }
    );
    assert_eq!(
        c[2].action,
        ClickAction::Link {
            url: "https://x.org".into(),
            href: true
        }
    );
    assert_eq!(
        (c[2].tooltip.as_deref(), c[2].link_target.as_deref()),
        (Some("tip"), Some("_blank"))
    );
    assert_eq!(
        c[3].action,
        ClickAction::Link {
            url: "https://y.org".into(),
            href: false
        }
    );
    assert_eq!(c[3].link_target.as_deref(), Some("_self"));
    assert_eq!(
        p.at(&c[2].span),
        "click A href \"https://x.org\" \"tip\" _blank"
    );
}

#[test]
fn accessibility_statements() {
    let p = parse("flowchart TD\n accTitle: My title\n accDescr: one line\n A\n");
    assert_eq!(p.f.acc_title.as_ref().unwrap().text, "My title");
    assert_eq!(
        p.at(&p.f.acc_title.as_ref().unwrap().span),
        "accTitle: My title"
    );
    assert_eq!(p.f.acc_descr.as_ref().unwrap().text, "one line");
    let b = parse("flowchart TD\n accDescr {\n  line one\n  line two\n }\n A\n");
    assert!(b.errors().is_empty(), "{:?}", b.diags);
    assert_eq!(b.f.acc_descr.as_ref().unwrap().text, "line one\nline two");
    assert!(b.at(&b.f.acc_descr.as_ref().unwrap().span).ends_with('}'));
}

#[test]
fn comments_and_semicolons_are_trivia() {
    let p = parse("flowchart TD\n%% a comment\nA --> B; %% trailing\nB --> C;D --> E\n");
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    assert_eq!(p.f.edges.len(), 3);
    assert_eq!(p.at(&p.f.edges[0].spans.stmt), "A --> B");
    assert_eq!(p.at(&p.f.edges[2].spans.stmt), "D --> E");
    assert!(p.f.passthrough.is_empty());
}

#[test]
fn cst_has_one_node_per_statement() {
    let p = parse("flowchart TD\nA --> B\nsubgraph S\n C\nend\nclassDef x fill:#fff\n");
    let kinds: Vec<NodeKind> = p.cst.roots.iter().map(|&r| p.cst.node(r).kind).collect();
    assert_eq!(kinds, [nk::HEADER, nk::VERTEX, nk::SUBGRAPH, nk::CLASSDEF]);
    let sg = p.cst.roots[2];
    assert_eq!(p.cst.children(sg).len(), 1);
    assert_eq!(p.cst.node(p.cst.children(sg)[0]).kind, nk::VERTEX);
    assert!(p.cst.node_text(sg).ends_with("end"));
}

#[test]
fn crlf_input_is_lossless() {
    let p = parse("flowchart TD\r\n  A --> B\r\n  subgraph s\r\n    C\r\n  end\r\n");
    assert!(p.errors().is_empty(), "{:?}", p.diags);
    assert_eq!(p.at(&p.f.edges[0].spans.stmt), "A --> B");
}

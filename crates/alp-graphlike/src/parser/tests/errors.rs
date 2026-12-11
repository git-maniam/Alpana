//! Invalid and hostile input: diagnostics with spans, verbatim passthrough, no panics.

use super::*;

fn codes(p: &Parsed) -> Vec<&'static str> {
    p.errors().iter().map(|d| d.code).collect()
}

#[test]
fn unterminated_subgraph_reports_the_header() {
    let p = parse("flowchart TD\n subgraph s [T]\n  A --> B\n");
    let d = p.errors();
    assert_eq!(d.len(), 1, "{:?}", p.diags);
    assert_eq!(d[0].code, "unterminated-subgraph");
    assert_eq!(p.at(&d[0].span), "subgraph s [T]");
    assert!(p.f.subgraph("s").unwrap().spans.end.is_none());
    assert_eq!(p.f.edges.len(), 1);
}

#[test]
fn unmatched_end_is_kept_verbatim() {
    let p = parse("flowchart TD\n A\n end\n B\n");
    assert_eq!(codes(&p), ["unmatched-end"]);
    assert_eq!(p.f.passthrough.len(), 1);
    assert_eq!(p.f.passthrough[0].text, "end");
    assert!(p.f.nodes.contains_key("B"));
}

#[test]
fn unterminated_quote_bracket_and_block() {
    for src in [
        "flowchart TD\n A[\"abc\n B\n",
        "flowchart TD\n A[abc\n B\n",
        "flowchart TD\n A(abc]\n",
        "flowchart TD\n A@{ shape: cyl\n B\n",
        "flowchart TD\n A -->|abc\n",
        "flowchart TD\n A -- abc\n",
        "flowchart TD\n subgraph \"abc\n end\n",
    ] {
        let p = parse(src);
        assert!(!p.errors().is_empty(), "{src:?} should report an error");
        assert!(
            !p.f.passthrough.is_empty()
                || p.errors().iter().any(|d| d.code == "bad-subgraph-header"),
            "{src:?}"
        );
    }
}

#[test]
fn error_statement_spans_the_line_and_parsing_continues() {
    let p = parse("flowchart TD\n A[oops\n B --> C\n");
    let d = p.errors();
    assert_eq!(d.len(), 1, "{:?}", p.diags);
    assert_eq!(p.f.passthrough[0].text, "A[oops");
    assert_eq!(p.f.edges.len(), 1);
    assert_eq!(p.cst.node(p.cst.roots[1]).kind, nk::ERROR);
}

#[test]
fn junk_after_a_statement() {
    let p = parse("flowchart TD\n A --> B C D\n");
    assert_eq!(codes(&p), ["unexpected-text"]);
    assert_eq!(p.f.edges.len(), 1);
    assert_eq!(p.f.passthrough[0].text, "C D");
}

#[test]
fn unknown_statements_and_bad_arguments() {
    for src in [
        "flowchart TD\n --> B\n",
        "flowchart TD\n classDef onlyname\n",
        "flowchart TD\n class A\n",
        "flowchart TD\n style A\n",
        "flowchart TD\n linkStyle x fill:red\n",
        "flowchart TD\n click\n",
        "flowchart TD\n click A href\n",
        "flowchart TD\n direction XX\n",
        "flowchart TD\n accTitle:\n",
        "flowchart TD\n accDescr { never closed\n",
    ] {
        let p = parse(src);
        assert!(!p.errors().is_empty(), "{src:?}");
        assert_eq!(p.f.passthrough.len(), 1, "{src:?}");
    }
}

#[test]
fn missing_header_is_an_error_but_statements_still_parse() {
    let p = parse("A --> B\n");
    assert_eq!(codes(&p), ["missing-header"]);
    assert_eq!(p.f.edges.len(), 1);
}

#[test]
fn nesting_beyond_the_cap_is_reported_not_recursed() {
    let n = 1500;
    let mut src = String::from("flowchart TD\n");
    for i in 0..n {
        src.push_str(&format!("subgraph s{i}\n"));
    }
    src.push_str("A\n");
    for _ in 0..n {
        src.push_str("end\n");
    }
    let p = parse(&src);
    assert_eq!(p.f.subgraphs.len(), 1000);
    assert_eq!(
        p.errors()
            .iter()
            .filter(|d| d.code == "subgraph-too-deep")
            .count(),
        500
    );
    assert!(
        p.errors().iter().all(|d| d.code == "subgraph-too-deep"),
        "{:?}",
        p.errors()
    );
    assert_eq!(p.f.nodes["A"].parent.as_deref(), Some("s999"));
}

#[test]
fn input_over_10_mb_is_rejected() {
    let src = format!("flowchart TD\n{}", "A --> B\n".repeat(1_400_000));
    let pre = parse_preamble(&src);
    let empty = json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &KIND_DEFAULTS,
    );
    let input = ParseInput {
        src: &src,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    let ParseOutcome::Parsed(out) =
        super::super::parse(&crate::dialect::test_dialect::TEST, &input)
    else {
        panic!()
    };
    assert!(out.model.is_none());
    assert_eq!(out.diagnostics[0].code, "input-too-large");
}

#[test]
fn hostile_inputs_finish_quickly_and_stay_lossless() {
    let n = 20_000;
    let cases = [
        "A[\n".repeat(n),
        "A[\"\n".repeat(n),
        "A -- x\n".repeat(n),
        "A -->|\"\n".repeat(n),
        format!("{}\n", "A & ".repeat(n)),
        format!("{}\n", "A --> ".repeat(n)),
        "subgraph \"\n".repeat(n),
        "end\n".repeat(n),
        "click A \"x\n".repeat(n),
        "A@{ shape: x\n".repeat(n),
        format!("A@{}\n", "e".repeat(n)),
        "é".repeat(n),
        "\u{0}\r\r\r;;;".repeat(n),
    ];
    let t = std::time::Instant::now();
    for c in &cases {
        let p = parse(&format!("flowchart TD\n{c}"));
        let _ = p.f.edges.len();
    }
    assert!(t.elapsed().as_secs() < 20, "took {:?}", t.elapsed());
}

//! Parser and serializer tests for Architecture.

use super::model::{Architecture, Icon};
use super::syntax::Port;
use super::KIND;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{Diagnostic, Severity};

fn parse_all(src: &str) -> (Option<Box<dyn DiagramModel>>, Option<Cst>, Vec<Diagnostic>) {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &KIND.defaults(),
    );
    let input = ParseInput {
        src,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    let alp_core::kind::ParseOutcome::Parsed(out) = KIND.parse(&input) else {
        panic!("expected Parsed");
    };
    (out.model, out.cst, out.diagnostics)
}

fn parse_ok(src: &str) -> (Architecture, Cst) {
    let (m, cst, diags) = parse_all(src);
    let errs: Vec<_> = diags.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(errs.is_empty(), "unexpected errors: {errs:?}");
    let m = m.unwrap();
    let a = m.as_any().downcast_ref::<Architecture>().unwrap().clone();
    (a, cst.unwrap())
}

fn codes(src: &str) -> Vec<&'static str> {
    parse_all(src).2.iter().map(|d| d.code).collect()
}

fn ser(m: &Architecture) -> String {
    m.serialize(&SerializeStyle::default())
}

#[test]
fn every_statement_form() {
    let src = "architecture-beta\n    title Shop\n    group cloud(aws:aws-cloud)[AWS Cloud]\n    group vpc[\"VPC [10.0.0.0/16]\"] in cloud\n    service web (aws:arch-amazon-ec2) [Web] in vpc\n    service fn \"λ\"[Fn]\n    service bare\n    junction j1 in vpc\n    web:R --> L:j1\n    j1:B <-[async call]- T:fn\n    web{group}:T -- B:bare\n    align row web j1\n";
    let (m, cst) = parse_ok(src);
    assert_eq!(cst.to_text(), src, "lossless CST");
    assert_eq!(m.meta.len(), 1);
    assert_eq!(m.groups.len(), 2);
    assert_eq!(m.groups[1].title.as_deref(), Some("VPC [10.0.0.0/16]"));
    assert_eq!(m.groups[1].parent.as_deref(), Some("cloud"));
    let web = &m.services[0];
    assert_eq!(web.icon, Some(Icon::Code("aws:arch-amazon-ec2".into())));
    assert_eq!(web.title.as_deref(), Some("Web"));
    assert_eq!(m.services[1].icon, Some(Icon::Text("\"λ\"".into())));
    assert_eq!(m.services[2].icon, None);
    assert_eq!(m.junctions[0].parent.as_deref(), Some("vpc"));
    let e = &m.edges[1];
    assert_eq!((e.lhs.port, e.rhs.port), (Port::B, Port::T));
    assert!(e.lhs.arrow && !e.rhs.arrow);
    assert_eq!(e.title.as_deref(), Some("async call"));
    assert!(m.edges[2].lhs.group);
    assert_eq!(m.aligns[0].members, ["web", "j1"]);
}

#[test]
fn tight_and_spaced_edges() {
    let src = "architecture-beta\n    service a\n    service b\n    a:R--L:b\n    a : L < - [x] - > R : b\n    a:T-->B:b\n";
    let (m, _) = parse_ok(src);
    assert_eq!(m.edges.len(), 3);
    assert_eq!(m.edges[1].title.as_deref(), Some("x"));
    assert!(m.edges[1].lhs.arrow && m.edges[1].rhs.arrow);
}

#[test]
fn canonical_output_round_trips_and_is_idempotent() {
    let src = "architecture-beta\n  accTitle: Shop\n  service web(aws:arch-amazon-ec2)[ Web ] in vpc\n  group vpc(aws:virtual-private-cloud-vpc)['VPC']\n  web:R -[a \"quoted\" label]-> L:db\n  service db(database)[DB] in vpc\n  align column web db\n";
    let (m, _) = parse_ok(src);
    let c1 = ser(&m);
    assert_eq!(
        c1,
        "architecture-beta\n    accTitle: Shop\n    group vpc(aws:virtual-private-cloud-vpc)[VPC]\n    service web(aws:arch-amazon-ec2)[Web] in vpc\n    service db(database)[DB] in vpc\n    web:R -[a \"quoted\" label]-> L:db\n    align column web db\n"
    );
    let (m2, _) = parse_ok(&c1);
    assert_eq!(ser(&m2), c1);
}

#[test]
fn official_examples_parse() {
    for src in [
        "architecture-beta\n    group api(cloud)[API]\n\n    service db(database)[Database] in api\n    service server(server)[Server] in api\n\n    db:L -- R:server\n",
        "architecture-beta\n    service left_disk(disk)[Disk]\n    junction junctionCenter\n    left_disk:R -- L:junctionCenter\n",
        "architecture-beta\n    group api(logos:aws-lambda)[API]\n    service db(logos:aws-aurora)[Database] in api\n",
    ] {
        parse_ok(src);
    }
}

#[test]
fn mermaid_database_errors() {
    let has = |src: &str, code: &str| {
        let c = codes(src);
        assert!(c.contains(&code), "{code} not in {c:?} for:\n{src}");
    };
    has("architecture-beta\n    service a\n    service a\n", "duplicate-id");
    has("architecture-beta\n    group g\n    service g\n", "duplicate-id");
    has("architecture-beta\n    group inner in outer\n    group outer\n", "unknown-parent");
    has("architecture-beta\n    service a in nowhere\n", "unknown-parent");
    has("architecture-beta\n    service a\n    service b in a\n", "bad-parent");
    has("architecture-beta\n    service a\n    a:R -- L:ghost\n", "unknown-id");
    has("architecture-beta\n    group g\n    service a in g\n    a:R -- L:g\n", "edge-to-group");
    has("architecture-beta\n    group g\n    service a in g\n    service b in g\n    a{group}:R -- L:b\n", "group-modifier");
    has("architecture-beta\n    group g\n    service a\n    align row a g\n", "bad-align");
    has("architecture-beta\n    service a\n    service b\n    align row a a b\n", "bad-align");
    has("architecture-beta\n    service in\n", "reserved-id");
    // Settled with mmdc 12.2 (probes): these ids are split by Mermaid's lexer.
    has("architecture-beta\n    service Lambda(server)[L]\n", "id-split");
    has("architecture-beta\n    group Region[R]\n", "id-split");
    has("architecture-beta\n    service titled\n", "id-split");
    // ... and these are fine.
    assert!(codes("architecture-beta\n    service 1db\n    service trueValue\n    service lambda\n    service api-gw\n").is_empty());
    has("architecture-beta\n    service a\n    service b\n    a:X -- L:b\n", "syntax");
    has("architecture-beta\n    service a\n    service b\n    a:R - L:b\n", "syntax");
    has("architecture-beta\n    service a(cloud)[A] extra\n", "syntax");
    has("flowchart\n", "missing-header");
    // A group may be the parent of something declared earlier (groups are registered first).
    assert!(codes("architecture-beta\n    service a in g\n    group g\n").is_empty());
}

#[test]
fn icon_diagnostics_are_not_errors() {
    let (_, _, d) = parse_all(
        "architecture-beta\n    service a(cloud)\n    service b(aws:arch-amazon-ec3)\n    service c(aws:res-users-48-light)\n    service d(mystery)\n    service e(logos:aws-s3)\n",
    );
    let got: Vec<(&str, Severity)> = d.iter().map(|d| (d.code, d.severity)).collect();
    assert_eq!(
        got,
        [
            ("unknown-icon", Severity::Warning),
            ("icon-alias", Severity::Info),
            ("unknown-icon", Severity::Warning),
            ("unregistered-pack", Severity::Info),
        ]
    );
}

#[test]
fn icon_diagnostics_carry_quick_fixes() {
    use alp_mermaid_common::diag::apply_edits;
    let src = "architecture-beta\n    service b(aws:arch-amazon-ec3)[B]\n    service c(aws:res-users-48-light)\n    service d(clud)\n    service e(logos:aws-s3)\n";
    let (_, _, d) = parse_all(src);
    let fixed = |i: usize| {
        let fix = d[i].fixes.first().unwrap_or_else(|| panic!("fix for {}", d[i].message));
        apply_edits(src, &fix.edits).expect("applies")
    };
    assert!(fixed(0).contains("service b(aws:arch-amazon-ec2)[B]"), "typo -> closest");
    assert!(fixed(1).contains("service c(aws:res-users)"), "alias -> preferred");
    assert!(fixed(2).contains("service d(cloud)"), "builtin typo");
    assert!(d[3].fixes.is_empty(), "an unbundled pack has no fix");
    assert_eq!(d[3].code, "unregistered-pack");
}

#[test]
fn comments_metadata_and_blank_lines_are_kept_in_the_cst() {
    let src = "%% leading\narchitecture-beta\n\n    %% a comment\n    accDescr {\n      Multi\n      line\n    }\n    service a(cloud)[A] %% trailing\n    service b\n    a:R -- L:b\r\n";
    let (m, cst) = parse_ok(src);
    assert_eq!(cst.to_text(), src);
    assert_eq!(m.meta.len(), 1);
    assert!(m.meta[0].text.starts_with("accDescr {") && m.meta[0].text.ends_with('}'));
    assert_eq!(m.services.len(), 2);
    assert_eq!(m.edges.len(), 1);
}

#[test]
fn elements_and_layout_keys() {
    let (m, _) = parse_ok(
        "architecture-beta\n    group g[G]\n    service a[A] in g\n    service b\n    junction j\n    a:R -- L:b\n    a:R -- L:b\n    b:B -- T:j\n",
    );
    let els = m.elements();
    let keys: Vec<&str> = els.iter().map(|e| e.layout_key.as_str()).collect();
    assert_eq!(keys, ["g", "a", "b", "j", "a\u{2192}b#0", "a\u{2192}b#1", "b\u{2192}j#0"]);
    assert_eq!(els[1].parent, Some(els[0].id));
    assert!(els[0].is_container);
    assert_eq!(els[4].ends, Some((els[1].id, els[2].id)));
    assert_eq!(els[0].label, "G");
}

#[test]
fn hostile_input_does_not_panic() {
    for src in [
        "architecture-beta\n    service",
        "architecture-beta\n    a:",
        "architecture-beta\n    a:R -[",
        "architecture-beta\n    service x(\n",
        "architecture-beta\n    accDescr {\n never closed",
        "architecture-beta\n    group g[\"unterminated]\n",
        "architecture-beta\n    service é(ü)[ï]\n",
        "architecture-beta\n\u{0}\u{1}--::",
    ] {
        let _ = parse_all(src);
    }
}

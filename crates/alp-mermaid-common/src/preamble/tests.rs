use super::*;
use crate::cst::{CstBuilder, TokKind};
use proptest::prelude::*;
use serde_json::json;

fn apply(src: &str, edits: Option<Vec<TextEdit>>) -> String {
    apply_edits(src, &edits.expect("edit plan")).expect("edits apply")
}

fn codes(p: &Preamble) -> Vec<&'static str> {
    p.diagnostics.iter().map(|d| d.code).collect()
}

const DOC: &str = "---\ntitle: Hello Title\nconfig:\n  # keep me\n  theme: base   # trailing\n  themeVariables:\n    primaryColor: \"#00ff00\"\n  flowchart:\n    curve: linear\n---\nflowchart LR\n    A --> B\n";

// ---- parse_preamble -----------------------------------------------------------------------

#[test]
fn plain_diagram_has_empty_preamble() {
    let p = parse_preamble("flowchart LR\n  A --> B\n");
    assert_eq!(p.body_start, 0);
    assert!(p.frontmatter.is_none() && p.directives.is_empty() && p.diagnostics.is_empty());
    assert_eq!(p.directive_config, json!({}));
}

#[test]
fn parses_frontmatter() {
    let p = parse_preamble(DOC);
    let fm = p.frontmatter.as_ref().unwrap();
    assert_eq!(fm.title.as_deref(), Some("Hello Title"));
    assert_eq!(fm.config["theme"], "base");
    assert_eq!(fm.config["themeVariables"]["primaryColor"], "#00ff00");
    assert_eq!(fm.config["flowchart"]["curve"], "linear");
    assert_eq!(
        &DOC[fm.span.clone()],
        DOC[..DOC.find("---\nflowchart").unwrap() + 3].to_string()
    );
    assert!(
        DOC[fm.yaml_span.clone()].starts_with("title:")
            && DOC[fm.yaml_span.clone()].ends_with("linear\n")
    );
    assert_eq!(&DOC[p.body_start..], "flowchart LR\n    A --> B\n");
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
}

#[test]
fn bom_and_crlf_keep_original_offsets() {
    let src = "\u{feff}---\r\ntitle: T\r\nconfig:\r\n  theme: dark\r\n---\r\n%% note\r\n\r\nflowchart LR\r\n  A-->B\r\n";
    let p = parse_preamble(src);
    let fm = p.frontmatter.as_ref().unwrap();
    assert_eq!(fm.span.start, 3);
    assert_eq!(fm.title.as_deref(), Some("T"));
    assert_eq!(fm.config["theme"], "dark");
    assert_eq!(&src[p.body_start..], "flowchart LR\r\n  A-->B\r\n");
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
}

#[test]
fn fence_tolerates_trailing_blanks_and_requires_exact_dashes() {
    let p = parse_preamble("---  \ntitle: x\n--- \nflowchart\n");
    assert_eq!(p.frontmatter.unwrap().title.as_deref(), Some("x"));
    // `----` is not a fence: unterminated.
    let p = parse_preamble("---\ntitle: x\n----\nflowchart\n");
    assert_eq!(codes(&p), vec!["frontmatter-unterminated"]);
    assert!(p.frontmatter.is_none());
}

#[test]
fn unterminated_and_invalid_frontmatter() {
    let src = "---\ntitle: x\nflowchart LR\n";
    let p = parse_preamble(src);
    assert_eq!(codes(&p), vec!["frontmatter-unterminated"]);
    assert_eq!(p.diagnostics[0].severity, Severity::Error);
    assert_eq!(p.body_start, 0);

    let src = "---\ntitle: [unclosed\nconfig: {\n---\nflowchart LR\n";
    let p = parse_preamble(src);
    assert_eq!(codes(&p), vec!["frontmatter-yaml"]);
    // A warning, not an error: our YAML reader is stricter than Mermaid's (see preamble.rs).
    assert_eq!(p.diagnostics[0].severity, Severity::Warning);
    assert!(p.frontmatter.is_some());
    assert_eq!(&src[p.body_start..], "flowchart LR\n");
    // Text is untouched: no edit helper produces anything.
    assert!(set_frontmatter_value(src, &["title"], json!("y")).is_none());

    let p = parse_preamble("---\n- a\n- b\n---\nflowchart\n");
    assert_eq!(codes(&p), vec!["frontmatter-not-mapping"]);
}

#[test]
fn secure_keys_warn_and_stay() {
    let src = "---\nconfig:\n  theme: dark\n  securityLevel: loose\n  maxTextSize: 99999\n---\nflowchart\n";
    let p = parse_preamble(src);
    let secure: Vec<_> = p
        .diagnostics
        .iter()
        .filter(|d| d.code == "secure-key-ignored")
        .collect();
    assert_eq!(secure.len(), 2);
    for d in &secure {
        assert_eq!(d.severity, Severity::Warning);
        assert!(d.message.contains("ignored by Mermaid"));
    }
    assert_eq!(&src[secure[0].span.clone()], "securityLevel");
    assert_eq!(&src[secure[1].span.clone()], "maxTextSize");
    // The text keeps them and the config still lists them.
    assert_eq!(p.frontmatter.unwrap().config["securityLevel"], "loose");
}

#[test]
fn deprecated_keys_warn_with_fix() {
    let src = "---\nconfig:\n  flowchart:\n    htmlLabels: false\n    curve: basis\n  defaultRenderer: elk\n---\nflowchart\n";
    let p = parse_preamble(src);
    let d = p
        .diagnostics
        .iter()
        .find(|d| d.code == "deprecated-html-labels")
        .unwrap();
    assert_eq!(&src[d.span.clone()], "htmlLabels");
    let fix = &d.fixes[0];
    let out = apply_edits(src, &fix.edits).unwrap();
    assert_eq!(
        out,
        "---\nconfig:\n  flowchart:\n    curve: basis\n  defaultRenderer: elk\n  htmlLabels: false\n---\nflowchart\n"
    );
    let r = p
        .diagnostics
        .iter()
        .find(|d| d.code == "deprecated-default-renderer")
        .unwrap();
    assert_eq!(&src[r.span.clone()], "defaultRenderer");

    // htmlLabels as the only flowchart key: the empty section goes away.
    let src = "---\nconfig:\n  flowchart:\n    htmlLabels: true\n---\nflowchart\n";
    let p = parse_preamble(src);
    let out = apply_edits(src, &p.diagnostics[0].fixes[0].edits).unwrap();
    assert_eq!(out, "---\nconfig:\n  htmlLabels: true\n---\nflowchart\n");
    // Scoped renderer.
    let p =
        parse_preamble("---\nconfig:\n  flowchart:\n    defaultRenderer: elk\n---\nflowchart\n");
    assert_eq!(codes(&p), vec!["deprecated-default-renderer"]);
}

#[test]
fn directives_merge_in_order_later_wins() {
    let src = "%%{init: {'theme': 'dark', \"flowchart\": {\"curve\": \"linear\", \"padding\": 5}}}%%\n%% comment\n%%{ initialize: { flowchart: { curve: 'basis' }, } }%%\n\nflowchart LR\n  A-->B\n";
    let p = parse_preamble(src);
    assert_eq!(p.directives.len(), 2);
    assert_eq!(
        p.directive_config,
        json!({"theme": "dark", "flowchart": {"curve": "basis", "padding": 5}})
    );
    assert_eq!(&src[p.body_start..], "flowchart LR\n  A-->B\n");
    assert_eq!(&src[p.directives[0].span.clone()][..4], "%%{i");
    assert!(src[p.directives[1].span.clone()].ends_with("}%%"));
    assert_eq!(
        codes(&p),
        vec!["directive-deprecated", "directive-deprecated"]
    );
    assert_eq!(
        p.diagnostics[0].fixes[0].title,
        "Convert directives to frontmatter"
    );
}

#[test]
fn multi_line_directive_and_malformed_ones() {
    let src = "%%{\n  init: {\n    \"theme\": \"forest\"\n  }\n}%%\nflowchart\n";
    let p = parse_preamble(src);
    assert_eq!(p.directive_config["theme"], "forest");
    assert_eq!(&src[p.body_start..], "flowchart\n");

    let p = parse_preamble("%%{init: {theme: }}%%\nflowchart\n");
    assert_eq!(codes(&p), vec!["directive-invalid"]);
    assert_eq!(p.diagnostics[0].severity, Severity::Error);
    assert!(p.directives.is_empty());

    let p = parse_preamble("%%{init: [1,2]}%%\nflowchart\n");
    assert_eq!(codes(&p), vec!["directive-invalid"]);

    let p = parse_preamble("%%{init: {theme: 'dark'}\nflowchart\n");
    assert_eq!(codes(&p), vec!["directive-unterminated"]);
    assert_eq!(p.body_start, 0);

    let p = parse_preamble("%%{frobnicate: 1}%%\nflowchart\n");
    assert_eq!(codes(&p), vec!["directive-unknown"]);

    let p = parse_preamble("%%{wrap}%%\nflowchart\n");
    assert_eq!(p.directive_config, json!({"wrap": true}));
}

#[test]
fn directive_secure_keys_are_dropped_from_effective_config() {
    let p = parse_preamble("%%{init: {securityLevel: 'loose', theme: 'dark'}}%%\nflowchart\n");
    assert_eq!(p.directive_config, json!({"theme": "dark"}));
    assert!(codes(&p).contains(&"secure-key-ignored"));
    assert_eq!(p.directives[0].payload["securityLevel"], "loose");
}

#[test]
fn deeply_nested_directive_is_refused_not_overflowed() {
    let src = format!(
        "%%{{init: {}1{}}}%%\nflowchart\n",
        "[".repeat(100_000),
        "]".repeat(100_000)
    );
    let p = parse_preamble(&src);
    assert_eq!(codes(&p), vec!["directive-invalid"]);
}

#[test]
fn deeply_nested_yaml_is_refused_not_overflowed() {
    let src = format!(
        "---\nconfig: {}1{}\n---\nflowchart\n",
        "[".repeat(100_000),
        "]".repeat(100_000)
    );
    let p = parse_preamble(&src);
    assert_eq!(codes(&p), vec!["frontmatter-yaml"]);
    let src = format!("---\nx: {}1\n---\nflowchart\n", "- ".repeat(100_000));
    assert_eq!(codes(&parse_preamble(&src)), vec!["frontmatter-yaml"]);
}

#[test]
fn comments_between_parts_and_statement_after_directive() {
    let src = "---\ntitle: T\n---\n%% c1\n%%{init: {theme: 'dark'}}%%\n   \n%% c2\n%%{init: {look: 'neo'}}%%\nflowchart LR\n";
    let p = parse_preamble(src);
    assert_eq!(p.directives.len(), 2);
    assert_eq!(p.directive_config, json!({"theme": "dark", "look": "neo"}));
    assert_eq!(&src[p.body_start..], "flowchart LR\n");

    let src = "%%{init: {theme: 'dark'}}%% flowchart LR\n";
    let p = parse_preamble(src);
    assert_eq!(&src[p.body_start..], " flowchart LR\n");

    // Only a preamble.
    let p = parse_preamble("%% just a comment\n\n");
    assert_eq!(p.body_start, "%% just a comment\n\n".len());
}

#[test]
fn oversized_input_is_refused() {
    let src = " ".repeat(MAX_INPUT_BYTES + 1);
    let p = parse_preamble(&src);
    assert_eq!(codes(&p), vec!["input-too-large"]);
    assert!(set_frontmatter_value(&src, &["title"], json!("x")).is_none());
}

// ---- accessibility ------------------------------------------------------------------------

#[test]
fn acc_statements_single_and_block() {
    let body = "flowchart LR\n    accTitle: My title \n    accDescr: One line\n    A --> B\n";
    let v = parse_acc_statements(body);
    assert_eq!(v.len(), 2);
    assert_eq!(
        (v[0].kind, v[0].text.as_str()),
        (AccKind::Title, "My title")
    );
    assert_eq!(&body[v[0].span.clone()], "accTitle: My title");
    assert_eq!(
        (v[1].kind, v[1].text.as_str()),
        (AccKind::Descr, "One line")
    );

    let body = "x\naccDescr {\n    Multi-line\n    description\n}\nA --> B\n";
    let v = parse_acc_statements(body);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].text, "Multi-line\ndescription");
    assert_eq!(
        &body[v[0].span.clone()],
        "accDescr {\n    Multi-line\n    description\n}"
    );

    // Not statements: comments, longer identifiers, unterminated blocks.
    assert!(
        parse_acc_statements("%% accTitle: no\naccTitles: x\naccDescr {\nnever closed").is_empty()
    );
}

#[test]
fn preamble_exposes_last_acc_statements_with_absolute_spans() {
    let src = "---\ntitle: t\n---\nflowchart LR\n  accTitle: First\n  accTitle: Second\n  accDescr { d }\n";
    let p = parse_preamble(src);
    let t = p.acc_title.unwrap();
    assert_eq!(t.text, "Second");
    assert_eq!(&src[t.span.clone()], "accTitle: Second");
    assert_eq!(p.acc_descr.unwrap().text, "d");
}

// ---- frontmatter edits --------------------------------------------------------------------

#[test]
fn set_value_in_place_keeps_everything_else() {
    let out = apply(
        DOC,
        set_frontmatter_value(DOC, &["config", "theme"], json!("forest")),
    );
    assert_eq!(
        out,
        DOC.replace("theme: base   # trailing", "theme: forest   # trailing")
    );
    let out = apply(
        DOC,
        set_frontmatter_value(DOC, &["config", "flowchart", "curve"], json!("basis")),
    );
    assert_eq!(out, DOC.replace("curve: linear", "curve: basis"));
    let out = apply(
        DOC,
        set_frontmatter_value(DOC, &["title"], json!("New: Title")),
    );
    assert_eq!(
        out,
        DOC.replace("title: Hello Title", "title: \"New: Title\"")
    );
    // Same value: no change at all.
    assert!(
        set_frontmatter_value(DOC, &["config", "theme"], json!("base"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn quoting_style_is_kept() {
    let src = "---\nconfig:\n  a: 'single'\n  b: \"double\"\n  c: &anc plain\n  d: *anc\n---\nflowchart\n";
    let out = apply(
        src,
        set_frontmatter_value(src, &["config", "a"], json!("it's")),
    );
    assert!(out.contains("a: 'it''s'\n"), "{out}");
    let out = apply(
        src,
        set_frontmatter_value(src, &["config", "b"], json!("x")),
    );
    assert!(out.contains("b: \"x\"\n"));
    let out = apply(
        src,
        set_frontmatter_value(src, &["config", "c"], json!("new")),
    );
    assert!(out.contains("c: &anc new\n"), "{out}");
    let out = apply(src, set_frontmatter_value(src, &["config", "d"], json!(5)));
    assert!(out.contains("d: 5\n"));
    let out = apply(
        src,
        set_frontmatter_value(src, &["config", "a"], json!(true)),
    );
    assert!(out.contains("a: true\n"));
}

#[test]
fn comments_survive_and_new_keys_append_to_parent() {
    let out = apply(
        DOC,
        set_frontmatter_value(DOC, &["config", "look"], json!("neo")),
    );
    assert!(out.contains("    curve: linear\n  look: neo\n---"), "{out}");
    let out = apply(
        DOC,
        set_frontmatter_value(DOC, &["config", "flowchart", "padding"], json!(10)),
    );
    assert!(
        out.contains("    curve: linear\n    padding: 10\n---"),
        "{out}"
    );
    let out = apply(
        DOC,
        set_frontmatter_value(DOC, &["config", "sequence", "mirrorActors"], json!(false)),
    );
    assert!(
        out.contains("  sequence:\n    mirrorActors: false\n---"),
        "{out}"
    );
    assert!(out.contains("# keep me") && out.contains("# trailing"));
    // The result re-parses to the expected value.
    let p = parse_preamble(&out);
    assert_eq!(
        p.frontmatter.unwrap().config["sequence"]["mirrorActors"],
        false
    );
}

#[test]
fn creates_frontmatter_and_config_nesting() {
    let src = "flowchart LR\n  A-->B\n";
    let out = apply(
        src,
        set_config_value(src, &["flowchart", "curve"], json!("linear")),
    );
    assert_eq!(
        out,
        "---\nconfig:\n  flowchart:\n    curve: linear\n---\nflowchart LR\n  A-->B\n"
    );

    let src = "\u{feff}flowchart LR\r\n  A-->B\r\n";
    let out = apply(src, set_config_value(src, &["theme"], json!("dark")));
    assert_eq!(
        out,
        "\u{feff}---\r\nconfig:\r\n  theme: dark\r\n---\r\nflowchart LR\r\n  A-->B\r\n"
    );

    let src = "---\ntitle: T\n---\nflowchart\n";
    let out = apply(src, set_config_value(src, &["theme"], json!("dark")));
    assert_eq!(
        out,
        "---\ntitle: T\nconfig:\n  theme: dark\n---\nflowchart\n"
    );

    let src = "---\n---\nflowchart\n";
    let out = apply(src, set_config_value(src, &["theme"], json!("dark")));
    assert_eq!(out, "---\nconfig:\n  theme: dark\n---\nflowchart\n");

    let src = "---\nconfig:\n---\nflowchart\n";
    let out = apply(src, set_config_value(src, &["theme"], json!("dark")));
    assert_eq!(out, "---\nconfig:\n  theme: dark\n---\nflowchart\n");

    let src = "---\n# only a comment\n---\nflowchart\n";
    let out = apply(src, set_config_value(src, &["look"], json!("neo")));
    assert_eq!(
        out,
        "---\n# only a comment\nconfig:\n  look: neo\n---\nflowchart\n"
    );
}

#[test]
fn values_are_emitted_as_valid_yaml() {
    let src = "flowchart\n";
    let v = json!({"theme": "base", "themeVariables": {"primaryColor": "#00ff00", "n": 1.5}, "list": ["a", 2, true], "e": {}, "s": "true", "ml": "a\nb", "colon": "a: b"});
    let out = apply(src, set_frontmatter_value(src, &["config"], v.clone()));
    let p = parse_preamble(&out);
    assert!(p.diagnostics.is_empty(), "{:?}\n{out}", p.diagnostics);
    assert_eq!(p.frontmatter.unwrap().config, v);
    assert_eq!(&out[p.body_start..], src);
}

#[test]
fn nested_path_through_flow_and_scalar_values() {
    let src = "---\nconfig: { theme: dark, flowchart: { curve: basis } }\n---\nflowchart\n";
    let out = apply(
        src,
        set_config_value(src, &["flowchart", "curve"], json!("linear")),
    );
    let p = parse_preamble(&out);
    assert_eq!(
        p.frontmatter.unwrap().config,
        json!({"theme": "dark", "flowchart": {"curve": "linear"}})
    );

    let src = "---\nconfig:\n  flowchart: {curve: basis}\n  theme: dark\n---\nflowchart\n";
    let out = apply(
        src,
        set_config_value(src, &["flowchart", "padding"], json!(3)),
    );
    assert!(out.contains("  theme: dark\n"));
    let p = parse_preamble(&out);
    assert_eq!(
        p.frontmatter.unwrap().config["flowchart"],
        json!({"curve": "basis", "padding": 3})
    );

    // Scalar replaced by a mapping.
    let src = "---\nconfig: ~\n---\nflowchart\n";
    let out = apply(src, set_config_value(src, &["theme"], json!("dark")));
    assert_eq!(
        parse_preamble(&out).frontmatter.unwrap().config,
        json!({"theme": "dark"})
    );
    // Mapping replaced by a scalar and back.
    let out = apply(
        DOC,
        set_frontmatter_value(DOC, &["config", "flowchart"], json!("none")),
    );
    assert!(out.contains("  flowchart: none\n---"), "{out}");
    let out2 = apply(
        &out,
        set_frontmatter_value(&out, &["config", "flowchart"], json!({"curve": "basis"})),
    );
    assert_eq!(
        parse_preamble(&out2).frontmatter.unwrap().config["flowchart"],
        json!({"curve": "basis"})
    );
}

#[test]
fn object_over_mapping_merges_key_by_key() {
    let out = apply(
        DOC,
        set_frontmatter_value(
            DOC,
            &["config", "flowchart"],
            json!({"curve": "linear", "padding": 4}),
        ),
    );
    assert_eq!(
        out,
        DOC.replace("    curve: linear\n", "    curve: linear\n    padding: 4\n")
    );
    let out = apply(
        DOC,
        set_frontmatter_value(DOC, &["config"], json!({"theme": "base", "look": "neo"})),
    );
    let cfg = parse_preamble(&out).frontmatter.unwrap().config;
    assert_eq!(cfg, json!({"theme": "base", "look": "neo"}));
    assert!(out.contains("theme: base   # trailing\n"));
}

#[test]
fn remove_value_prunes_empty_parents() {
    let out = apply(
        DOC,
        remove_frontmatter_value(DOC, &["config", "flowchart", "curve"]),
    );
    assert_eq!(out, DOC.replace("  flowchart:\n    curve: linear\n", ""));
    let out = apply(DOC, remove_frontmatter_value(DOC, &["config", "theme"]));
    assert!(
        !out.contains("theme: base") && out.contains("# keep me") && out.contains("themeVariables")
    );
    let out = apply(DOC, remove_frontmatter_value(DOC, &["title"]));
    assert!(!out.contains("Hello Title"));
    assert!(remove_frontmatter_value(DOC, &["config", "nope"]).is_none());
    assert!(remove_frontmatter_value("flowchart\n", &["config"]).is_none());
    let flow = "---\nconfig: { a: 1, b: 2 }\n---\nx\n";
    let out = apply(flow, remove_config_value(flow, &["a"]));
    assert_eq!(
        parse_preamble(&out).frontmatter.unwrap().config,
        json!({"b": 2})
    );
}

#[test]
fn crlf_edits_keep_crlf() {
    let src = DOC.replace('\n', "\r\n");
    let out = apply(
        &src,
        set_frontmatter_value(&src, &["config", "look"], json!("neo")),
    );
    assert!(
        out.contains("    curve: linear\r\n  look: neo\r\n---\r\n"),
        "{out:?}"
    );
    assert!(!out.replace("\r\n", "").contains('\n'));
    let out = apply(
        &src,
        set_frontmatter_value(&src, &["config", "theme"], json!("dark")),
    );
    assert_eq!(out, src.replace("theme: base", "theme: dark"));
}

#[test]
fn anchors_and_aliases_and_block_scalars_survive() {
    let src = "---\nbase: &b\n  theme: dark\nconfig:\n  <<: *b\n  themeCSS: |\n    .a { color: red; }\n    .b { }\n  look: classic # note\n---\nflowchart\n";
    let out = apply(
        src,
        set_frontmatter_value(src, &["config", "look"], json!("neo")),
    );
    assert_eq!(out, src.replace("look: classic # note", "look: neo # note"));
    let out = apply(
        src,
        set_frontmatter_value(src, &["config", "themeCSS"], json!(".x{}")),
    );
    assert!(
        out.contains("themeCSS: \".x{}\"\n  look: classic # note"),
        "{out}"
    );
    let out = apply(
        src,
        set_frontmatter_value(src, &["base", "theme"], json!("forest")),
    );
    assert!(out.contains("base: &b\n  theme: forest\nconfig:"), "{out}");
}

#[test]
fn quoted_keys_and_sequences() {
    let src = "---\nconfig:\n  \"theme\": dark\n  list:\n    - a\n    - b\n  after: 1\n---\nx\n";
    let out = apply(src, set_config_value(src, &["theme"], json!("neutral")));
    assert!(out.contains("\"theme\": neutral\n"));
    let out = apply(src, set_config_value(src, &["list"], json!(["z"])));
    assert!(out.contains("list: [z]\n  after: 1\n"), "{out}");
    let out = apply(src, set_config_value(src, &["after"], json!(2)));
    assert!(out.contains("    - b\n  after: 2\n"));
    // Path into a block sequence is not editable.
    assert!(set_config_value(src, &["list", "x"], json!(1)).is_none());
}

// ---- directives -> frontmatter ------------------------------------------------------------

#[test]
fn converts_directives_into_new_frontmatter() {
    let src = "%%{init: {'theme': 'dark', 'flowchart': {'curve': 'linear'}}}%%\n%% keep\nflowchart LR\n  A-->B\n";
    let out = apply(src, convert_directives_to_frontmatter(src));
    assert_eq!(out, "---\nconfig:\n  theme: dark\n  flowchart:\n    curve: linear\n---\n%% keep\nflowchart LR\n  A-->B\n");
    let p = parse_preamble(&out);
    assert!(
        p.directives.is_empty() && p.diagnostics.is_empty(),
        "{:?}",
        p.diagnostics
    );
    assert_eq!(
        p.frontmatter.unwrap().config,
        json!({"theme": "dark", "flowchart": {"curve": "linear"}})
    );
}

#[test]
fn conversion_merges_into_existing_frontmatter_and_frontmatter_wins() {
    let src = "---\ntitle: T\nconfig:\n  # c\n  theme: forest\n---\n%%{init: {theme: 'dark', look: 'neo'}}%%\n%%{init: {look: 'handDrawn', flowchart: {curve: 'basis'}}}%%\nflowchart\n";
    let before = parse_preamble(src);
    let out = apply(src, convert_directives_to_frontmatter(src));
    let after = parse_preamble(&out);
    assert!(after.directives.is_empty());
    assert!(out.contains("  # c\n  theme: forest\n"), "{out}");
    let cfg = after.frontmatter.unwrap().config;
    assert_eq!(
        cfg,
        json!({"theme": "forest", "look": "handDrawn", "flowchart": {"curve": "basis"}})
    );
    // Effective config is unchanged.
    let mut eff = before.directive_config.clone();
    merge(&mut eff, &before.frontmatter.unwrap().config);
    assert_eq!(eff, cfg);
    assert!(out.ends_with("---\nflowchart\n"));
}

#[test]
fn conversion_is_attached_as_quick_fix_and_handles_inline_and_crlf() {
    let src = "\u{feff}%%{init: {theme: 'dark'}}%%\r\nflowchart LR\r\n";
    let p = parse_preamble(src);
    let fix = &p.diagnostics[0].fixes[0];
    let out = apply_edits(src, &fix.edits).unwrap();
    assert_eq!(
        out,
        "\u{feff}---\r\nconfig:\r\n  theme: dark\r\n---\r\nflowchart LR\r\n"
    );
    assert!(convert_directives_to_frontmatter("flowchart\n").is_none());
    // Directive followed by a statement on the same line: only the directive text goes.
    let src = "%%{init: {theme: 'dark'}}%% flowchart LR\n";
    let out = apply(src, convert_directives_to_frontmatter(src));
    assert_eq!(out, "---\nconfig:\n  theme: dark\n---\n flowchart LR\n");
}

// ---- CST integration and robustness -------------------------------------------------------

#[test]
fn zero_edits_and_cst_roundtrip_are_identity() {
    for src in [
        DOC,
        "",
        "\u{feff}",
        "---\r\n",
        "%%{init:{}}%%",
        "a\r\nb\rc\n",
        "é→😀",
    ] {
        assert_eq!(apply_edits(src, &[]).as_deref(), Some(src));
        let mut b = CstBuilder::new(src);
        let p = parse_preamble(src);
        b.token(TokKind::Other, p.body_start.min(src.len()));
        b.token(TokKind::Other, src.len());
        let cst = b.finish();
        assert_eq!(cst.to_text(), src);
    }
}

fn soup() -> impl Strategy<Value = String> {
    let pieces = prop_oneof![
        Just("---\n".to_string()),
        Just("---".to_string()),
        Just("\r\n".to_string()),
        Just("\n".to_string()),
        Just("\u{feff}".to_string()),
        Just("%%{init: {".to_string()),
        Just("}}%%".to_string()),
        Just("%%{".to_string()),
        Just("}%%".to_string()),
        Just("config:".to_string()),
        Just("  theme: dark".to_string()),
        Just("title: x".to_string()),
        Just("- ".to_string()),
        Just("{[".to_string()),
        Just("]}".to_string()),
        Just("\"".to_string()),
        Just("'".to_string()),
        Just("&a ".to_string()),
        Just("*a".to_string()),
        Just("| ".to_string()),
        Just("#".to_string()),
        Just("accTitle: t".to_string()),
        Just("accDescr {".to_string()),
        Just("}".to_string()),
        Just("flowchart LR".to_string()),
        "\\PC{0,8}",
    ];
    proptest::collection::vec(pieces, 0..24).prop_map(|v| v.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn parse_preamble_never_panics_on_arbitrary_strings(s in "\\PC{0,300}") {
        let p = parse_preamble(&s);
        prop_assert!(p.body_start <= s.len() && s.is_char_boundary(p.body_start));
    }

    #[test]
    fn parse_preamble_never_panics_on_byte_soup(s in soup()) {
        let p = parse_preamble(&s);
        prop_assert!(p.body_start <= s.len() && s.is_char_boundary(p.body_start));
        for d in &p.diagnostics {
            prop_assert!(d.span.start <= d.span.end && d.span.end <= s.len());
            prop_assert!(s.is_char_boundary(d.span.start) && s.is_char_boundary(d.span.end));
            for f in &d.fixes {
                prop_assert!(apply_edits(&s, &f.edits).is_some());
            }
        }
        for d in &p.directives {
            prop_assert!(s.is_char_boundary(d.span.start) && s.is_char_boundary(d.span.end));
        }
        if let Some(fm) = &p.frontmatter {
            prop_assert!(fm.span.end <= s.len() && fm.yaml_span.end <= fm.span.end.max(fm.yaml_span.end));
        }
        for a in [&p.acc_title, &p.acc_descr].into_iter().flatten() {
            prop_assert!(s.get(a.span.clone()).is_some());
        }
        prop_assert_eq!(apply_edits(&s, &[]).unwrap(), s.clone());
        // Edit helpers never panic; when they return edits those apply.
        for edits in [
            set_frontmatter_value(&s, &["config", "theme"], json!("x")),
            set_frontmatter_value(&s, &["title"], json!({"a": [1, {"b": "c"}]})),
            remove_frontmatter_value(&s, &["config", "theme"]),
            convert_directives_to_frontmatter(&s),
        ].into_iter().flatten() {
            prop_assert!(apply_edits(&s, &edits).is_some(), "{edits:?}");
        }
    }

    #[test]
    fn set_then_parse_gives_the_value(
        key in "[a-zA-Z][a-zA-Z0-9]{0,8}",
        val in prop_oneof![
            any::<i32>().prop_map(|n| json!(n)),
            any::<bool>().prop_map(|b| json!(b)),
            "\\PC{0,20}".prop_map(|s| json!(s)),
        ],
        base in prop_oneof![
            Just("flowchart LR\n".to_string()),
            Just(DOC.to_string()),
            Just(DOC.replace('\n', "\r\n")),
            Just("---\nconfig:\n  a: 1\n---\nx\n".to_string()),
        ],
    ) {
        let edits = set_config_value(&base, &["sec", &key], val.clone()).expect("editable");
        let out = apply_edits(&base, &edits).unwrap();
        let p = parse_preamble(&out);
        prop_assert!(p.diagnostics.iter().all(|d| d.severity != Severity::Error), "{:?}\n{out}", p.diagnostics);
        prop_assert_eq!(&p.frontmatter.unwrap().config["sec"][&key], &val);
        // The diagram text after the frontmatter is untouched.
        prop_assert!(out.ends_with(&base[parse_preamble(&base).body_start..]));
        // Removing it again restores a document with no such key.
        let rm = remove_config_value(&out, &["sec", &key]).expect("removable");
        let back = apply_edits(&out, &rm).unwrap();
        prop_assert!(parse_preamble(&back).frontmatter.is_none_or(|f| f.config.get("sec").is_none()));
    }

    #[test]
    fn unrelated_lines_stay_byte_identical(val in "[a-z]{1,10}") {
        let edits = set_config_value(DOC, &["themeVariables", "primaryColor"], json!(val)).unwrap();
        let out = apply_edits(DOC, &edits).unwrap();
        let changed: Vec<_> = DOC.lines().zip(out.lines()).filter(|(a, b)| a != b).collect();
        prop_assert_eq!(changed.len(), 1);
        prop_assert_eq!(DOC.lines().count(), out.lines().count());
    }
}

fn json_tree() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        any::<i16>().prop_map(|n| json!(n)),
        any::<bool>().prop_map(|b| json!(b)),
        Just(Value::Null),
        "[a-z #:'\"-]{0,8}".prop_map(|s| json!(s)),
        proptest::collection::vec(any::<i8>(), 0..3).prop_map(|v| json!(v)),
    ];
    leaf.prop_recursive(3, 24, 4, |inner| {
        proptest::collection::btree_map("[a-c]", inner, 0..4)
            .prop_map(|m| Value::Object(m.into_iter().collect()))
    })
}

proptest! {
    /// Model check: after editing, the frontmatter parses to exactly the model with the value set
    /// (or removed), whatever the starting document looked like.
    #[test]
    fn edits_match_a_json_model(
        initial in json_tree(),
        path in proptest::collection::vec("[a-c]", 1..4),
        value in json_tree(),
        remove in any::<bool>(),
    ) {
        let initial = if initial.is_object() { initial } else { json!({"x": initial}) };
        let src = apply(
            "flowchart\n",
            set_frontmatter_value("flowchart\n", &["config"], initial.clone()),
        );
        let p0 = parse_preamble(&src);
        prop_assert!(p0.diagnostics.is_empty(), "{:?}\n{src}", p0.diagnostics);
        let mut model = initial.clone();
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        let full: Vec<&str> = std::iter::once("config").chain(path.iter().copied()).collect();
        if remove {
            let Some(edits) = remove_frontmatter_value(&src, &full) else { return Ok(()) };
            let out = apply_edits(&src, &edits).unwrap();
            // Remove from the model, pruning emptied parents like the editor does.
            let mut parents: Vec<&str> = path.clone();
            let last = parents.pop().unwrap();
            let mut cur = &mut model;
            for k in &parents { cur = cur.get_mut(*k).unwrap(); }
            cur.as_object_mut().unwrap().remove(last);
            let cfg = parse_preamble(&out).frontmatter.unwrap().config;
            // The editor prunes parents that became empty, the model keeps them: compare after
            // normalising both.
            fn prune(v: &mut Value) -> bool {
                if let Value::Object(m) = v {
                    m.retain(|_, c| !prune(c));
                    return m.is_empty();
                }
                false
            }
            let (mut a, mut b) = (cfg, model);
            prune(&mut a);
            prune(&mut b);
            prop_assert_eq!(a, b, "{}\n---\n{}", src, out);
        } else {
            let edits = set_frontmatter_value(&src, &full, value.clone()).expect("editable");
            let out = apply_edits(&src, &edits).unwrap();
            set_path(&mut model, &path, &value);
            let p = parse_preamble(&out);
            prop_assert!(p.diagnostics.iter().all(|d| d.severity != Severity::Error), "{:?}\n{out}", p.diagnostics);
            prop_assert_eq!(p.frontmatter.unwrap().config, model, "{}\n---\n{}", src, out);
        }
    }
}

fn set_path(root: &mut Value, path: &[&str], value: &Value) {
    let mut cur = root;
    for k in path {
        if !cur.is_object() {
            *cur = json!({});
        }
        cur = cur
            .as_object_mut()
            .unwrap()
            .entry((*k).to_string())
            .or_insert(Value::Null);
    }
    *cur = value.clone();
}

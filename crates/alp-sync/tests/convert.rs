//! The type-switch command (ADR-0013): `convert::convert_source` and
//! `DocumentEngine::change_kind` over pairs of real diagram kinds.

use alp_core::{DiagramKind, ModelCommand, PaletteAction, SerializeStyle};
use alp_render::text::ApproxMeasurer;
use alp_sync::convert::{convert_source, header_source, is_valid_as, kind_named, switchable_kinds};
use alp_sync::pipeline::analyze;
use alp_sync::{ApplyOptions, DocumentEngine, EngineSettings};
use alp_testkit::{oracle_available, render_batch};
use kurbo::Point;

fn kind(id: &str) -> &'static dyn DiagramKind {
    kind_named(id).unwrap_or_else(|| panic!("no kind {id}"))
}

/// The converted text parses as the target, and its canonical form parses back to the same
/// canonical form (the conformance round trip).
fn assert_valid(text: &str, target: &dyn DiagramKind) {
    assert!(is_valid_as(text, target.id()), "{}:\n{text}", target.id());
    let style = SerializeStyle::default();
    let canon = analyze(text).model.expect("model").serialize(&style);
    let again = analyze(&canon)
        .model
        .expect("canonical model")
        .serialize(&style);
    assert_eq!(canon, again, "{}: canonical round trip", target.id());
}

/// The first palette item of `kind` that adds an element, as an `AddElement` command.
fn first_add(kind: &dyn DiagramKind) -> ModelCommand {
    let item = kind
        .palette()
        .sections
        .into_iter()
        .flat_map(|s| s.items)
        .find(|i| matches!(i.action, PaletteAction::AddElement { .. }))
        .expect("an element item");
    let PaletteAction::AddElement { kind, props } = item.action else {
        unreachable!()
    };
    ModelCommand::AddElement {
        kind,
        id_hint: None,
        props,
        parent: None,
    }
}

const FLOW: &str = "---\ntitle: Orders\n---\nflowchart LR\n    %% keep me\n    A[Start] --> B{Ok?}\n\n    B -->|yes| C\n";
const CLASS: &str =
    "classDiagram\n    class Animal {\n        +name\n    }\n    Animal <|-- Duck\n";

#[test]
fn flowchart_to_class_keeps_title_and_body_as_comments() {
    let class = kind("class");
    let out = convert_source(FLOW, class).expect("converts");
    assert_eq!(
        out,
        "---\ntitle: Orders\n---\nclassDiagram\n%% flowchart LR\n%%     %% keep me\n%%     A[Start] --> B{Ok?}\n\n%%     B -->|yes| C\n"
    );
    assert_valid(&out, class);
}

#[test]
fn class_to_sequence() {
    let seq = kind("sequence");
    let out = convert_source(CLASS, seq).expect("converts");
    assert!(
        out.starts_with("sequenceDiagram\n%% classDiagram\n"),
        "{out}"
    );
    for line in CLASS.lines() {
        assert!(out.contains(&format!("%% {line}")), "lost {line:?}");
    }
    assert_valid(&out, seq);
}

#[test]
fn blank_and_header_only_documents_switch_to_any_kind_without_comments() {
    for target in switchable_kinds() {
        for body in ["", "flowchart TD\n", "classDiagram\n"] {
            let out = convert_source(body, *target).expect("converts");
            assert_eq!(Some(out.clone()), header_source(*target), "{}", target.id());
            assert_valid(&out, *target);
        }
    }
}

#[test]
fn every_template_converts_to_every_other_kind() {
    let kinds = switchable_kinds();
    for from in kinds {
        for t in from.templates() {
            for to in kinds.iter().filter(|k| k.id() != from.id()) {
                let out = convert_source(t.source, *to)
                    .unwrap_or_else(|| panic!("{} {:?} -> {}", from.id(), t.name, to.id()));
                assert_valid(&out, *to);
            }
        }
    }
}

#[test]
fn a_commented_directive_does_not_stay_live() {
    let body = "%%{init: {\"theme\": \"dark\"}}%%\nflowchart TD\n    A\n";
    let out = convert_source(body, kind("class")).expect("converts");
    assert!(!out.lines().skip(1).any(|l| l.contains("%%{")), "{out}");
}

#[test]
fn switch_and_add_are_one_undo_step() {
    let m = ApproxMeasurer;
    let mut e = DocumentEngine::from_registry(FLOW, EngineSettings::default());
    let class = kind("class");
    let r = e.change_kind(class, Some(7)).expect("switch");
    assert!(r.body_changed);
    assert_eq!(e.kind().map(|k| k.id()), Some(class.id()));
    let opts = ApplyOptions {
        at: Some(Point::new(100.0, 100.0)),
        coalesce: Some(7),
        ..ApplyOptions::default()
    };
    let r = e
        .apply_command_opts(first_add(class), &m, opts)
        .expect("add");
    assert_eq!(r.new_elements.len(), 1);
    assert!(!e.has_errors());
    assert_eq!(e.elements().len(), 1);
    e.undo().expect("undo");
    assert_eq!(
        e.body(),
        FLOW,
        "one undo restores the original byte for byte"
    );
    assert!(!e.can_undo());
    e.redo().expect("redo");
    assert_eq!(e.kind().map(|k| k.id()), Some(class.id()));
    assert_eq!(e.elements().len(), 1);
}

/// What the palette does: switch, then add the first shape of the new kind in the same step.
fn switch_and_add(body: &str, target: &str) -> String {
    let target = kind(target);
    let mut e = DocumentEngine::from_registry(body, EngineSettings::default());
    e.change_kind(target, Some(1)).expect("switch");
    let opts = ApplyOptions {
        coalesce: Some(1),
        ..ApplyOptions::default()
    };
    e.apply_command_opts(first_add(target), &ApproxMeasurer, opts)
        .expect("add");
    e.body().to_owned()
}

/// A header alone is not always a diagram Mermaid renders (an empty `classDiagram` is a parse
/// error), so the oracle checks the document after the shape that caused the switch was added.
#[test]
#[ignore = "oracle"]
fn the_converted_documents_render_in_mmdc() {
    if !oracle_available() {
        eprintln!("SKIP: oracle not installed");
        return;
    }
    let texts = vec![
        switch_and_add(FLOW, "class"),
        switch_and_add(CLASS, "sequence"),
        switch_and_add(CLASS, "flowchart"),
        switch_and_add(FLOW, "er"),
        switch_and_add("", "state"),
    ];
    for (t, r) in texts.iter().zip(render_batch(&texts)) {
        assert!(r.is_ok(), "{t}\n{r:?}");
    }
}

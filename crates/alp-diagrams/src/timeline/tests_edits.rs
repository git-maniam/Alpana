//! Minimal-edit tests: one per planned command, asserting the exact output text.

use super::model::Timeline;
use super::plan::plan;
use super::tests::parse;
use alp_core::model::{ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::apply_edits;

fn cst_of(src: &str) -> Cst {
    let mut b = alp_mermaid_common::cst::CstBuilder::new(src);
    b.token(alp_mermaid_common::cst::TokKind::Other, src.len());
    b.finish()
}

/// Apply `cmd` through the planner; `None` when there is no plan.
fn try_run(src: &str, cmd: ModelCommand) -> Option<String> {
    let (t, d) = parse(src);
    assert!(
        d.iter()
            .all(|d| d.severity != alp_mermaid_common::Severity::Error),
        "{d:?}"
    );
    let edits = plan(&t, &cst_of(src), &cmd)?;
    Some(apply_edits(src, &edits).expect("edits apply"))
}

fn run(src: &str, cmd: ModelCommand) -> String {
    try_run(src, cmd.clone()).unwrap_or_else(|| panic!("no plan for {cmd:?}"))
}

fn s(v: &str) -> PropValue {
    PropValue::Str(v.into())
}

/// The element id of the first section, period or event with this text.
fn id(t: &Timeline, text: &str) -> ElementId {
    use alp_core::model::DiagramModel;
    t.elements()
        .iter()
        .find(|e| e.label == text)
        .unwrap_or_else(|| panic!("no {text}"))
        .id
}

const SRC: &str = "timeline\n    title T\n    section A\n        2002 : LinkedIn\n        2004 : Facebook : Google\n             : Flickr\n        2005 : YouTube\n    section B\n        2010 : Instagram\n";

fn set(src: &str, who: &str, key: &str, v: PropValue) -> String {
    let (t, _) = parse(src);
    run(
        src,
        ModelCommand::SetProperty {
            ids: vec![id(&t, who)],
            key: key.into(),
            value: v,
        },
    )
}

fn add(src: &str, kind: &str, label: &str, parent: Option<&str>, index: i64, loose: bool) -> String {
    let (t, _) = parse(src);
    let mut props = vec![("label".to_owned(), s(label)), ("index".to_owned(), PropValue::Int(index))];
    if loose {
        props.push(("loose".to_owned(), PropValue::Bool(true)));
    }
    run(
        src,
        ModelCommand::AddElement {
            kind: ElementKind::new(kind),
            id_hint: None,
            props,
            parent: parent.map(|p| id(&t, p)),
        },
    )
}

fn remove(src: &str, who: &[&str]) -> String {
    let (t, _) = parse(src);
    run(
        src,
        ModelCommand::RemoveElements {
            ids: who.iter().map(|w| id(&t, w)).collect(),
            keep_children: false,
        },
    )
}

fn reorder(src: &str, who: &str, before: Option<&str>) -> String {
    let (t, _) = parse(src);
    run(
        src,
        ModelCommand::Reorder {
            id: id(&t, who),
            before: before.map(|b| id(&t, b)),
        },
    )
}

fn reparent(src: &str, who: &str, parent: Option<&str>) -> String {
    let (t, _) = parse(src);
    run(
        src,
        ModelCommand::Reparent {
            ids: vec![id(&t, who)],
            parent: parent.map(|p| id(&t, p)),
        },
    )
}

#[test]
fn label_edits_change_one_span() {
    assert_eq!(set(SRC, "2002", "label", s("2003")), SRC.replace("2002 :", "2003 :"));
    assert_eq!(set(SRC, "Google", "label", s("Gmail")), SRC.replace("Google", "Gmail"));
    assert_eq!(set(SRC, "A", "label", s("Early")), SRC.replace("section A", "section Early"));
    assert_eq!(
        set(SRC, "YouTube", "label", s("Video <br> site")),
        SRC.replace("YouTube", "Video <br> site")
    );
}

#[test]
fn refused_texts_have_no_plan_and_leave_the_model_alone() {
    let (t, _) = parse(SRC);
    for (who, v) in [("2002", "a:b"), ("2002", "x # y"), ("2002", "title x"), ("Google", "a: b"), ("A", "a:b")] {
        let cmd = ModelCommand::SetProperty {
            ids: vec![id(&t, who)],
            key: "label".into(),
            value: s(v),
        };
        let mut m = t.clone();
        assert!(alp_core::model::DiagramModel::apply(&mut m, &cmd).is_err(), "{who} {v}");
        assert_eq!(m, t);
    }
}

#[test]
fn events_list_edits_texts_in_place() {
    let out = set(SRC, "2004", "events", s("Facebook\nGoogle+\nFlickr"));
    assert_eq!(out, SRC.replace("Google", "Google+"));
}

#[test]
fn adding_an_event_to_a_period_without_events_stays_on_its_line() {
    let src = "timeline\n    2005\n    2006 : x\n";
    assert_eq!(add(src, "event", "YouTube", Some("2005"), 0, false), "timeline\n    2005 : YouTube\n    2006 : x\n");
}

#[test]
fn adding_an_event_after_the_last_adds_a_continuation_line() {
    let out = add(SRC, "event", "Picasa", Some("2004"), 3, false);
    assert_eq!(
        out,
        SRC.replace("             : Flickr\n", "             : Flickr\n             : Picasa\n")
    );
    let out = add(SRC, "event", "Vine", Some("2005"), 1, false);
    assert_eq!(out, SRC.replace("2005 : YouTube\n", "2005 : YouTube\n            : Vine\n"));
}

#[test]
fn adding_an_event_before_another_inserts_where_it_goes() {
    // Before an event that shares the period line.
    assert_eq!(
        add(SRC, "event", "Orkut", Some("2004"), 1, false),
        SRC.replace("Facebook : Google", "Facebook : Orkut : Google")
    );
    assert_eq!(
        add(SRC, "event", "Orkut", Some("2004"), 0, false),
        SRC.replace("2004 : Facebook", "2004 : Orkut : Facebook")
    );
    // Before an event on its own continuation line.
    assert_eq!(
        add(SRC, "event", "Orkut", Some("2004"), 2, false),
        SRC.replace("             : Flickr\n", "             : Orkut\n             : Flickr\n")
    );
}

#[test]
fn adding_a_period_goes_to_its_slot() {
    assert_eq!(
        add(SRC, "period", "2003", Some("A"), 1, false),
        SRC.replace("        2004 :", "        2003\n        2004 :")
    );
    // The end of a section, after the continuation line of the last period.
    assert_eq!(
        add(SRC, "period", "2006", Some("A"), 3, false),
        SRC.replace("    section B", "        2006\n    section B")
    );
    assert_eq!(
        add(SRC, "period", "2011", Some("B"), 1, false),
        format!("{SRC}        2011\n")
    );
    // An empty section, and a loose period before the first section.
    let src = "timeline\n    section A\n    section B\n        1 : x\n";
    assert_eq!(
        add(src, "period", "0", Some("A"), 0, false),
        "timeline\n    section A\n        0\n    section B\n        1 : x\n"
    );
    assert_eq!(
        add(src, "period", "L", None, 0, true),
        "timeline\n    L\n    section A\n    section B\n        1 : x\n"
    );
}

#[test]
fn adding_a_section_goes_between_sections() {
    assert_eq!(
        add(SRC, "section", "Middle", None, 1, false),
        SRC.replace("    section B", "    section Middle\n    section B")
    );
    assert_eq!(add(SRC, "section", "End", None, 2, false), format!("{SRC}    section End\n"));
    let bare = "timeline\n";
    assert_eq!(add(bare, "section", "S", None, 0, false), "timeline\n    section S\n");
    assert_eq!(add(bare, "period", "P", None, 0, true), "timeline\n    P\n");
}

#[test]
fn removing_events() {
    // The only event on its continuation line: the line goes.
    assert_eq!(remove(SRC, &["Flickr"]), SRC.replace("             : Flickr\n", ""));
    // In the middle and at the end of a line.
    assert_eq!(remove(SRC, &["Facebook"]), SRC.replace("Facebook : Google", "Google"));
    assert_eq!(remove(SRC, &["Google"]), SRC.replace("Facebook : Google", "Facebook"));
    // The only event on a period line: the period stays.
    assert_eq!(remove(SRC, &["LinkedIn"]), SRC.replace("2002 : LinkedIn", "2002"));
}

#[test]
fn removing_periods_and_sections() {
    assert_eq!(remove(SRC, &["2004"]), SRC.replace("        2004 : Facebook : Google\n             : Flickr\n", ""));
    assert_eq!(remove(SRC, &["B"]), SRC.replace("    section B\n        2010 : Instagram\n", ""));
    // A last line without a terminator takes the line break before it.
    assert_eq!(remove("timeline\n    1 : a\n    2 : b", &["2"]), "timeline\n    1 : a");
    // A section and a period inside it.
    assert_eq!(remove(SRC, &["B", "2010"]), SRC.replace("    section B\n        2010 : Instagram\n", ""));
}

#[test]
fn moving_periods() {
    // Within a section.
    assert_eq!(
        reorder(SRC, "2005", Some("2002")),
        "timeline\n    title T\n    section A\n        2005 : YouTube\n        2002 : LinkedIn\n        2004 : Facebook : Google\n             : Flickr\n    section B\n        2010 : Instagram\n"
    );
    // The continuation line goes with the period.
    assert_eq!(
        reorder(SRC, "2004", Some("2002")),
        "timeline\n    title T\n    section A\n        2004 : Facebook : Google\n             : Flickr\n        2002 : LinkedIn\n        2005 : YouTube\n    section B\n        2010 : Instagram\n"
    );
    // To the end of another section.
    assert_eq!(
        reparent(SRC, "2002", Some("B")),
        "timeline\n    title T\n    section A\n        2004 : Facebook : Google\n             : Flickr\n        2005 : YouTube\n    section B\n        2010 : Instagram\n        2002 : LinkedIn\n"
    );
    // In front of a period of another section.
    assert_eq!(
        reorder(SRC, "2005", Some("2010")),
        "timeline\n    title T\n    section A\n        2002 : LinkedIn\n        2004 : Facebook : Google\n             : Flickr\n    section B\n        2005 : YouTube\n        2010 : Instagram\n"
    );
    // To the end of its own section.
    assert_eq!(
        reorder(SRC, "2002", None),
        "timeline\n    title T\n    section A\n        2004 : Facebook : Google\n             : Flickr\n        2005 : YouTube\n        2002 : LinkedIn\n    section B\n        2010 : Instagram\n"
    );
}

#[test]
fn a_period_moves_into_an_empty_section_and_out_to_the_loose_ones() {
    let src = "timeline\n    section A\n        1 : x\n    section B\n";
    assert_eq!(
        reparent(src, "1", Some("B")),
        "timeline\n    section A\n    section B\n        1 : x\n"
    );
    assert_eq!(
        reparent(src, "1", None),
        "timeline\n    1 : x\n    section A\n    section B\n"
    );
}

#[test]
fn moving_sections_takes_their_periods() {
    assert_eq!(
        reorder(SRC, "B", Some("A")),
        "timeline\n    title T\n    section B\n        2010 : Instagram\n    section A\n        2002 : LinkedIn\n        2004 : Facebook : Google\n             : Flickr\n        2005 : YouTube\n"
    );
    assert_eq!(
        reorder(SRC, "A", None),
        "timeline\n    title T\n    section B\n        2010 : Instagram\n    section A\n        2002 : LinkedIn\n        2004 : Facebook : Google\n             : Flickr\n        2005 : YouTube\n"
    );
}

#[test]
fn moving_events() {
    // Within a period, on one line.
    assert_eq!(
        reorder(SRC, "Google", Some("Facebook")),
        SRC.replace("Facebook : Google", "Google : Facebook")
    );
    // Within a period, from a continuation line to the front.
    assert_eq!(
        reorder(SRC, "Flickr", Some("Facebook")),
        "timeline\n    title T\n    section A\n        2002 : LinkedIn\n        2004 : Flickr : Facebook : Google\n        2005 : YouTube\n    section B\n        2010 : Instagram\n"
    );
    // To another period: appended as a continuation line.
    assert_eq!(
        reparent(SRC, "Instagram", Some("2002")),
        "timeline\n    title T\n    section A\n        2002 : LinkedIn\n            : Instagram\n        2004 : Facebook : Google\n             : Flickr\n        2005 : YouTube\n    section B\n        2010\n"
    );
    // To a period without events: onto its line.
    let src = "timeline\n    1 : a\n    2\n";
    assert_eq!(reparent(src, "a", Some("2")), "timeline\n    1\n    2 : a\n");
}

#[test]
fn diagram_properties() {
    let d = |k: &str, v: PropValue| ModelCommand::SetDiagramProperty { key: k.into(), value: v };
    assert_eq!(run(SRC, d("title", s("New"))), SRC.replace("title T", "title New"));
    assert_eq!(run(SRC, d("title", PropValue::None)), SRC.replace("    title T\n", ""));
    assert_eq!(
        run("timeline\n    1 : a\n", d("title", s("T"))),
        "timeline\n    title T\n    1 : a\n"
    );
    assert_eq!(run(SRC, d("direction", s("TD"))), SRC.replacen("timeline\n", "timeline TD\n", 1));
    assert_eq!(
        run("timeline TD\n    1 : a\n", d("direction", s("LR"))),
        "timeline\n    1 : a\n"
    );
    assert_eq!(
        run("timeline LR\n    1 : a\n", d("direction", s("TD"))),
        "timeline TD\n    1 : a\n"
    );
    assert_eq!(
        run("timeline\n    1 : a\n", d("disableMulticolor", PropValue::Bool(true))),
        "---\nconfig:\n  timeline:\n    disableMulticolor: true\n---\ntimeline\n    1 : a\n"
    );
}

#[test]
fn comments_and_blank_lines_survive_edits() {
    let src = "timeline\n    %% keep\n    2002 : a\n\n    # keep too\n    2003 : b\n";
    let out = set(src, "a", "label", s("c"));
    assert_eq!(out, src.replace(": a", ": c"));
    let out = remove(src, &["2003"]);
    assert_eq!(out, "timeline\n    %% keep\n    2002 : a\n\n    # keep too\n");
}

#[test]
fn scattered_periods_cannot_be_cut_but_can_be_renamed() {
    let src = "timeline\n    2002 : x\n    section S\n        : y\n    2003 : z\n";
    // `: y` belongs to 2002 although it sits under the section line.
    assert!(try_run(src, ModelCommand::RemoveElements { ids: vec![id(&parse(src).0, "2002")], keep_children: false }).is_none());
    assert_eq!(set(src, "y", "label", s("w")), src.replace(": y", ": w"));
}

#[test]
fn a_period_with_a_hash_comment_gets_a_continuation_line() {
    let src = "timeline\n    2002 # note\n    2003 : b\n";
    assert_eq!(
        add(src, "event", "a", Some("2002"), 0, false),
        "timeline\n    2002 # note\n        : a\n    2003 : b\n"
    );
}

#[test]
fn crlf_edits_keep_the_line_ends() {
    let src = "timeline\r\n    2002 : a\r\n    2003 : b\r\n";
    let (t, _) = parse(src);
    let out = run(
        src,
        ModelCommand::AddElement {
            kind: ElementKind::new("period"),
            id_hint: None,
            props: vec![("label".into(), s("2004")), ("index".into(), PropValue::Int(2)), ("loose".into(), PropValue::Bool(true))],
            parent: None,
        },
    );
    assert_eq!(out, "timeline\r\n    2002 : a\r\n    2003 : b\r\n    2004\r\n");
    let _ = t;
}

#[test]
fn accessibility_text_is_edited_as_diagram_properties() {
    use alp_core::model::{DiagramModel, SerializeStyle};
    let (mut t, _) = parse("timeline\n    accTitle: Old\n    1 : a\n");
    let d = |k: &str, v: PropValue| ModelCommand::SetDiagramProperty { key: k.into(), value: v };
    assert_eq!(t.diagram_property("accTitle"), Some(s("Old")));
    t.apply(&d("accDescr", s("What it shows"))).unwrap();
    t.apply(&d("accTitle", s("New"))).unwrap();
    let out = t.serialize(&SerializeStyle::default());
    assert!(out.contains("accTitle: New\n") && out.contains("accDescr: What it shows\n"), "{out}");
    let (again, _) = parse(&out);
    assert_eq!(again.diagram_property("accDescr"), Some(s("What it shows")));
}

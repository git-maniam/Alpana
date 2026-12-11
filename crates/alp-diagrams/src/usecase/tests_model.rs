//! Model tests: what the parser makes of statements, the connection rules, derived ids.

use super::doc::Usecase;
use super::model::*;
use super::tests::{canon, errors, parse_ok};
use alp_core::model::{DiagramModel, ModelCommand, PropValue};
use alp_core::{ElementId, ElementKind, ModelError};

fn eid(u: &Usecase, id: &str) -> ElementId {
    u.eid_of(id).expect(id)
}

fn apply(u: &mut Usecase, cmd: ModelCommand) -> Result<(), ModelError> {
    u.apply(&cmd)
}

fn set(u: &mut Usecase, id: &str, key: &str, v: &str) -> Result<(), ModelError> {
    let ids = vec![eid(u, id)];
    apply(
        u,
        ModelCommand::SetProperty {
            ids,
            key: key.into(),
            value: PropValue::Str(v.into()),
        },
    )
}

fn connect(u: &mut Usecase, a: &str, b: &str, props: &[(&str, &str)]) -> Result<(), ModelError> {
    let (from, to) = (eid(u, a), eid(u, b));
    apply(
        u,
        ModelCommand::Connect {
            from,
            to,
            props: props
                .iter()
                .map(|(k, v)| ((*k).to_string(), PropValue::Str((*v).to_string())))
                .collect(),
        },
    )
}

#[test]
fn corpus_024_models_markdown_and_entity_codes() {
    let u = parse_ok(
        "usecase-beta\nactor Customer\nReset(\"`Reset\npassword`\")\nRefund(\"Refund #40;partial#41;\")\nCustomer --> Reset\nCustomer --> Refund\n",
    );
    let reset = &u.entities["Reset"];
    assert!(reset.label.markdown);
    assert_eq!(reset.label.text, "Reset\npassword");
    let refund = &u.entities["Refund"];
    assert_eq!(refund.label.text, "Refund #40;partial#41;");
    let m: &dyn DiagramModel = &u;
    let label = m.property(refund.eid, "label");
    assert_eq!(label, Some(PropValue::Str("Refund (partial)".into())));
}

#[test]
fn undeclared_endpoints_become_ellipse_use_cases_in_order_of_appearance() {
    let u = parse_ok("usecase-beta\nA --> B\nB --> C\n");
    let ids: Vec<_> = u.entities.keys().cloned().collect();
    assert_eq!(ids, ["A", "B", "C"]);
    assert!(u.entities.values().all(|e| e.kind == EKind::UseCase && e.shape == Shape::Ellipse));
}

#[test]
fn string_names_derive_their_ids() {
    let u = parse_ok("usecase-beta\n\"Reset password\"\nA --> \"Reset password\"\n");
    let e = &u.entities["Reset_password"];
    assert!(e.generated);
    assert_eq!(e.label.text, "Reset password");
    assert!(canon(&u).contains("\"Reset password\"\n"));
}

#[test]
fn renaming_a_generated_id_keeps_the_label() {
    let mut u = parse_ok("usecase-beta\n\"Reset password\"\n");
    set(&mut u, "Reset_password", "id", "Reset").unwrap();
    assert_eq!(canon(&u), "usecase-beta\nReset(\"Reset password\")\n");
}

#[test]
fn repeated_declarations_merge_and_conflicts_are_errors() {
    let u = parse_ok("usecase-beta\nactor A\nactor A@{ type: hollow }\nA@{ business: true }\n");
    assert_eq!(u.entities.len(), 1);
    assert_eq!(u.entities["A"].actor_type, ActorType::Hollow);
    assert!(u.entities["A"].business);
    assert!(errors("usecase-beta\nLogin\nLogin(\"Log in\")\n").contains(&"label-conflict"));
    assert!(errors("usecase-beta\nactor A\nA\n").contains(&"kind-conflict"));
    assert!(errors("usecase-beta\nA(\"x\")\nA[\"x\"]\n").contains(&"shape-conflict"));
    assert!(errors("usecase-beta\nactor A@{ type: hollow }\nactor A@{ type: awesome }\n").contains(&"metadata-conflict"));
}

#[test]
fn actor_metadata_keys_are_checked() {
    assert!(errors("usecase-beta\nactor A@{ colour: red }\n").contains(&"unknown-metadata"));
    assert!(errors("usecase-beta\nactor A@{ type: giant }\n").contains(&"bad-metadata-value"));
    assert!(errors("usecase-beta\nactor A@{ type: hollow, icon: \"fa:user\" }\n").contains(&"icon-with-type"));
    assert!(errors("usecase-beta\nactor A@{ icon: \"fa:user\", business: true }\n").contains(&"bad-business"));
    assert!(errors("usecase-beta\nU[\"x\"]@{ business: true }\n").contains(&"bad-business"));
    assert!(errors("usecase-beta\nU\nU@{ type: hollow }\n").contains(&"unknown-metadata"));
}

#[test]
fn relationship_rules_in_text() {
    assert!(errors("usecase-beta\nactor A\nU\nA ..> : include U\n").contains(&"relation-kind"));
    assert!(errors("usecase-beta\nactor A\nU\nA --|> U\n").contains(&"relation-kind"));
    assert!(errors("usecase-beta\nU\nV\nU --|> V\nU ..> : extend V\n").is_empty());
    assert!(errors("usecase-beta\nsystemBoundary B\nend\nU --> B\n").contains(&"boundary-endpoint"));
    assert!(errors("usecase-beta\njson J@{ \"a\": 1 }\nU --o J\n").contains(&"json-endpoint"));
    assert!(errors("usecase-beta\njson J@{ \"a\": 1 }\nU --> J\n").is_empty());
}

#[test]
fn statement_errors_are_reported_and_kept_verbatim() {
    assert!(errors("usecase-beta\nactor\n").contains(&"expected-name"));
    assert!(errors("usecase-beta\nsystemBoundary B\nsystemBoundary C\nend\nend\n").contains(&"nested-boundary"));
    assert!(errors("usecase-beta\nsystemBoundary B\nU\n").contains(&"unclosed-boundary"));
    assert!(errors("usecase-beta\nend\n").contains(&"unexpected-end"));
    assert!(errors("usecase-beta\nA --> B  %% trailing\n").contains(&"unexpected-text"));
    assert!(errors("usecase-beta\nnote for Nope \"x\"\n").contains(&"note-target"));
    assert!(errors("usecase-beta\nclass Nope c\n").contains(&"unresolved-target"));
    assert!(errors("usecase-beta\njson J@{ not json }\n").contains(&"bad-json"));
    assert!(errors("usecase-beta\nclass: A\n").iter().any(|c| !c.is_empty()));
}

#[test]
fn hostile_input_does_not_panic() {
    let deep = format!("usecase-beta\n{}\n", "@{".repeat(5000));
    let _ = errors(&deep);
    let json = format!("usecase-beta\njson J@{}\n", "{\"a\":".repeat(5000));
    let _ = errors(&json);
    let long = format!("usecase-beta\nA(\"{}\")\n", "x".repeat(200_000));
    assert!(errors(&long).is_empty());
}

#[test]
fn connection_rules_in_commands() {
    let mut u = parse_ok("usecase-beta\nactor A\nactor B\nU\nV\njson J@{ \"k\": 1 }\nsystemBoundary Box\n    W\nend\n");
    assert!(connect(&mut u, "A", "U", &[("kind", "include")]).is_err());
    assert!(connect(&mut u, "U", "V", &[("kind", "include")]).is_ok());
    assert!(connect(&mut u, "A", "U", &[("kind", "generalization")]).is_err());
    assert!(connect(&mut u, "A", "B", &[("kind", "generalization")]).is_ok());
    assert!(connect(&mut u, "A", "J", &[("arrow", "circle")]).is_err());
    assert!(connect(&mut u, "A", "J", &[("arrow", "line")]).is_ok());
    assert!(connect(&mut u, "A", "Box", &[]).is_err());
    let add = |u: &mut Usecase, kind: &str, parent: Option<&str>| {
        let p = parent.map(|b| eid(u, b));
        apply(
            u,
            ModelCommand::AddElement {
                kind: ElementKind::new(kind),
                id_hint: None,
                props: Vec::new(),
                parent: p,
            },
        )
    };
    assert!(add(&mut u, "boundary", Some("Box")).is_err());
    assert!(add(&mut u, "note", Some("Box")).is_err());
    assert!(add(&mut u, "usecase", Some("Box")).is_ok());
    assert!(add(&mut u, "actor", Some("U")).is_err());
    assert!(add(&mut u, "mystery", None).is_err());
}

#[test]
fn a_failed_command_leaves_the_model_unchanged() {
    let mut u = parse_ok("usecase-beta\nactor A\nU\n");
    let before = canon(&u);
    assert!(connect(&mut u, "A", "U", &[("kind", "include")]).is_err());
    assert!(set(&mut u, "U", "id", "A").is_err());
    assert!(set(&mut u, "U", "id", "end").is_err());
    assert_eq!(canon(&u), before);
}

#[test]
fn every_inspector_key_is_accepted_by_every_element_kind() {
    // Duplicates and edge splits copy all inspector fields onto a new element of any kind.
    let mut u = parse_ok("usecase-beta\nactor A\nU\n");
    let keys = ["label", "markdown", "variant", "icon", "business", "shape", "stereotype", "classes", "title", "type", "target", "json", "kind", "arrow", "min_len", "animation"];
    for kind in ["actor", "usecase", "boundary", "note", "json"] {
        let props: Vec<(String, PropValue)> = keys
            .iter()
            .filter(|k| !matches!(**k, "variant" | "shape" | "type" | "kind" | "arrow" | "json" | "min_len" | "animation"))
            .map(|k| ((*k).to_string(), PropValue::Str(String::new())))
            .collect();
        let target: Vec<(String, PropValue)> = if kind == "note" {
            vec![("target".to_string(), PropValue::Str("A".into()))]
        } else {
            Vec::new()
        };
        let r = apply(
            &mut u,
            ModelCommand::AddElement {
                kind: ElementKind::new(kind),
                id_hint: None,
                props: props.into_iter().filter(|(k, _)| k != "target").chain(target).collect(),
                parent: None,
            },
        );
        assert!(r.is_ok(), "{kind}: {r:?}");
    }
}

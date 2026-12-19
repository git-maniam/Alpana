//! The AWS catalogue against its schema, the icon packs, the evidence table and the starter.

use alp_tofu::{aws, Catalogue, Resource};
use std::collections::BTreeSet;

const AWS: &str = include_str!("../../../resources/tofu/aws.json");
const SCHEMA: &str = include_str!("../../../resources/tofu/aws.schema.json");

fn names(c: &Catalogue, drawable: bool) -> Vec<&str> {
    c.resources
        .iter()
        .filter(|r| r.drawable() == drawable)
        .map(|r| r.resource_type.as_str())
        .collect()
}

#[test]
fn the_catalogue_is_valid() {
    if let Err(errors) = Catalogue::load(AWS, SCHEMA) {
        panic!("{}", errors.join("\n"));
    }
    assert!(!aws().resources.is_empty());
}

#[test]
fn counts_are_within_d4() {
    let (drawn, companions) = (names(aws(), true), names(aws(), false));
    println!("drawable {}, companions {}", drawn.len(), companions.len());
    // D4 as amended: M-TOFU1 had 30-40 drawable types; breadth batches (2026-12) go beyond it.
    assert!((30..=80).contains(&drawn.len()), "{}", drawn.len());
    assert_eq!(drawn.len() + companions.len(), 92);
}

#[test]
fn every_icon_exists_in_the_packs() {
    let icons = alp_icons::registry();
    for r in &aws().resources {
        for code in &r.icons {
            assert!(
                icons.meta(code).is_some(),
                "{}: no icon {code}",
                r.resource_type
            );
        }
    }
}

/// Every type has an evidence row, and everything that row requires is in the merged catalogue.
#[test]
fn nothing_the_provider_requires_is_left_out() {
    let table = include_str!("../../../docs/opentofu/evidence-aws.md");
    for resource in &aws().resources {
        let name = &resource.resource_type;
        let row = format!("| `{name}` | ");
        let line = table.lines().find_map(|l| l.strip_prefix(&row));
        let cell = line.and_then(|l| l.split('|').next());
        let required = cell.unwrap_or_else(|| panic!("{name}: no evidence row"));
        for required in required.trim().split(", ") {
            if required == "–" || required.contains('.') {
                continue;
            }
            match required.strip_prefix('[') {
                Some(block) => {
                    let block = block.trim_end_matches(']');
                    assert!(
                        resource.blocks.iter().any(|b| b.name == block),
                        "{name} {block}"
                    );
                }
                None => assert!(resource.field(required).is_some(), "{name} {required}"),
            }
        }
    }
}

/// §8.1: containment comes first, so `vpc_id` is written before `cidr_block`.
#[test]
fn field_order_is_the_catalogue_order() {
    let subnet = aws().get("aws_subnet").expect("subnet");
    let order: Vec<&str> = subnet.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(order[..2], ["vpc_id", "cidr_block"]);
}

/// The icons of the built-in three-tier starter stand for one type each, or deliberately none.
#[test]
fn starter_icons_need_no_type_choice() {
    let starter = include_str!("../../../corpus/architecture/x-hld-aws-three-tier.mmd");
    let unmapped = BTreeSet::from(["aws:aws-cloud", "aws:region", "aws:res-users"]);
    let codes: BTreeSet<&str> = starter
        .split(['(', ')'])
        .filter(|s| s.starts_with("aws:"))
        .collect();
    assert!(codes.len() > 10);
    for code in codes {
        let n = aws().types_for_icon(code).count();
        assert_eq!(n, usize::from(!unmapped.contains(code)), "{code}");
    }
}

fn first_type(icon: &str) -> Option<&'static Resource> {
    aws()
        .resources
        .iter()
        .find(|r| r.icons.iter().any(|i| i == icon))
}

/// Whether an argument of `child` can take a parent of type `parent`, directly or through a
/// subnet-group companion (A16, A20).
fn takes(child: &Resource, parent: &str) -> bool {
    let fields = child
        .fields
        .iter()
        .chain(child.blocks.iter().flat_map(|b| &b.fields));
    fields.filter(|f| f.parent).flat_map(|f| &f.refs).any(|r| {
        let target = r.split('.').next().and_then(|t| aws().get(t));
        target.is_some_and(|t| t.resource_type == parent || (!t.drawable() && takes(t, parent)))
    })
}

/// Every resource inside a VPC or subnet group of the starter has an argument for that parent.
#[test]
fn starter_containment_is_expressible() {
    let starter = include_str!("../../../corpus/architecture/x-hld-aws-three-tier.mmd");
    // (id, icon, parent) of each group and service line.
    let nodes: Vec<(&str, &str, Option<&str>)> = starter
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let l = l.strip_prefix("group ").or(l.strip_prefix("service "))?;
            let (id, rest) = l.split_once('(')?;
            let (icon, rest) = rest.split_once(')')?;
            Some((id, icon, rest.rsplit_once(" in ").map(|(_, p)| p)))
        })
        .collect();
    let mut checked = 0;
    for (id, icon, parent) in &nodes {
        let group = parent.and_then(|p| nodes.iter().find(|n| n.0 == p));
        let (Some(child), Some(group)) = (first_type(icon), group.and_then(|g| first_type(g.1)))
        else {
            continue;
        };
        assert!(takes(child, &group.resource_type), "{id}");
        checked += 1;
    }
    assert_eq!(checked, 7);
}

/// Icons shared by several types; the inspector asks which one (`tofu.type_needed`).
#[test]
fn shared_icons_are_the_expected_ones() {
    let shared: BTreeSet<&str> = aws()
        .resources
        .iter()
        .flat_map(|r| &r.icons)
        .filter(|i| aws().types_for_icon(i).count() > 1)
        .map(String::as_str)
        .collect();
    assert_eq!(
        shared,
        BTreeSet::from([
            "aws:arch-amazon-elastic-container-service",
            "aws:arch-aws-identity-and-access-management",
            "aws:res-aws-identity-access-management-role",
        ])
    );
}

#[test]
fn secrets_name_their_write_only_argument() {
    let db = aws().get("aws_db_instance").expect("db");
    let secret = db.field("password").and_then(|f| f.secret.clone());
    assert_eq!(secret.map(|s| s.write_only).as_deref(), Some("password_wo"));
}

#[test]
fn a_wrong_name_reference_or_parent_is_rejected() {
    for (from, to) in [
        (r#""name": "cidr_block""#, r#""name": "cidr""#),
        ("aws_vpc.id", "aws_vpc.nope"),
        (
            r#""ref": ["aws_vpc.id"], "parent": true"#,
            r#""parent": true"#,
        ),
        (r#""version": "6.75.0""#, r#""version": "0.0.0""#),
    ] {
        let broken = AWS.replacen(from, to, 1);
        assert_ne!(broken, AWS, "{from}");
        assert!(Catalogue::load(&broken, SCHEMA).is_err(), "{to}");
    }
}

#[test]
fn the_crate_does_not_depend_on_the_diagram_kinds() {
    let manifest = include_str!("../Cargo.toml");
    assert!(!manifest.lines().any(|l| l.starts_with("alp-diagrams")));
}

#[test]
fn both_security_group_directions_require_a_writable_peer() {
    for direction in ["ingress", "egress"] {
        let ty = format!("aws_vpc_security_group_{direction}_rule");
        let rule = aws().get(&ty).unwrap();
        let [peers] = rule.one_of.as_slice() else {
            panic!("{ty} must have one peer requirement");
        };
        assert_eq!(
            peers.names,
            &[
                "referenced_security_group_id",
                "cidr_ipv4",
                "cidr_ipv6",
                "prefix_list_id"
            ]
        );
        assert!(peers.names.iter().all(|name| rule.field(name).is_some()));
    }
}

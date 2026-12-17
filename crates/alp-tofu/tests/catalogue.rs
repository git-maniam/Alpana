//! The AWS catalogue against its schema, the icon packs, the evidence table and the starter.

use alp_tofu::{aws, Catalogue};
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
    assert!((30..=40).contains(&drawn.len()), "{}", drawn.len());
    assert_eq!(drawn.len() + companions.len(), 52);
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

/// Every provider-required argument and block in the evidence table is in the merged catalogue.
#[test]
fn nothing_the_provider_requires_is_left_out() {
    let table = include_str!("../../../docs/opentofu/evidence-aws.md");
    let mut rows = 0;
    for line in table.lines().filter(|l| l.starts_with("| `aws_")) {
        let mut cells = line.split('|').map(str::trim).skip(1);
        let name = cells.next().expect("type").trim_matches('`');
        let resource = aws().get(name).expect("in the catalogue");
        rows += 1;
        for required in cells.next().expect("required").split(", ") {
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
    assert_eq!(rows, 52);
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

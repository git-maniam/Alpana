//! Resolving a diagram to resources (CR-010, `docs/OPENTOFU.md` §7, cases A1, A18, A22, A23).

use alp_core::{TofuData, TofuKept, TofuResource, TofuValue};
use alp_sync::{DocumentEngine, EngineSettings, SourceChange};
use alp_tofu::{Code, Resolution};

const STARTER: &str = include_str!("../../../corpus/architecture/x-hld-aws-three-tier.mmd");
const ONE_EACH: &str = "architecture-beta\n    service web(aws:arch-amazon-ec2)[Web]\n    service vm(azure:00000)[VM]\n";

fn open(text: &str) -> DocumentEngine {
    DocumentEngine::from_registry(text, EngineSettings::default())
}

fn resolution(e: &DocumentEngine) -> Resolution {
    e.tofu_resolution().expect("an Architecture diagram")
}

fn resource(resource_type: &str, name: &str) -> TofuResource {
    TofuResource {
        resource_type: resource_type.to_owned(),
        name: name.to_owned(),
        ..TofuResource::default()
    }
}

fn codes(r: &Resolution) -> Vec<(&str, Option<&str>)> {
    r.problems
        .iter()
        .map(|p| (p.code.as_str(), p.key.as_deref()))
        .collect()
}

fn names(r: &Resolution) -> Vec<(&str, &str, &str)> {
    r.resources
        .iter()
        .map(|m| (m.key.as_str(), m.resource_type.as_str(), m.name.as_str()))
        .collect()
}

#[test]
fn a22_the_starter_has_exactly_the_implicit_resources_and_stays_clean() {
    let e = open(STARTER);
    let r = resolution(&e);
    assert_eq!(r.cloud.as_deref(), Some("aws"));
    assert!(r.available);
    assert!(r.resources.iter().all(|m| m.implicit));
    let types: Vec<&str> = r
        .resources
        .iter()
        .map(|m| m.resource_type.as_str())
        .collect();
    assert_eq!(
        types,
        [
            "aws_route53_zone",
            "aws_cloudfront_distribution",
            "aws_wafv2_web_acl",
            "aws_s3_bucket",
            "aws_vpc",
            "aws_subnet",
            "aws_subnet",
            "aws_lb",
            "aws_nat_gateway",
            "aws_instance",
            "aws_elasticache_replication_group",
            "aws_rds_cluster",
        ]
    );
    let unmapped: Vec<&str> = r
        .problems
        .iter()
        .filter(|p| p.code == Code::Unmapped)
        .filter_map(|p| p.key.as_deref())
        .collect();
    assert_eq!(unmapped, ["users", "cloud", "region", "note1"]);
    assert!(r
        .problems
        .iter()
        .all(|p| matches!(p.code, Code::Unmapped | Code::UnmappedEdge)));
    assert!(r.relatable.contains(&"alb\u{2192}app#0".to_owned()));
    assert!(!r
        .relatable
        .iter()
        .any(|k| k.starts_with("users") || k.ends_with("note1#0")));
    assert_eq!(e.save_text(), STARTER, "viewing changes nothing");
    assert!(e.tofu().is_none());
}

#[test]
fn a1_a_generic_diagram_has_no_cloud_and_later_icons_never_flip_it() {
    let generic = open("architecture-beta\n    service a(cloud)[A]\n");
    assert_eq!(resolution(&generic).cloud, None);
    assert!(!resolution(&generic).available);

    let aws = "architecture-beta\n    service web(aws:arch-amazon-ec2)[Web]\n";
    let mut e = open(aws);
    assert_eq!(resolution(&e).cloud.as_deref(), Some("aws"));
    let more = format!(
        "{aws}    service a(azure:1)[A]\n    service b(azure:2)[B]\n    service c(azure:3)[C]\n"
    );
    e.replace_source(more, SourceChange::Paste);
    let r = resolution(&e);
    assert_eq!(r.cloud.as_deref(), Some("aws"));
    assert_eq!(r.resources.len(), 1, "Azure nodes stay diagram-only");
}

#[test]
fn a23_the_first_write_stores_the_cloud_and_it_survives_reopening() {
    let mut e = open(ONE_EACH);
    assert_eq!(resolution(&e).cloud.as_deref(), Some("aws"), "tie order");
    let mut data = TofuData::default();
    data.resources
        .insert("web".to_owned(), resource("aws_instance", "web"));
    e.set_tofu(data);
    let more = format!("{ONE_EACH}    service b(azure:2)[B]\n    service c(azure:3)[C]\n");
    e.replace_source(more, SourceChange::Paste);
    let again = open(&e.save_text());
    assert_eq!(resolution(&again).cloud.as_deref(), Some("aws"));

    let mut again = again;
    again.set_preset(Some("azure"));
    let r = resolution(&again);
    assert_eq!(codes(&r), [("tofu.conflict", None)]);
    assert!(!r.available && r.resources.is_empty());
    assert!(again.tofu().is_some(), "nothing is deleted");
}

#[test]
fn a18_a_stored_type_that_does_not_fit_the_icon_generates_nothing() {
    let mut e = open("architecture-beta\n    service db(aws:arch-amazon-aurora)[DB]\n");
    let mut data = TofuData::default();
    data.resources
        .insert("db".to_owned(), resource("aws_rds_cluster", "db"));
    e.set_tofu(data);
    let saved = e.save_text();
    let changed = saved.replace(
        "aws:arch-amazon-aurora",
        "aws:arch-amazon-simple-storage-service",
    );
    let r = resolution(&open(&changed));
    assert_eq!(codes(&r), [("tofu.type_mismatch", Some("db"))]);
    assert!(r.resources.is_empty());
}

#[test]
fn shared_icons_ask_for_a_type_and_names_never_collide() {
    let mut e = open(
        "architecture-beta\n    service ecs(aws:arch-amazon-elastic-container-service)[ECS]\n    service a-1(aws:arch-amazon-ec2)[A]\n    service a_1(aws:arch-amazon-ec2)[B]\n    service 2b(aws:arch-amazon-ec2)[C]\n",
    );
    let mut data = TofuData::default();
    data.kept.push(TofuKept {
        address: Some("aws_instance.a_1".to_owned()),
        ..TofuKept::default()
    });
    data.strict = true;
    e.set_tofu(data);
    let r = resolution(&e);
    assert_eq!(codes(&r), [("tofu.type_needed", Some("ecs"))]);
    assert_eq!(
        names(&r),
        [
            ("a-1", "aws_instance", "a-1"),
            ("a_1", "aws_instance", "a_1_2"),
            ("2b", "aws_instance", "_2b"),
        ]
    );

    let mut data = TofuData::default();
    let mut ecs = resource("aws_ecs_service", "ecs");
    ecs.args.insert(
        "name".to_owned(),
        TofuValue::String {
            value: "api".to_owned(),
        },
    );
    data.resources.insert("ecs".to_owned(), ecs);
    e.set_tofu(data);
    let r = resolution(&e);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert!(!r.resources[0].implicit);
}

#[test]
fn gcp_cloud_run_resolves_with_the_embedded_catalogue() {
    let r = resolution(&open(
        "architecture-beta\n    service a(gcp:cloud-run)[A]\n",
    ));
    assert_eq!(r.cloud.as_deref(), Some("gcp"));
    assert!(r.available);
    assert_eq!(r.resources[0].resource_type, "google_cloud_run_v2_service");
    assert!(alp_sync::catalogue_for("unknown").is_none());
}

#[test]
fn a_diagram_that_lost_its_vendor_icons_forgets_the_cloud() {
    let plain = "architecture-beta\n    service a(cloud)[A]\n";
    let mut e = open(plain);
    e.replace_source(
        format!("{plain}    service b(azure:1)[B]\n"),
        SourceChange::Paste,
    );
    assert_eq!(resolution(&e).cloud.as_deref(), Some("azure"));
    e.undo();
    e.replace_source(
        format!("{plain}    service c(aws:arch-amazon-ec2)[C]\n"),
        SourceChange::Paste,
    );
    assert_eq!(resolution(&e).cloud.as_deref(), Some("aws"));
}

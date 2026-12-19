//! Generated OpenTofu (CR-010, `docs/OPENTOFU.md` §8).

use alp_core::{TofuBlock, TofuData, TofuResource, TofuValue, TofuVariable};
use alp_sync::{DocumentEngine, EngineSettings};
use alp_tofu::Generated;
use std::io::Write;
use std::process::{Command, Stdio};

const STARTER: &str = include_str!("../../../corpus/architecture/x-hld-aws-three-tier.mmd");
/// §8.1: a subnet inside a VPC.
const NETWORK: &str = "architecture-beta\n    group main(aws:virtual-private-cloud-vpc)[Main]\n    group app(aws:private-subnet)[App] in main\n";

fn open(text: &str) -> DocumentEngine {
    DocumentEngine::from_registry(text, EngineSettings::default())
}

fn string(v: &str) -> TofuValue {
    TofuValue::String {
        value: v.to_owned(),
    }
}

fn resource(resource_type: &str, name: &str, args: &[(&str, TofuValue)]) -> TofuResource {
    let mut r = TofuResource {
        resource_type: resource_type.to_owned(),
        name: name.to_owned(),
        ..TofuResource::default()
    };
    for (k, v) in args {
        r.args.insert((*k).to_owned(), v.clone());
    }
    r
}

fn network() -> TofuData {
    let mut d = TofuData::default();
    d.provider.insert("region".to_owned(), string("us-east-1"));
    d.resources.insert(
        "main".to_owned(),
        resource("aws_vpc", "main", &[("cidr_block", string("10.0.0.0/16"))]),
    );
    d.resources.insert(
        "app".to_owned(),
        resource(
            "aws_subnet",
            "app",
            &[("cidr_block", string("10.0.1.0/24"))],
        ),
    );
    d
}

fn generate(text: &str, data: Option<TofuData>) -> Generated {
    let mut e = open(text);
    if let Some(d) = data {
        e.set_tofu(d);
    }
    e.tofu_generate().expect("generated")
}

/// `tofu fmt` leaves the text as it is, when `tofu` is installed.
fn assert_formatted(files: &[String]) {
    for text in files.iter().filter(|t| !t.is_empty()) {
        let child = Command::new("tofu")
            .args(["fmt", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn();
        let Ok(mut child) = child else {
            assert!(
                std::env::var_os("ALPANA_REQUIRE_TOFU").is_none(),
                "tofu is required and not installed"
            );
            eprintln!("SKIP: tofu not installed");
            return;
        };
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(text.as_bytes())
            .expect("write");
        let out = child.wait_with_output().expect("run tofu");
        assert!(out.status.success(), "tofu rejects:\n{text}");
        assert_eq!(&String::from_utf8_lossy(&out.stdout), text);
    }
}

#[test]
fn the_spec_fixture_is_byte_exact() {
    let g = generate(NETWORK, Some(network()));
    let [versions, providers, variables, main, outputs] = &g.files;
    assert_eq!(
        versions,
        "terraform {\n  required_version = \"~> 1.13.0\"\n\n  required_providers {\n    aws = {\n      source  = \"hashicorp/aws\"\n      version = \"~> 6.75\"\n    }\n  }\n}\n"
    );
    assert_eq!(
        providers,
        "provider \"aws\" {\n  region = \"us-east-1\"\n}\n"
    );
    assert_eq!(
        main,
        "resource \"aws_vpc\" \"main\" {\n  cidr_block = \"10.0.0.0/16\"\n}\n\nresource \"aws_subnet\" \"app\" {\n  vpc_id     = aws_vpc.main.id\n  cidr_block = \"10.0.1.0/24\"\n}\n"
    );
    assert!(variables.is_empty() && outputs.is_empty());
    assert_formatted(&g.files);
    assert_eq!(generate(NETWORK, Some(network())), g, "deterministic");
}

#[test]
fn the_starter_generates_valid_code_with_todos_and_subnet_groups() {
    let g = generate(STARTER, None);
    let main = &g.files[3];
    assert!(g.files[1].contains("# TODO: region"));
    for want in [
        "resource \"aws_subnet\" \"priv\" {\n  vpc_id = aws_vpc.vpc.id\n}",
        "resource \"aws_db_subnet_group\" \"db_subnet_group\" {\n  # TODO: subnet_ids (2 needed)\n  subnet_ids = [aws_subnet.priv.id]\n}",
        "db_subnet_group_name = aws_db_subnet_group.db_subnet_group.name",
        "subnet_group_name = aws_elasticache_subnet_group.cache_subnet_group.name",
        "subnets = [aws_subnet.pub.id]",
        "subnet_id = aws_subnet.priv.id",
        "# TODO: engine",
    ] {
        assert!(main.contains(want), "{want}\n{main}");
    }
    // A declaration comes after what it refers to.
    let at = |s: &str| main.find(s).expect(s);
    assert!(at("\"aws_vpc\" \"vpc\"") < at("\"aws_subnet\" \"priv\""));
    assert!(at("\"aws_db_subnet_group\"") < at("\"aws_rds_cluster\""));
    let app = g
        .summary
        .iter()
        .find(|s| s.address == "aws_instance.app")
        .expect("app");
    assert_eq!(app.to_fill, ["ami", "instance_type"]);
    assert!(app.missing.is_empty());
    assert_formatted(&g.files);
}

#[test]
fn stored_text_cannot_break_out_of_its_string_or_name() {
    let mut d = network();
    d.resources.insert(
        "main".to_owned(),
        resource(
            "aws_vpc",
            "x\" {}\nresource \"evil",
            &[(
                "cidr_block",
                string("${var.a} %{ if x } $${y} \u{202e} é \"q\""),
            )],
        ),
    );
    d.variables.insert(
        "pw".to_owned(),
        TofuVariable {
            variable_type: "string }".to_owned(),
            sensitive: true,
            ephemeral: true,
            description: "secret".to_owned(),
            ..TofuVariable::default()
        },
    );
    let g = generate(NETWORK, Some(d));
    let main = &g.files[3];
    assert!(
        main.contains(r#""$${var.a} %%{ if x } $$${y} \u202E é \"q\"""#),
        "{main}"
    );
    assert_eq!(main.matches("\nresource ").count() + 1, 2, "{main}");
    assert_eq!(
        g.files[2],
        "variable \"pw\" {\n  type        = string\n  description = \"secret\"\n  sensitive   = true\n  ephemeral   = true\n}\n"
    );
    assert_formatted(&g.files);
}

/// A tampered layout block must not get commands or meta-arguments into the generated code.
#[test]
fn only_catalogue_arguments_and_blocks_are_written() {
    let mut d = network();
    let vpc = d.resources.get_mut("main").expect("vpc");
    for name in ["count", "for_each", "depends_on", "provider", "bad key = 1"] {
        vpc.args.insert(name.to_owned(), string("zz"));
    }
    for block_type in ["provisioner", "connection", "lifecycle"] {
        let mut b = TofuBlock {
            block_type: block_type.to_owned(),
            labels: vec!["local-exec".to_owned()],
            ..TofuBlock::default()
        };
        b.args.insert("command".to_owned(), string("zz"));
        vpc.blocks.push(b);
    }
    d.provider.insert("endpoints".to_owned(), string("zz"));
    let g = generate(NETWORK, Some(d));
    let all = g.files.concat();
    for never in [
        "zz",
        "local-exec",
        "provisioner",
        "lifecycle",
        "count",
        "endpoints",
    ] {
        assert!(!all.contains(never), "{never}\n{all}");
    }
    let vpc = g
        .summary
        .iter()
        .find(|s| s.address == "aws_vpc.main")
        .expect("vpc");
    assert_eq!(
        vpc.ignored,
        [
            "count",
            "for_each",
            "depends_on",
            "provider",
            "\"bad key = 1\"",
            "provisioner",
            "connection",
            "lifecycle"
        ]
    );
    assert_eq!(g.provider_ignored, ["endpoints"]);
}

/// An either/or rule inside a block (App Runner's source): one choice is fine, none or both is a TODO.
#[test]
fn a_rule_inside_a_block_flags_none_and_both() {
    let doc = "architecture-beta\n    service app(aws:arch-aws-app-runner)[App]\n";
    let block = |name: &str| TofuBlock {
        block_type: name.to_owned(),
        ..TofuBlock::default()
    };
    let run = |blocks: Vec<TofuBlock>| {
        let mut data = TofuData::default();
        let mut app = resource(
            "aws_apprunner_service",
            "app",
            &[("service_name", string("web"))],
        );
        let mut source = block("source_configuration");
        source.blocks = blocks;
        app.blocks = vec![source];
        data.resources.insert("app".to_owned(), app);
        generate(doc, Some(data)).files.join("\n")
    };
    let one = run(vec![block("image_repository")]);
    assert!(
        !one.contains("image_repository or code_repository"),
        "{one}"
    );
    let none = run(vec![]);
    assert!(
        none.contains("TODO: source_configuration: image_repository or code_repository"),
        "{none}"
    );
    let both = run(vec![block("image_repository"), block("code_repository")]);
    assert!(
        both.contains(
            "TODO: only one of source_configuration: image_repository or code_repository"
        ),
        "{both}"
    );
}

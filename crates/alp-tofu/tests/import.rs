//! Reading OpenTofu back (`docs/OPENTOFU.md` §9, A3, A4, A14, A19, A24).

use alp_tofu::import::{import, ImportError};

/// The fixture of §9.2, word for word.
const MIXED: &str = r#"resource "aws_subnet" "app" {
  vpc_id     = aws_vpc.main.id
  cidr_block = "10.0.1.0/24"
}

# Keep this comment with the resource.
resource "aws_instance" "workers" {
  for_each = var.workers
  user_data = <<-END
    } // this is data
  END
}

resource "aws_vpc" "main" {
  cidr_block = "10.0.0.0/16"
}

module "audit" {
  source = "./audit"
}
"#;

#[test]
fn mixed_input_draws_what_it_can_and_keeps_the_rest_exactly() {
    for text in [MIXED.to_owned(), MIXED.replace('\n', "\r\n")] {
        let plan = import(&text, "aws").unwrap();
        let drawn: Vec<_> = plan.nodes.iter().filter(|n| !n.module).collect();
        assert_eq!(drawn.len(), 2, "{plan:?}");
        assert_eq!(plan.nodes.iter().filter(|n| n.module).count(), 1);
        assert_eq!(plan.kept.len(), 1);
        assert_eq!(plan.kept[0].0, "aws_instance.workers");
        assert_eq!(plan.kept[0].1, "it uses `for_each`");
        assert!(plan.links.is_empty());
        assert_eq!(drawn[0].address, "aws_vpc.main");
        assert_eq!(drawn[1].parent.as_deref(), Some("aws_vpc.main"));
        let kept: Vec<_> = plan.data.kept.iter().map(|k| k.text.as_str()).collect();
        let start = text.find("# Keep").unwrap();
        let end = text.find("resource \"aws_vpc\"").unwrap();
        assert_eq!(kept[0].trim_end(), text[start..end].trim_end());
        assert!(kept[1].starts_with("module"));
    }
}

#[test]
fn duplicates_block_and_equal_names_of_two_types_do_not() {
    let two = "resource \"aws_vpc\" \"a\" {}\nresource \"aws_s3_bucket\" \"a\" {}\n";
    assert_eq!(import(two, "aws").unwrap().nodes.len(), 2);
    let same = "resource \"aws_vpc\" \"a\" {}\nresource \"aws_vpc\" \"a\" {}\n";
    assert!(matches!(
        import(same, "aws"),
        Err(ImportError::Duplicate { line: 2, .. })
    ));
    assert!(matches!(
        import("resource {", "aws"),
        Err(ImportError::Parse(_))
    ));
}

#[test]
fn literal_secrets_become_variables_and_running_code_is_flagged() {
    let plan = import(
        "resource \"aws_db_instance\" \"db\" {\n  instance_class = \"db.t3.micro\"\n  password = \"hunter2\"\n}\n",
        "aws",
    )
    .unwrap();
    assert_eq!(plan.replaced_secrets, ["aws_db_instance.db.password"]);
    assert!(!format!("{:?}", plan.data).contains("hunter2"));
    assert!(plan.data.variables.contains_key("db_password"));

    let plan = import(
        "resource \"aws_instance\" \"a\" {\n  provisioner \"local-exec\" {\n    command = <<-E\n      import diagrams\n    E\n  }\n}\n",
        "aws",
    )
    .unwrap();
    assert!(plan.nodes.is_empty());
    assert_eq!(plan.unsafe_kept, ["aws_instance.a"]);
}

#[test]
fn only_an_explicit_depends_on_becomes_a_connection() {
    let plan = import(
        "resource \"aws_vpc\" \"v\" {\n  depends_on = [aws_s3_bucket.b]\n}\nresource \"aws_s3_bucket\" \"b\" {}\n",
        "aws",
    )
    .unwrap();
    assert_eq!(plan.links.len(), 1);
    assert_eq!(plan.links[0].relation, "dependency");
    assert!(plan.kept.is_empty(), "{:?}", plan.kept);
}

fn golden(name: &str) -> String {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/opentofu/goldens")
        .join(name);
    ["versions", "providers", "variables", "main", "outputs"]
        .iter()
        .map(|s| std::fs::read_to_string(dir.join(format!("{s}.tofu"))).unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_three_examples_are_read_back_completely() {
    for (name, cloud, links) in [("s1", "aws", 3), ("s2", "azure", 1), ("s3", "gcp", 1)] {
        let text = golden(name);
        let plan = import(&text, cloud).unwrap();
        assert!(plan.kept.is_empty(), "{name}: {:?}", plan.kept);
        assert_eq!(plan.links.len(), links, "{name}: {:?}", plan.links);
        assert!(plan.replaced_secrets.is_empty());
    }
}

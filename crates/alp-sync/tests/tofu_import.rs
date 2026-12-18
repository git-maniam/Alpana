//! Redrawing from OpenTofu text (`docs/OPENTOFU.md` §12; A9, A10, A14, round trip).

use alp_render::text::ApproxMeasurer;
use alp_sync::tofu_import::{apply, review, ApplyError};
use alp_sync::{DocumentEngine, EngineSettings};

fn empty(cloud: &str) -> DocumentEngine {
    let mut engine =
        DocumentEngine::from_registry("architecture-beta\n", EngineSettings::default());
    engine.set_preset(Some(cloud));
    engine
}

fn redraw(engine: &mut DocumentEngine, text: &str) {
    let reviewed = review(engine, text).unwrap();
    apply(engine, &reviewed, &ApproxMeasurer).unwrap();
}

fn files(engine: &DocumentEngine) -> [String; 5] {
    engine.tofu_generate().expect("generation").files
}

fn golden(name: &str) -> [String; 5] {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/opentofu/goldens")
        .join(name);
    ["versions", "providers", "variables", "main", "outputs"]
        .map(|s| std::fs::read_to_string(dir.join(format!("{s}.tofu"))).unwrap())
}

#[test]
fn the_examples_survive_a_round_trip_byte_for_byte() {
    for (name, cloud) in [("s1", "aws"), ("s2", "azure"), ("s3", "gcp")] {
        let expected = golden(name);
        let mut engine = empty(cloud);
        let before = engine.save_text();
        redraw(&mut engine, &expected.join("\n"));
        let got = files(&engine);
        for (i, text) in got.iter().enumerate() {
            assert_eq!(
                text,
                &expected[i],
                "{name} file {i}\n{}",
                engine.save_text()
            );
        }
        let saved = engine.save_text();
        let reopened = DocumentEngine::from_registry(&saved, EngineSettings::default());
        assert_eq!(files(&reopened), got, "{name} reopened");

        // A second redraw of the same text changes nothing and adds no undo step.
        let revision = engine.revision();
        redraw(&mut engine, &expected.join("\n"));
        assert_eq!(engine.save_text(), saved, "{name} redrawn");
        assert_eq!(engine.revision(), revision, "{name} revision");

        engine.undo().expect("one step");
        assert_eq!(engine.save_text(), before, "{name} undone");
        assert!(!engine.can_undo() || engine.sidecar().tofu.is_none());
    }
}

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
fn mixed_input_exports_the_same_bytes_again() {
    for text in [MIXED.to_owned(), MIXED.replace('\n', "\r\n")] {
        let mut engine = empty("aws");
        redraw(&mut engine, &text);
        let first = files(&engine);
        let start = text.find("# Keep").unwrap();
        let end = text.find("resource \"aws_vpc\"").unwrap();
        let worker = first[3].find(text[start..end].trim_end()).expect("worker");
        let module = first[3].find("module \"audit\"").expect("module");
        assert!(worker < module, "{}", first[3]);
        assert_eq!(first[3].matches("module \"audit\"").count(), 1);

        let all = first.join("\n");
        let mut again = empty("aws");
        redraw(&mut again, &all);
        assert_eq!(files(&again), first);
        redraw(&mut engine, &all);
        assert_eq!(files(&engine), first);
    }
}

#[test]
fn a_stale_review_is_refused_and_a_fresh_one_keeps_positions() {
    let mut engine = empty("aws");
    let text = "resource \"aws_vpc\" \"main\" {\n  cidr_block = \"10.0.0.0/16\"\n}\n";
    redraw(&mut engine, text);
    let changed = text.replace("10.0.0.0/16", "10.1.0.0/16");
    let stale = review(&engine, &changed).unwrap();
    // The user drags the group on the canvas while the review is open.
    let id = engine.elements()[0].id;
    let to = kurbo::Rect::new(400.0, 300.0, 700.0, 500.0);
    engine.apply_layout(vec![(id, to)], None);
    let saved = engine.save_text();
    assert_eq!(
        apply(&mut engine, &stale, &ApproxMeasurer),
        Err(ApplyError::Stale)
    );
    assert_eq!(engine.save_text(), saved);
    let geometry = engine.sidecar().positions.clone();
    assert!(!geometry.is_empty());
    redraw(&mut engine, &changed);
    assert_eq!(engine.sidecar().positions, geometry);
    assert!(files(&engine)[3].contains("10.1.0.0/16"));
}

#[test]
fn imported_names_keep_their_spelling_behind_safe_ids() {
    let text = "resource \"aws_lb\" \"LB\" {}\nresource \"aws_s3_bucket\" \"Logs\" {}\nresource \"aws_vpc\" \"my-vpc\" {}\nresource \"aws_subnet\" \"in\" {}\n";
    let mut engine = empty("aws");
    redraw(&mut engine, text);
    assert!(!engine.has_errors(), "{}", engine.save_text());
    let main = files(&engine)[3].clone();
    for address in ["\"LB\"", "\"Logs\"", "\"my-vpc\"", "\"in\""] {
        assert!(main.contains(address), "{main}");
    }
}

#[test]
fn removals_are_listed_and_diagram_only_items_stay() {
    let mut engine = DocumentEngine::from_registry(
        "architecture-beta\n    service note(server)[Note]\n",
        EngineSettings::default(),
    );
    engine.set_preset(Some("aws"));
    let two = "resource \"aws_vpc\" \"a\" {}\nresource \"aws_s3_bucket\" \"b\" {}\n";
    redraw(&mut engine, two);
    let reviewed = review(&engine, "resource \"aws_vpc\" \"a\" {}\n").unwrap();
    assert_eq!(reviewed.removals, ["aws_s3_bucket.b"]);
    apply(&mut engine, &reviewed, &ApproxMeasurer).unwrap();
    let saved = engine.save_text();
    assert!(saved.contains("service note"), "{saved}");
    assert!(!files(&engine)[3].contains("aws_s3_bucket"));
}

#[test]
fn azure_resources_with_expressions_draw_without_losing_their_hcl() {
    let text = r#"# A resource containing a name expression and an unmodelled argument.
resource "azurerm_virtual_network" "student_network" {
  name                = "vnet-${var.project_name}"
  address_space       = ["10.0.0.0/16"]
  location            = azurerm_resource_group.main.location
  resource_group_name = azurerm_resource_group.main.name
  tags                = local.tags
}

resource "azurerm_storage_account" "assignments" {
  name                     = "st${var.project_name}"
  resource_group_name      = azurerm_resource_group.main.name
  location                 = azurerm_resource_group.main.location
  account_tier             = "Standard"
  account_replication_type = "GRS"
}
"#;
    let mut engine = empty("azure");
    let before_python = alp_sync::python::for_document(&engine);
    let reviewed = review(&engine, text).unwrap();
    assert_eq!(reviewed.additions.len(), 2, "{reviewed:?}");
    apply(&mut engine, &reviewed, &ApproxMeasurer).unwrap();
    let source = engine.body();
    assert!(source.contains("student_network"), "{source}");
    assert!(source.contains("assignments"), "{source}");
    assert_ne!(alp_sync::python::for_document(&engine), before_python);
    let generated = files(&engine)[3].clone();
    assert!(
        generated.contains("tags                = local.tags"),
        "{generated}"
    );
    for name in ["student_network", "assignments"] {
        assert_eq!(
            generated.matches(&format!("\"{name}\"")).count(),
            1,
            "{generated}"
        );
    }
    let saved = engine.save_text();
    let mut reopened = DocumentEngine::from_registry(&saved, EngineSettings::default());
    assert_eq!(files(&reopened)[3], generated);
    assert!(reopened.body().contains("student_network"));
    let all = files(&reopened).join("\n");
    redraw(&mut reopened, &all);
    assert_eq!(files(&reopened)[3], generated);
    assert_eq!(
        reopened
            .elements()
            .iter()
            .filter(|e| e.label == "vnet-… (10.0.0.0/16)")
            .count(),
        1
    );
}

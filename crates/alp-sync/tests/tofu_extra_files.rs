//! Files added beside the five: a `.tfvars` file names resources from variable values, is kept
//! with the diagram, and survives save and reopen. Nothing is evaluated.

use alp_core::tofu::TofuFile;
use alp_core::TofuSidecar;
use alp_render::text::ApproxMeasurer;
use alp_sync::tofu_import::{apply, review_with};
use alp_sync::{DocumentEngine, EngineSettings};

const SOURCE: &str = r#"
variable "prefix" {
  type = string
}

resource "azurerm_resource_group" "main" {
  name     = "rg-${var.prefix}"
  location = "westeurope"
}
"#;

fn empty() -> DocumentEngine {
    let mut engine =
        DocumentEngine::from_registry("architecture-beta\n", EngineSettings::default());
    engine.set_preset(Some("azure"));
    engine
}

fn tfvars(text: &str) -> TofuFile {
    TofuFile {
        name: "terraform.tfvars".into(),
        text: text.into(),
    }
}

fn stored(engine: &DocumentEngine) -> Vec<TofuFile> {
    match engine.tofu() {
        Some(TofuSidecar::V1(d)) => d.files.clone(),
        _ => Vec::new(),
    }
}

#[test]
fn a_tfvars_file_names_the_drawn_resources_and_is_kept() {
    let mut plain = empty();
    let r = review_with(&plain, SOURCE, &[]).unwrap();
    apply(&mut plain, &r, &ApproxMeasurer).unwrap();
    assert!(plain.body().contains("rg-…"), "{}", plain.body());

    let mut engine = empty();
    let files = [tfvars("prefix = \"demo\"\n")];
    let r = review_with(&engine, SOURCE, &files).unwrap();
    apply(&mut engine, &r, &ApproxMeasurer).unwrap();
    assert!(engine.body().contains("rg-demo"), "{}", engine.body());
    assert_eq!(stored(&engine), files);

    // Saved with the diagram and read back.
    let saved = engine.save_text();
    let reopened = DocumentEngine::from_registry(&saved, EngineSettings::default());
    assert_eq!(stored(&reopened), files);

    // Removing the file is a change of its own, and undo brings it back.
    let r = review_with(&engine, SOURCE, &[]).unwrap();
    apply(&mut engine, &r, &ApproxMeasurer).unwrap();
    assert!(stored(&engine).is_empty());
    engine.undo().unwrap();
    assert_eq!(stored(&engine), files);
}

#[test]
fn a_json_tfvars_file_and_a_later_file_override_defaults() {
    let mut engine = empty();
    let files = [
        TofuFile {
            name: "a.tfvars.json".into(),
            text: "{\"prefix\": \"one\"}".into(),
        },
        TofuFile {
            name: "b.tfvars".into(),
            text: "prefix = \"two\"".into(),
        },
    ];
    let r = review_with(&engine, SOURCE, &files).unwrap();
    apply(&mut engine, &r, &ApproxMeasurer).unwrap();
    assert!(engine.body().contains("rg-two"), "{}", engine.body());
}

#[test]
fn only_plain_names_with_a_known_extension_are_files() {
    for good in [
        "terraform.tfvars",
        "prod.auto.tfvars",
        "x.tofu",
        "a-b_c.tf",
        "v.tfvars.json",
    ] {
        assert!(TofuFile::valid_name(good), "{good}");
    }
    for bad in [
        "",
        ".tfvars",
        "a/b.tf",
        "..tf",
        "a b.tf",
        "x.txt",
        "x",
        ".hidden.tf",
        "a..b.tf",
    ] {
        assert!(!TofuFile::valid_name(bad), "{bad}");
    }
}

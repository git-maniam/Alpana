//! The Google library system (locals, for_each, secrets, IAM members) redrawn on an empty
//! Google canvas.

use alp_core::tofu::TofuFile;
use alp_render::text::ApproxMeasurer;
use alp_sync::tofu_import::{apply, review_with};
use alp_sync::{DocumentEngine, EngineSettings};

fn read(f: &str) -> String {
    let d = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../alp-tofu/tests/fixtures/gcp_library/"
    );
    std::fs::read_to_string(format!("{d}{f}")).unwrap()
}

#[test]
fn the_library_system_redraws_nested_and_connected() {
    let text = ["versions", "providers", "variables", "main", "outputs"]
        .iter()
        .map(|f| read(&format!("{f}.tofu")))
        .collect::<Vec<_>>()
        .join("\n\n");
    let files = [TofuFile {
        name: "terraform.tfvars".into(),
        text: read("terraform.tfvars"),
    }];
    let mut engine =
        DocumentEngine::from_registry("architecture-beta\n", EngineSettings::default());
    engine.set_preset(Some("gcp"));
    let reviewed = review_with(&engine, &text, &files).unwrap();
    apply(&mut engine, &reviewed, &ApproxMeasurer).unwrap();
    let body = engine.body();
    for want in [
        "[gradlib-prod-vpc]",
        "[gradlib-prod-subnet (10.20.0.0/24)] in library_vpc",
        "[gradlib-prod-web] in library_subnet",
        "[gradlib-prod-pg-…] in library_vpc",
        "[gradlib-prod-db-password]",
        "-[storage.objectAdmin]->",
        "-[secretmanager.secretAccessor]->",
    ] {
        assert!(body.contains(want), "{want}\n{body}");
    }
    // Every declaration is still written once.
    let main = &engine.tofu_generate().unwrap().files[3];
    assert_eq!(
        main.matches("\"google_cloud_run_v2_service\" \"library_web\"")
            .count(),
        1
    );
    if let Ok(path) = std::env::var("ALPANA_DUMP") {
        std::fs::write(path, engine.save_text()).unwrap();
    }
}

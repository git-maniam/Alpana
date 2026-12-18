//! The Azure student portal (five files, expressions everywhere) redrawn on an empty Azure
//! canvas: nested containers, labelled references, and every declaration written exactly once.

use alp_render::text::ApproxMeasurer;
use alp_sync::tofu_import::{apply, review};
use alp_sync::{DocumentEngine, EngineSettings};

fn text() -> String {
    let d = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../alp-tofu/tests/fixtures/azure_portal/"
    );
    ["versions", "providers", "variables", "main", "outputs"]
        .iter()
        .map(|f| std::fs::read_to_string(format!("{d}{f}.tofu")).unwrap())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn empty() -> DocumentEngine {
    let mut engine =
        DocumentEngine::from_registry("architecture-beta\n", EngineSettings::default());
    engine.set_preset(Some("azure"));
    engine
}

#[test]
fn the_portal_redraws_as_a_nested_labelled_diagram() {
    let mut engine = empty();
    let reviewed = review(&engine, &text()).unwrap();
    apply(&mut engine, &reviewed, &ApproxMeasurer).unwrap();
    let body = engine.body();
    println!("{body}");
    for label in [
        "rg-schoolportal-prod",
        "vnet-schoolportal-prod (10.0.0.0/16)",
        "snet-app (10.0.1.0/24)",
        "snet-db (10.0.2.0/24)",
        "Key Vault Secrets User",
        "Storage Blob Data Contributor",
    ] {
        assert!(body.contains(label), "{label}\n{body}");
    }
    // Containment, not a row of icons.
    assert!(body.matches(" in ").count() >= 10, "{body}");

    // Every declaration is written once, as given.
    let files = engine.tofu_generate().unwrap().files;
    let main = &files[3];
    for address in [
        "\"azurerm_resource_group\" \"main\"",
        "\"azurerm_linux_web_app\" \"portal\"",
        "\"azurerm_role_assignment\" \"app_kv_secrets_user\"",
        "\"azurerm_subnet\" \"app\"",
    ] {
        assert_eq!(main.matches(address).count(), 1, "{address}\n{main}");
    }
    assert!(main.contains("name     = \"rg-${local.prefix}\""), "{main}");

    // Save, reopen, and a second redraw of the same text changes nothing.
    let saved = engine.save_text();
    if let Ok(path) = std::env::var("ALPANA_DUMP") {
        std::fs::write(path, &saved).unwrap();
    }
    let mut reopened = DocumentEngine::from_registry(&saved, EngineSettings::default());
    assert_eq!(reopened.tofu_generate().unwrap().files, files);
    let revision = reopened.revision();
    let again = review(&reopened, &files.join("\n")).unwrap();
    apply(&mut reopened, &again, &ApproxMeasurer).unwrap();
    assert_eq!(reopened.save_text(), saved);
    assert_eq!(reopened.revision(), revision);

    engine.undo().unwrap();
    assert!(!engine.body().contains("rg-schoolportal-prod"));
}

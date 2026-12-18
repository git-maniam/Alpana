//! The Azure student portal fixture. `versions.tofu` is a stand-in: the file supplied with the
//! report duplicated `providers.tofu`, which OpenTofu (and the importer) rejects.

use alp_tofu::import::{import, ImportError};
use alp_tofu::relations::REFERENCE;

fn all() -> String {
    let d = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/azure_portal/");
    ["versions", "providers", "variables", "main", "outputs"]
        .iter()
        .map(|f| std::fs::read_to_string(format!("{d}{f}.tofu")).unwrap())
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[test]
fn every_known_resource_is_nested_and_labelled() {
    let i = import(&all(), "azure").unwrap();
    let parent = |a: &str| {
        i.nodes
            .iter()
            .find(|n| n.address == a)
            .unwrap_or_else(|| panic!("{a}"))
            .parent
            .clone()
    };
    assert_eq!(parent("azurerm_resource_group.main"), None);
    assert_eq!(
        parent("azurerm_virtual_network.main").as_deref(),
        Some("azurerm_resource_group.main")
    );
    assert_eq!(
        parent("azurerm_subnet.app").as_deref(),
        Some("azurerm_virtual_network.main")
    );
    assert_eq!(
        parent("azurerm_linux_web_app.portal").as_deref(),
        Some("azurerm_subnet.app")
    );
    assert_eq!(
        parent("azurerm_postgresql_flexible_server.main").as_deref(),
        Some("azurerm_subnet.db")
    );
    assert_eq!(
        parent("azurerm_storage_container.assignments").as_deref(),
        Some("azurerm_resource_group.main")
    );
    // Parents come first, and no two nodes read the same.
    let mut seen = std::collections::BTreeSet::new();
    for n in &i.nodes {
        if let Some(p) = &n.parent {
            assert!(seen.contains(p), "{} before {p}", n.address);
        }
        seen.insert(n.address.clone());
    }
    let labels: std::collections::BTreeSet<_> = i.nodes.iter().map(|n| &n.label).collect();
    assert_eq!(labels.len(), i.nodes.len());
    assert!(labels.contains(&"snet-app (10.0.1.0/24)".to_owned()));
    let role = i
        .links
        .iter()
        .find(|l| l.target == "azurerm_key_vault.main" && l.relation == REFERENCE)
        .unwrap();
    assert_eq!(role.source, "azurerm_linux_web_app.portal");
    // Nothing the kept text owns is drawn twice.
    assert!(i
        .data
        .resources
        .keys()
        .all(|a| a == "azurerm_storage_container.assignments"));
}

#[test]
fn a_provider_declared_twice_is_refused() {
    let d = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/azure_portal/providers.tofu"
    );
    let p = std::fs::read_to_string(d).unwrap();
    assert!(matches!(
        import(&format!("{p}\n\n{p}"), "azure"),
        Err(ImportError::Duplicate { .. })
    ));
}

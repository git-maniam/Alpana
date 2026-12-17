use alp_sync::{DocumentEngine, EngineSettings};

#[test]
fn nested_cloud_containers_generate_parent_references() {
    for (source, expected) in [
        ("architecture-beta\n group rg(azure:10007-icon-service-resource-groups)[RG]\n group net(azure:10061-icon-service-virtual-networks)[Network] in rg\n group sub(azure:02742-icon-service-subnet)[Subnet] in net\n", vec!["azurerm_resource_group.rg.name", "azurerm_virtual_network.net.name"]),
        ("architecture-beta\n group net(gcp:virtual-private-cloud)[Network]\n group sub(gcp:cloud-network)[Subnet] in net\n service vm(gcp:compute-engine)[VM] in sub\n", vec!["google_compute_network.net.id", "google_compute_subnetwork.sub.id"]),
    ] {
        let engine = DocumentEngine::from_registry(source, EngineSettings::default());
        let generated = engine.tofu_generate().expect("cloud generation");
        for reference in expected { assert!(generated.files[3].contains(reference), "missing {reference}\n{}", generated.files[3]); }
    }
}

#[test]
fn gcp_subnet_is_a_group_in_the_common_palette() {
    use alp_core::schema::PaletteAction;
    let palette = alp_sync::convert::kind_named("architecture")
        .unwrap()
        .palette();
    let item = palette
        .sections
        .iter()
        .find(|s| s.title.contains("Google Cloud") && s.title.contains("Common"))
        .and_then(|s| s.items.iter().find(|i| i.id == "group:gcp:cloud-network"))
        .expect("GCP subnet group");
    assert!(matches!(&item.action, PaletteAction::AddElement { kind, .. } if kind.0 == "group"));
}

#[test]
fn ordinary_cloud_network_services_do_not_become_subnets() {
    let engine = DocumentEngine::from_registry(
        "architecture-beta\n service n(gcp:cloud-network)[Network]\n",
        EngineSettings::default(),
    );
    let resolution = engine.tofu_resolution().unwrap();
    assert!(resolution.available && resolution.resources.is_empty());
}

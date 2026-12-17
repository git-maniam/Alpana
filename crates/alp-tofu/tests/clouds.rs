use alp_tofu::Catalogue;

#[test]
fn cloud_catalogues_match_pinned_schemas() {
    for (catalogue, schema) in [
        (
            include_str!("../../../resources/tofu/azure.json"),
            include_str!("../../../resources/tofu/azure.schema.json"),
        ),
        (
            include_str!("../../../resources/tofu/gcp.json"),
            include_str!("../../../resources/tofu/gcp.schema.json"),
        ),
    ] {
        let catalogue = Catalogue::load(catalogue, schema)
            .unwrap_or_else(|errors| panic!("{}", errors.join("\n")));
        for resource in &catalogue.resources {
            for icon in &resource.icons {
                assert!(
                    alp_icons::registry().meta(icon).is_some(),
                    "{}: missing {icon}",
                    resource.resource_type
                );
            }
        }
    }
}

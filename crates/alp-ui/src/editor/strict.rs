//! The palette under "Strictly align with OpenTofu" (`docs/OPENTOFU.md` §5): only items that
//! become resources.

use alp_core::{Palette, PaletteAction, PaletteItem, PropValue};

fn mappable(item: &PaletteItem, catalogue: &alp_sync::Catalogue) -> bool {
    let PaletteAction::AddElement { kind, props } = &item.action else {
        return true;
    };
    let icon = props.iter().find_map(|(k, v)| match v {
        PropValue::Str(s) if k.as_str() == "icon" => Some(s.as_str()),
        _ => None,
    });
    // Connections and junctions carry no icon and stay.
    icon.map_or(kind.0 != "service" && kind.0 != "group", |icon| {
        catalogue
            .types_for_icon(icon)
            .any(|t| kind.0 == "group" || t.resource_type != "google_compute_subnetwork")
    })
}

pub(crate) fn filter(palette: &mut Palette, catalogue: &alp_sync::Catalogue) {
    for section in &mut palette.sections {
        section.items.retain(|i| mappable(i, catalogue));
    }
    palette.sections.retain(|s| !s.items.is_empty());
}

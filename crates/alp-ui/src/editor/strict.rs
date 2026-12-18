//! The palette under "Strictly align with OpenTofu" (`docs/OPENTOFU.md` §5): only items that
//! become resources.

use alp_core::{Palette, PaletteAction, PaletteItem, PaletteSection, PropValue};

/// The id prefix of a palette item that draws a connector with this relation already set.
pub(crate) const PREFIX: &str = "tofu-relation:";

/// The relation a connector item sets, if the item is one.
pub(crate) fn relation_of(item: &str) -> Option<&str> {
    item.strip_prefix(PREFIX)
}

/// One Infrastructure Connectors item.
pub(crate) fn relation_item(relation: &str) -> PaletteItem {
    PaletteItem {
        id: format!("{PREFIX}{relation}"),
        name: alp_i18n::tr(&format!("inspector-tofu-relation-{relation}")),
        aliases: Vec::new(),
        syntax_hint: String::new(),
        icon_shape: String::new(),
        action: PaletteAction::EdgeStyle { props: Vec::new() },
    }
}

/// The relations a connection can carry on this cloud.
fn relations(cloud: &str) -> &'static [&'static str] {
    match cloud {
        "aws" => &[
            "dependency",
            "network",
            "target",
            "event",
            "encryption",
            "iam",
        ],
        _ => &["dependency", "iam"],
    }
}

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
    palette.sections.push(PaletteSection {
        title: alp_i18n::tr("palette-infrastructure-connectors"),
        items: relations(&catalogue.cloud)
            .iter()
            .map(|r| relation_item(r))
            .collect(),
    });
}

impl super::Editor {
    /// The elements Strict leaves out of OpenTofu: none unless Strict is on.
    pub(crate) fn strict_marked(&mut self) -> Vec<alp_core::ElementId> {
        let revision = self.engine.revision();
        if let Some((rev, marks)) = &self.strict_marks {
            if *rev == revision {
                return marks.clone();
            }
        }
        let on = matches!(self.engine.tofu(), Some(alp_core::tofu::TofuSidecar::V1(d)) if d.strict);
        let marks: Vec<_> = self
            .engine
            .tofu_resolution()
            .filter(|r| on && r.available)
            .map(|r| {
                r.excluded
                    .iter()
                    .filter_map(|(key, _)| {
                        self.engine.elements().iter().find(|e| &e.layout_key == key)
                    })
                    .map(|e| e.id)
                    .collect()
            })
            .unwrap_or_default();
        self.strict_marks = Some((revision, marks.clone()));
        marks
    }

    /// A badge on each element that Strict leaves out, so they can be seen on the canvas.
    pub(crate) fn paint_strict_marks(
        view: &alp_canvas::CanvasView,
        marked: Vec<alp_core::ElementId>,
        ui: &mut egui::Ui,
        theme: &crate::theme::Theme,
        canvas: egui::Rect,
        src: &dyn alp_canvas::CanvasSource,
    ) {
        if marked.is_empty() {
            return;
        }
        let painter = ui.painter_at(canvas);
        for id in marked {
            let Some(element) = src.elements().iter().find(|e| e.id == id) else {
                continue;
            };
            // A node gets its badge at the top right corner, a connection at its middle.
            let world = match src.route(id).and_then(super::actions::route_midpoint) {
                Some(mid) => mid,
                None => kurbo::Point::new(element.rect.x1, element.rect.y0),
            };
            let (x, y) = view.camera.world_to_screen(world);
            let centre = canvas.min + egui::vec2(x, y);
            if !canvas.contains(centre) {
                continue;
            }
            painter.circle_filled(centre, 8.0, theme.warning());
            painter.text(
                centre,
                egui::Align2::CENTER_CENTER,
                "!",
                egui::FontId::proportional(11.0),
                theme.text_primary(),
            );
            let hit = egui::Rect::from_center_size(centre, egui::vec2(16.0, 16.0));
            ui.interact(
                hit,
                ui.next_auto_id().with(("strict-mark", id)),
                egui::Sense::hover(),
            )
            .on_hover_text(alp_i18n::tr("canvas-tofu-excluded"));
        }
    }
}

//! Layout and drawing of the Tree View: one row per statement, indented by depth.

use super::grammar::{nk, TreeItem, Treeview};
use crate::linedoc::ui::filled;
use crate::linedoc::{LineItem, LineModel};
use alp_core::layout::{Geometry, LayoutOptions, SceneContext};
use alp_render::mermaid_theme::theme_for;
use alp_render::{Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape};

const FONT: f64 = 15.0;
const ROW: f64 = 28.0;
const INDENT: f64 = 26.0;

pub(super) fn layout(doc: &LineModel<Treeview>, opts: &LayoutOptions<'_>) -> Geometry {
    let mut g = Geometry::default();
    for (row, e) in doc.statements().enumerate() {
        let name = e.item.label();
        let mut w = opts.measurer.measure(&name, FONT, false).width + 34.0;
        if let Some(d) = e.item_description() {
            w += opts.measurer.measure(&d, FONT - 2.0, false).width + 16.0;
        }
        let x = e.depth as f64 * INDENT;
        g.rects.insert(
            e.id,
            Rect::new(x, row as f64 * ROW, x + w.max(60.0), row as f64 * ROW + ROW - 2.0),
        );
    }
    g
}

trait Desc {
    fn item_description(&self) -> Option<String>;
}
impl Desc for crate::linedoc::Entry<TreeItem> {
    fn item_description(&self) -> Option<String> {
        self.item.description()
    }
}

pub(super) fn build_scene(doc: &LineModel<Treeview>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th = theme_for(cx.config.theme(), cx.config.look());
    let mut sc = Scene::new();
    let guide = Stroke {
        color: th.line,
        width: 1.0,
        dash: None,
    };
    for (i, e) in doc.entries.iter().enumerate().skip(1) {
        let Some(r) = cx.preview.get(&e.id).or_else(|| geo.rects.get(&e.id)).copied() else {
            continue;
        };
        if e.item.kind() != nk::NODE {
            continue;
        }
        // Guide from the parent's folder icon down to this row.
        if let Some(p) = doc.parent_of(i) {
            if let Some(pr) = geo.rects.get(&doc.entries[p].id) {
                let x = pr.x0 + 9.0;
                let mut path = BezPath::new();
                path.move_to((x, pr.y1 - 4.0));
                path.line_to((x, r.center().y));
                path.line_to((r.x0 + 2.0, r.center().y));
                sc.push(Prim::Path {
                    path,
                    fill: None,
                    stroke: Some(guide),
                });
            }
        }
    }
    for (i, e) in doc.entries.iter().enumerate().skip(1) {
        let Some(r) = cx.preview.get(&e.id).or_else(|| geo.rects.get(&e.id)).copied() else {
            continue;
        };
        let is_folder = e.item.is_dir_name() || doc.subtree_end(i) > i + 1;
        if e.item.highlighted() {
            sc.push(filled(r.to_path(0.1), th.note_fill, th.node_stroke, 1.0));
        }
        // Icon: folder or page.
        let ic = Rect::new(r.x0 + 2.0, r.center().y - 7.0, r.x0 + 16.0, r.center().y + 7.0);
        let mut icon = BezPath::new();
        if is_folder {
            icon.move_to((ic.x0, ic.y0 + 3.0));
            icon.line_to((ic.x0 + 5.0, ic.y0 + 3.0));
            icon.line_to((ic.x0 + 7.0, ic.y0));
            icon.line_to((ic.x1, ic.y0));
            icon.line_to((ic.x1, ic.y1));
            icon.line_to((ic.x0, ic.y1));
            icon.close_path();
            sc.push(filled(icon, th.c_scale[2], th.node_stroke, 1.0));
        } else {
            icon.move_to((ic.x0 + 2.0, ic.y0));
            icon.line_to((ic.x1 - 4.0, ic.y0));
            icon.line_to((ic.x1 - 2.0, ic.y0 + 4.0));
            icon.line_to((ic.x1 - 2.0, ic.y1));
            icon.line_to((ic.x0 + 2.0, ic.y1));
            icon.close_path();
            sc.push(filled(icon, th.node_fill, th.node_stroke, 1.0));
        }
        let name = e.item.label();
        let nw = cx.measurer.measure(&name, FONT, false).width;
        sc.push(Prim::Text {
            center: Point::new(r.x0 + 24.0 + nw / 2.0, r.center().y),
            text: name,
            size: FONT,
            color: th.text,
            bold: is_folder,
        });
        if let Some(d) = e.item.description() {
            let dw = cx.measurer.measure(&d, FONT - 2.0, false).width;
            sc.push(Prim::Text {
                center: Point::new(r.x0 + 24.0 + nw + 14.0 + dw / 2.0, r.center().y),
                text: d,
                size: FONT - 2.0,
                color: th.line,
                bold: false,
            });
        }
    }
    sc
}

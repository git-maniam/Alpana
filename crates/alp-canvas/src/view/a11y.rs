//! Screen-reader support for the canvas (VoiceOver through AccessKit).
//!
//! Every visible element becomes a focusable node whose label says what it is and what it is
//! connected to ("Node Receive order, connected to Pack"). Nodes are listed in reading order
//! (top to bottom, then left to right; connectors last) so Tab walks the diagram the way it
//! reads. Focusing a node selects it; Return then starts the label edit like on a sighted
//! selection. A polite live region announces selection changes.
//!
//! Work is capped at [`MAX_NODES`] + [`MAX_EDGES`] elements per frame, so a 5,000-shape canvas
//! costs the same as a small one. Label strings are only built when AccessKit is active.

use super::{CanvasView, ElementClass};
use crate::source::{CanvasElement, CanvasSource};
use alp_core::ElementId;
use alp_i18n::{tr, tr_args, tr_count};
use egui::{accesskit, Id, Role, Sense, WidgetInfo};

/// Most nodes and containers exposed per frame.
pub const MAX_NODES: usize = 200;
/// Most connectors exposed per frame.
pub const MAX_EDGES: usize = 100;
/// Neighbours named in one label before "and N more".
const MAX_NAMED: usize = 5;
/// Height in world units of one reading row: tops closer than this count as the same row.
const ROW: f64 = 40.0;

/// Per-view accessibility state.
#[derive(Default)]
pub(super) struct A11y {
    /// The element holding keyboard focus at the end of the last frame.
    pub focus: Option<ElementId>,
    /// Selection announced so far, to detect a change.
    announced: Vec<ElementId>,
    /// Text of the live region.
    message: String,
}

fn name_of(e: &CanvasElement) -> String {
    if e.label.trim().is_empty() {
        tr("canvas-a11y-unlabelled")
    } else {
        e.label.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

fn kind_name(e: &CanvasElement) -> String {
    tr(match e.kind {
        ElementClass::Node => "canvas-a11y-kind-node",
        ElementClass::Container => "canvas-a11y-kind-group",
        ElementClass::Edge => "canvas-a11y-kind-connector",
    })
}

/// "A, B, C and 4 more": at most [`MAX_NAMED`] names.
fn list(names: &[String]) -> String {
    let shown = names.iter().take(MAX_NAMED).cloned().collect::<Vec<_>>();
    let joined = shown.join(", ");
    if names.len() > MAX_NAMED {
        tr_args(
            "canvas-a11y-more",
            &[
                ("names", &joined),
                ("count", &(names.len() - MAX_NAMED).to_string()),
            ],
        )
    } else {
        joined
    }
}

impl CanvasView {
    /// The spoken description of `id`, or `None` for an unknown element.
    pub fn accessible_label(&self, src: &dyn CanvasSource, id: ElementId) -> Option<String> {
        let e = self.el(src, id)?;
        let label = name_of(e);
        let named = |x: ElementId| self.el(src, x).map_or_else(String::new, name_of);
        if let Some((from, to)) = e.ends {
            let (from, to) = (named(from), named(to));
            return Some(if e.label.trim().is_empty() {
                tr_args("canvas-a11y-connector", &[("from", &from), ("to", &to)])
            } else {
                tr_args(
                    "canvas-a11y-connector-labelled",
                    &[("label", &label), ("from", &from), ("to", &to)],
                )
            });
        }
        let mut text = tr_args(
            "canvas-a11y-element",
            &[("kind", &kind_name(e)), ("label", &label)],
        );
        let mut extras = Vec::new();
        if let Some(group) = e.parent.and_then(|p| self.el(src, p)) {
            extras.push(tr_args("canvas-a11y-in", &[("group", &name_of(group))]));
        }
        let (mut out, mut inc) = (Vec::new(), Vec::new());
        for edge in self.edges_of.get(&id).into_iter().flatten() {
            let Some((a, b)) = self.el(src, *edge).and_then(|x| x.ends) else {
                continue;
            };
            if a == id {
                out.push(named(b));
            }
            if b == id && a != id {
                inc.push(named(a));
            }
        }
        if !out.is_empty() {
            extras.push(tr_args("canvas-a11y-to", &[("names", &list(&out))]));
        }
        if !inc.is_empty() {
            extras.push(tr_args("canvas-a11y-from", &[("names", &list(&inc))]));
        }
        for extra in extras {
            text = tr_args("canvas-a11y-extra", &[("base", &text), ("extra", &extra)]);
        }
        Some(text)
    }

    /// The elements to expose this frame, in reading order: nodes and groups first, connectors
    /// after, the selection always included.
    pub(super) fn a11y_order<'a>(
        &self,
        src: &'a dyn CanvasSource,
        view: kurbo::Rect,
    ) -> Vec<&'a CanvasElement> {
        let mut nodes = Vec::new();
        let mut edges = Vec::new();
        let mut ids = self.index.query_rect(view);
        for s in &self.selection {
            if !ids.contains(s) {
                ids.push(*s);
            }
        }
        for e in ids.iter().filter_map(|id| self.el(src, *id)) {
            if e.kind == ElementClass::Edge {
                edges.push(e);
            } else {
                nodes.push(e);
            }
        }
        let key = |e: &&CanvasElement| ((e.rect.y0 / ROW).floor() as i64, e.rect.x0 as i64, e.id);
        nodes.sort_by_key(key);
        edges.sort_by_key(key);
        nodes.truncate(MAX_NODES);
        edges.truncate(MAX_EDGES);
        nodes.extend(edges);
        nodes
    }

    /// Register the accessibility nodes for this frame. Call after painting.
    pub(super) fn expose_a11y(
        &mut self,
        ui: &egui::Ui,
        canvas: egui::Rect,
        src: &dyn CanvasSource,
    ) {
        let view = self.camera.visible_world(self.viewport, 0.0);
        let order = self.a11y_order(src, view);
        let mut focused = None;
        let mut gained = None;
        for e in order {
            let at = |p: kurbo::Point| {
                let (x, y) = self.camera.world_to_screen(p);
                egui::pos2(canvas.min.x + x, canvas.min.y + y)
            };
            let r = egui::Rect::from_two_pos(
                at(e.rect.origin()),
                at(kurbo::Point::new(e.rect.x1, e.rect.y1)),
            )
            .intersect(canvas);
            if r.width() < 1.0 || r.height() < 1.0 {
                continue;
            }
            let wid: Id = ui.make_persistent_id(("alp-a11y", e.id.0));
            let resp = ui.interact(r, wid, Sense::focusable_noninteractive());
            let selected = self.selection.contains(&e.id);
            resp.widget_info(|| {
                WidgetInfo::labeled(
                    Role::Button,
                    true,
                    self.accessible_label(src, e.id).unwrap_or_default(),
                )
            });
            ui.ctx()
                .accesskit_node_builder(wid, |n| n.set_selected(selected));
            if resp.has_focus() {
                focused = Some(e.id);
            }
            if resp.gained_focus() {
                gained = Some(e.id);
            }
        }
        self.a11y.focus = focused;
        if let Some(id) = gained {
            if self.selection != [id] {
                self.selection = vec![id];
            }
        }
        self.announce_selection(ui, canvas, src);
    }

    /// Keep the live region in step with the selection.
    fn announce_selection(&mut self, ui: &egui::Ui, canvas: egui::Rect, src: &dyn CanvasSource) {
        if self.a11y.announced != self.selection {
            self.a11y.announced = self.selection.clone();
            self.a11y.message = match self.selection[..] {
                [] => tr("canvas-a11y-none"),
                [one] => tr_args(
                    "canvas-a11y-selected",
                    &[(
                        "label",
                        &self.accessible_label(src, one).unwrap_or_default(),
                    )],
                ),
                _ => tr_count("canvas-a11y-selected-many", self.selection.len()),
            };
        }
        let id = ui.make_persistent_id("alp-a11y-live");
        let zero = egui::Rect::from_min_size(canvas.min, egui::Vec2::ZERO);
        ui.interact(zero, id, Sense::hover());
        let msg = &self.a11y.message;
        ui.ctx().accesskit_node_builder(id, |n| {
            n.set_role(accesskit::Role::Label);
            n.set_value(msg.clone());
            n.set_live(accesskit::Live::Polite);
        });
    }
}

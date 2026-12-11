//! Kanban scene builder: tinted columns with a title, cards with a priority stripe, a ticket
//! (underlined when `ticketBaseUrl` is set; the link is only drawn, never opened), the assignee
//! and a dashed "+ Add task" slot. Colours come from `alp_render::mermaid_theme`, the section
//! tints from `cScale` the way Mermaid's kanban styles pick them.

use super::layout::{
    add_slot, header_height, shown, text_width, wrap, CARD_PAD, FONT, HEAD_FONT, META_FONT, STRIPE,
};
use super::model::{Board, Node};
use super::syntax::{META_ASSIGNED, META_PRIORITY, META_TICKET};
use alp_core::layout::{Geometry, SceneContext};
use alp_render::basic_shapes::rounded_rect;
use alp_render::mermaid_theme::{darken, lighten, theme_for, Theme};
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape, Vec2};

/// Line height as a multiple of the text size.
const LINE: f64 = 1.3;

fn text(center: Point, t: &str, size: f64, color: Color, bold: bool) -> Prim {
    Prim::Text {
        center,
        text: t.to_owned(),
        size,
        color,
        bold,
    }
}

fn line(a: Point, b: Point, color: Color, width: f64) -> Prim {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    Prim::Path {
        path: p,
        fill: None,
        stroke: Some(Stroke {
            color,
            width,
            dash: None,
        }),
    }
}

fn bar(r: Rect, color: Color) -> Prim {
    Prim::Path {
        path: Rect::new(r.x0, r.center().y - 2.0, r.x1, r.center().y + 2.0).to_path(0.1),
        fill: Some(Color(color.0, color.1, color.2, 110)),
        stroke: None,
    }
}

fn faint(c: Color) -> Color {
    Color(c.0, c.1, c.2, 140)
}

/// The section tint of column `i`.
fn tint(theme: &Theme, i: usize) -> Color {
    let c = theme.c_scale[i % 12];
    if theme.dark_mode {
        darken(c, 10.0)
    } else {
        lighten(c, 10.0)
    }
}

/// Build the scene of `b` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(b: &Board, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = theme_for(cx.config.theme(), cx.config.look());
    let linked = cx
        .config
        .get_scoped(&["ticketBaseUrl"])
        .and_then(serde_json::Value::as_str)
        .is_some_and(|u| !u.is_empty());
    let head = header_height(b, cx.measurer);
    let mut scene = Scene::new();
    for (i, col) in b.columns.iter().enumerate() {
        let Some(&base) = g.rects.get(&col.node.eid) else {
            continue;
        };
        let rect = cx.preview.get(&col.node.eid).copied().unwrap_or(base);
        let shift = Vec2::new(rect.x0 - base.x0, rect.y0 - base.y0);
        let fill = tint(&theme, i);
        if cx.visible.is_none_or(|v| v.contains(&col.node.eid)) {
            scene.push(Prim::Path {
                path: rounded_rect(rect, 5.0),
                fill: Some(fill),
                stroke: Some(Stroke {
                    color: fill,
                    width: 1.0,
                    dash: None,
                }),
            });
            let label = theme.c_scale_label[i % 12];
            let strip = Rect::new(rect.x0, rect.y0, rect.x1, rect.y0 + head);
            match cx.lod {
                Lod::Full => {
                    let lines = wrap(
                        &col.node.label(),
                        rect.width() - 2.0 * CARD_PAD,
                        HEAD_FONT,
                        true,
                        cx.measurer,
                    );
                    let h = HEAD_FONT * LINE;
                    let top = strip.center().y - h * lines.len() as f64 / 2.0;
                    for (k, l) in lines.iter().enumerate() {
                        let c = Point::new(strip.center().x, top + h * (k as f64 + 0.5));
                        scene.push(text(c, l, HEAD_FONT, label, true));
                    }
                }
                Lod::Bars => scene.push(bar(
                    Rect::new(strip.x0 + CARD_PAD, strip.y0, strip.x1 - CARD_PAD, strip.y1),
                    label,
                )),
                Lod::Plain => {}
            }
        }
        let mut bottom = None;
        for t in &col.tasks {
            let Some(&tb) = g.rects.get(&t.eid) else {
                continue;
            };
            let r = cx.preview.get(&t.eid).copied().unwrap_or(tb + shift);
            bottom = Some(tb.y1 + shift.y);
            if cx.visible.is_none_or(|v| v.contains(&t.eid)) {
                card(&mut scene, t, r, &theme, cx, linked);
            }
        }
        if cx.lod != Lod::Plain && cx.visible.is_none_or(|v| v.contains(&col.node.eid)) {
            let slot = add_slot(rect, bottom, rect.y0 + head);
            ghost(&mut scene, slot, &theme, cx.lod == Lod::Full);
        }
    }
    scene
}

fn ghost(scene: &mut Scene, slot: Rect, theme: &Theme, with_text: bool) {
    scene.push(Prim::Path {
        path: rounded_rect(slot, 5.0),
        fill: None,
        stroke: Some(Stroke {
            color: faint(theme.node_stroke),
            width: 1.0,
            dash: Some((4.0, 3.0)),
        }),
    });
    if with_text {
        scene.push(text(slot.center(), "+ Add task", META_FONT + 1.0, faint(theme.text), false));
    }
}

fn card(scene: &mut Scene, n: &Node, r: Rect, theme: &Theme, cx: &SceneContext<'_>, linked: bool) {
    scene.push(Prim::Path {
        path: rounded_rect(r, 5.0),
        fill: Some(theme.background),
        stroke: Some(Stroke {
            color: theme.node_stroke,
            width: 1.0,
            dash: None,
        }),
    });
    if let Some(c) = n.meta_get(META_PRIORITY).and_then(|p| theme.kanban.stripe(p)) {
        scene.push(line(
            Point::new(r.x0 + 2.0, r.y0 + 3.0),
            Point::new(r.x0 + 2.0, r.y1 - 3.0),
            c,
            4.0,
        ));
    }
    let left = r.x0 + CARD_PAD + STRIPE;
    let lines = wrap(&n.label(), text_width(r.width() + 2.0 * super::layout::INSET), FONT, false, cx.measurer);
    match cx.lod {
        Lod::Plain => return,
        Lod::Bars => {
            let w = r.width() - 2.0 * CARD_PAD - STRIPE;
            let top = r.y0 + CARD_PAD + FONT * LINE / 2.0;
            scene.push(bar(Rect::new(left, top, left + w * 0.8, top), theme.text));
            return;
        }
        Lod::Full => {}
    }
    for (k, l) in lines.iter().enumerate() {
        let w = cx.measurer.measure(l, FONT, false).width;
        let y = r.y0 + CARD_PAD + FONT * LINE * (k as f64 + 0.5);
        scene.push(text(Point::new(left + w / 2.0, y), l, FONT, theme.text, false));
    }
    let y = r.y1 - CARD_PAD - META_FONT * LINE / 2.0;
    if let Some(t) = n.meta_get(META_TICKET) {
        let t = shown(t);
        let w = cx.measurer.measure(&t, META_FONT, false).width;
        let color = if linked { theme.line } else { theme.text };
        scene.push(text(Point::new(left + w / 2.0, y), &t, META_FONT, color, false));
        if linked {
            let u = y + META_FONT * 0.6;
            scene.push(line(Point::new(left, u), Point::new(left + w, u), color, 1.0));
        }
    }
    if let Some(a) = n.meta_get(META_ASSIGNED) {
        let a = shown(a);
        let w = cx.measurer.measure(&a, META_FONT, false).width;
        let x = r.x1 - CARD_PAD - w / 2.0;
        scene.push(text(Point::new(x, y), &a, META_FONT, theme.text, false));
    }
}

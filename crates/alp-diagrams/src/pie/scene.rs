//! Layout, drawing and canvas gestures of the Pie chart.

use super::grammar::{nk, Pie, PieItem};
use crate::linedoc::ui::{filled, num_text, text, wedge};
use crate::linedoc::{LineItem, LineModel};
use alp_core::layout::{Geometry, LayoutOptions, SceneContext};
use alp_core::model::ModelCommand;
use alp_core::ElementId;
use alp_render::{Prim, Scene};
use kurbo::{Point, Rect};
use std::f64::consts::TAU;

const RADIUS: f64 = 150.0;
const CENTER: Point = Point::new(200.0, 230.0);
const LEGEND_X: f64 = 400.0;
const LEGEND_ROW: f64 = 26.0;

/// Slices as `(id, label, value)` in source order.
fn slices(doc: &LineModel<Pie>) -> Vec<(ElementId, String, f64)> {
    doc.statements()
        .filter_map(|e| match &e.item {
            PieItem::Slice { label, value } => Some((e.id, label.clone(), *value)),
            _ => None,
        })
        .collect()
}

/// `(start, sweep)` in radians for each slice, clockwise from 12 o'clock.
fn angles(s: &[(ElementId, String, f64)]) -> Vec<(f64, f64)> {
    let total: f64 = s.iter().map(|x| x.2).sum();
    let mut at = 0.0;
    s.iter()
        .map(|x| {
            let sweep = if total > 0.0 { x.2 / total * TAU } else { 0.0 };
            let r = (at, sweep);
            at += sweep;
            r
        })
        .collect()
}

fn mid_point(start: f64, sweep: f64, r: f64) -> Point {
    let a = start + sweep / 2.0 - std::f64::consts::FRAC_PI_2;
    Point::new(CENTER.x + r * a.cos(), CENTER.y + r * a.sin())
}

pub(super) fn layout(doc: &LineModel<Pie>, _opts: &LayoutOptions<'_>) -> Geometry {
    let mut g = Geometry::default();
    let s = slices(doc);
    for ((id, _, _), (start, sweep)) in s.iter().zip(angles(&s)) {
        let c = mid_point(start, sweep, RADIUS * 0.65);
        g.rects.insert(
            *id,
            Rect::new(c.x - 30.0, c.y - 13.0, c.x + 30.0, c.y + 13.0),
        );
    }
    for e in doc.statements() {
        if e.item.kind() == nk::TITLE {
            g.rects.insert(
                e.id,
                Rect::new(CENTER.x - 130.0, 22.0, CENTER.x + 130.0, 52.0),
            );
        }
    }
    // The whole chart, so that fit-to-view shows the legend too.
    let show_data = matches!(doc.header(), PieItem::Header { show_data: true, .. });
    let widest = s
        .iter()
        .map(|(_, label, value)| {
            let n = if show_data { label.chars().count() + num_text(*value).chars().count() + 3 } else { label.chars().count() };
            n as f64 * 7.5
        })
        .fold(0.0, f64::max);
    g.extent = Some(Rect::new(
        CENTER.x - RADIUS - 10.0,
        10.0,
        (LEGEND_X + 28.0 + widest + 10.0).max(CENTER.x + RADIUS + 10.0),
        CENTER.y + RADIUS + 10.0,
    ));
    g
}

pub(super) fn build_scene(doc: &LineModel<Pie>, _geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th = cx.theme();
    let mut sc = Scene::new();
    let s = slices(doc);
    let total: f64 = s.iter().map(|x| x.2).sum();
    let show_data = matches!(doc.header(), PieItem::Header { show_data: true, .. });

    let title = doc
        .statements()
        .find_map(|e| match &e.item {
            PieItem::Title(t) => Some(t.clone()),
            _ => None,
        })
        .or_else(|| match doc.header() {
            PieItem::Header { title, .. } => title.clone(),
            _ => None,
        });
    if let Some(t) = title.filter(|t| !t.is_empty()) {
        sc.push(text(Point::new(CENTER.x, 37.0), &t, 22.0, th.title, true));
    }

    if total <= 0.0 {
        sc.push(text(CENTER, "Add a slice", 14.0, th.text, false));
        return sc;
    }
    let ang = angles(&s);
    for (i, ((_, label, value), (start, sweep))) in s.iter().zip(&ang).enumerate() {
        let fill = th.c_scale[i % 12];
        let ink = th.c_scale_label[i % 12];
        let path = if *sweep >= TAU - 1e-9 {
            kurbo::Shape::to_path(&kurbo::Circle::new(CENTER, RADIUS), 0.1)
        } else {
            wedge(CENTER, RADIUS, *start, *sweep)
        };
        sc.push(filled(path, fill, th.node_stroke, 2.0));
        if *sweep > 0.0 {
            let pct = (value / total * 100.0).round();
            if pct >= 1.0 {
                sc.push(text(
                    mid_point(*start, *sweep, RADIUS * 0.65),
                    &format!("{}%", num_text(pct)),
                    14.0,
                    ink,
                    false,
                ));
            }
        }
        // Legend row.
        let y = 110.0 + i as f64 * LEGEND_ROW;
        let sw = Rect::new(LEGEND_X, y - 9.0, LEGEND_X + 18.0, y + 9.0);
        sc.push(filled(kurbo::Shape::to_path(&sw, 0.1), fill, th.node_stroke, 1.0));
        let caption = if show_data {
            format!("{label} [{}]", num_text(*value))
        } else {
            label.clone()
        };
        let w = caption.chars().count() as f64 * 7.5;
        sc.push(Prim::Text {
            center: Point::new(LEGEND_X + 28.0 + w / 2.0, y),
            text: caption,
            size: 14.0,
            color: th.text,
            bold: false,
        });
    }
    sc
}

pub(super) fn placement_command(
    doc: &LineModel<Pie>,
    _geometry: &Geometry,
    moved: &[(ElementId, Rect)],
) -> Option<ModelCommand> {
    let &(id, rect) = moved.first()?;
    let s = slices(doc);
    let from = s.iter().position(|x| x.0 == id)?;
    let c = rect.center();
    let (dx, dy) = (c.x - CENTER.x, c.y - CENTER.y);
    if dx.hypot(dy) < RADIUS * 0.2 {
        return None;
    }
    let theta = dx.atan2(-dy).rem_euclid(TAU);
    let total: f64 = s.iter().map(|x| x.2).sum();
    if total <= 0.0 {
        return None;
    }
    let ang = angles(&s);
    let to = ang
        .iter()
        .position(|(start, sweep)| theta >= *start && theta < start + sweep)
        .unwrap_or(s.len() - 1);
    if to == from {
        return None;
    }
    let before = if to > from {
        s.get(to + 1).map(|x| x.0)
    } else {
        Some(s[to].0)
    };
    Some(ModelCommand::Reorder { id, before })
}

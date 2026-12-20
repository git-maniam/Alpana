//! Layout and canvas gestures for Quadrant Chart (spec §12.11).

use super::model::{nk, Located, QuadrantChart};
use alp_core::layout::{DragAxis, ElementBehaviour, Geometry, LayoutOptions, ResizeEdges};
use alp_core::model::{DiagramModel, ModelCommand, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use kurbo::{Point, Rect, Size};
use std::collections::HashMap;

/// Computed plot geometry in world coordinates.
#[derive(Debug, Clone, Copy)]
pub struct PlotBox {
    /// Plot area rectangle (the 2×2 square).
    pub plot: Rect,
    /// Horizontal midpoint.
    pub xm: f64,
    /// Vertical midpoint.
    pub ym: f64,
    /// Chart title Y center.
    pub title_y: f64,
    /// X-axis label Y center.
    pub x_axis_y: f64,
    /// Y-axis label X center.
    pub y_axis_x: f64,
    /// Title font size.
    pub title_font_size: f64,
    /// Quadrant label font size.
    pub quadrant_font_size: f64,
    /// X-axis label font size.
    pub x_axis_font_size: f64,
    /// Y-axis label font size.
    pub y_axis_font_size: f64,
    /// Point label font size.
    pub point_font_size: f64,
    /// Point label padding below circle.
    pub point_text_padding: f64,
    /// Quadrant text top padding.
    pub quadrant_text_top_padding: f64,
    /// Internal border stroke width.
    pub internal_stroke_width: f64,
    /// External border stroke width.
    pub external_stroke_width: f64,
}

impl PlotBox {
    /// Computes the plot box from the model's defaults (used when no `EffectiveConfig` is in hand).
    pub fn from_model(m: &QuadrantChart) -> Self {
        let empty = serde_json::Value::Null;
        let cfg = EffectiveConfig::resolve(
            ConfigSources {
                frontmatter: &empty,
                directives: &empty,
                site: &empty,
            },
            &super::KIND.defaults(),
        );
        Self::from_config(m, &cfg)
    }

    /// Computes the plot box for `m` and `cfg`.
    pub fn from_config(m: &QuadrantChart, cfg: &EffectiveConfig) -> Self {
        let w = cfg_num(cfg, "chartWidth", m.chart_width).clamp(100.0, 4000.0);
        let h = cfg_num(cfg, "chartHeight", m.chart_height).clamp(100.0, 4000.0);
        let title_pad = cfg_num(cfg, "titlePadding", 10.0);
        let title_font = cfg_num(cfg, "titleFontSize", 20.0);
        let quad_pad = cfg_num(cfg, "quadrantPadding", 5.0);
        let x_pad = cfg_num(cfg, "xAxisLabelPadding", 5.0);
        let x_font = cfg_num(cfg, "xAxisLabelFontSize", 16.0);
        let y_pad = cfg_num(cfg, "yAxisLabelPadding", 5.0);
        let y_font = cfg_num(cfg, "yAxisLabelFontSize", 16.0);

        let x_top = cfg
            .get(&["quadrantChart", "xAxisPosition"])
            .and_then(|v| v.as_str())
            .is_some_and(|s| s == "top");
        let y_right = cfg
            .get(&["quadrantChart", "yAxisPosition"])
            .and_then(|v| v.as_str())
            .is_some_and(|s| s == "right");

        let title_h = if m.title.is_some() {
            title_font + title_pad * 2.0
        } else {
            0.0
        };
        let arrow_gap = 18.0;
        let x_band = if m.x_axis.is_some() {
            x_font + x_pad * 2.0 + arrow_gap
        } else {
            0.0
        };
        let y_band = if m.y_axis.is_some() {
            y_font + y_pad * 2.0 + arrow_gap
        } else {
            0.0
        };

        let left_margin = quad_pad + if !y_right { y_band } else { 0.0 };
        let top_margin = quad_pad + title_h + if x_top { x_band } else { 0.0 };

        let plot = Rect::new(
            left_margin,
            top_margin,
            (left_margin + w).max(left_margin + 80.0),
            (top_margin + h).max(top_margin + 80.0),
        );

        let title_y = quad_pad + title_pad + title_font * 0.5;
        let x_axis_y = if x_top {
            plot.y0 - arrow_gap - x_pad - x_font * 0.5
        } else {
            plot.y1 + arrow_gap + x_pad + x_font * 0.5
        };
        let y_axis_x = if y_right {
            plot.x1 + arrow_gap + (y_band - arrow_gap) * 0.5
        } else {
            plot.x0 - arrow_gap - (y_band - arrow_gap) * 0.5
        };

        Self {
            plot,
            xm: (plot.x0 + plot.x1) * 0.5,
            ym: (plot.y0 + plot.y1) * 0.5,
            title_y,
            x_axis_y,
            y_axis_x,
            title_font_size: title_font,
            quadrant_font_size: cfg_num(cfg, "quadrantLabelFontSize", 16.0),
            x_axis_font_size: x_font,
            y_axis_font_size: y_font,
            point_font_size: cfg_num(cfg, "pointLabelFontSize", 12.0),
            point_text_padding: cfg_num(cfg, "pointTextPadding", 5.0),
            quadrant_text_top_padding: cfg_num(cfg, "quadrantTextTopPadding", 5.0),
            internal_stroke_width: cfg_num(cfg, "quadrantInternalBorderStrokeWidth", 1.0),
            external_stroke_width: cfg_num(cfg, "quadrantExternalBorderStrokeWidth", 2.0),
        }
    }

    /// Maps normalized `(x, y)` in `0.0..=1.0` to canvas coordinates.
    pub fn to_canvas(self, x: f64, y: f64) -> Point {
        Point::new(
            self.plot.x0 + x.clamp(0.0, 1.0) * self.plot.width(),
            self.plot.y1 - y.clamp(0.0, 1.0) * self.plot.height(),
        )
    }

    /// Maps a canvas point to normalized `(x, y)` clamped to `0.0..=1.0` and rounded to 2
    /// decimal places.
    pub fn to_norm(self, pt: Point) -> (f64, f64) {
        let nx = ((pt.x - self.plot.x0) / self.plot.width().max(1.0)).clamp(0.0, 1.0);
        let ny = ((self.plot.y1 - pt.y) / self.plot.height().max(1.0)).clamp(0.0, 1.0);
        ((nx * 100.0).round() / 100.0, (ny * 100.0).round() / 100.0)
    }

    /// Returns the quadrant number (1..=4) containing `pt`.
    pub fn quadrant_at(&self, pt: Point) -> i64 {
        match (pt.x >= self.xm, pt.y <= self.ym) {
            (true, true) => 1,
            (false, true) => 2,
            (false, false) => 3,
            (true, false) => 4,
        }
    }

    /// Rectangle of quadrant `idx` (0..4 for quadrant-1..4).
    pub fn quadrant_rect(&self, idx: usize) -> Rect {
        match idx {
            0 => Rect::new(self.xm, self.plot.y0, self.plot.x1, self.ym),
            1 => Rect::new(self.plot.x0, self.plot.y0, self.xm, self.ym),
            2 => Rect::new(self.plot.x0, self.ym, self.xm, self.plot.y1),
            _ => Rect::new(self.xm, self.ym, self.plot.x1, self.plot.y1),
        }
    }
}

fn cfg_num(cfg: &EffectiveConfig, key: &str, default: f64) -> f64 {
    cfg.get(&["quadrantChart", key])
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

/// Computes `Geometry` for `m`.
pub fn auto_layout(m: &QuadrantChart, _opts: &LayoutOptions<'_>) -> Geometry {
    let pb = PlotBox::from_model(m);
    let mut rects = HashMap::new();

    if let Some(t) = &m.title {
        let w = (t.text.len() as f64 * pb.title_font_size * 0.55).max(80.0);
        rects.insert(
            t.id,
            Rect::from_center_size(
                Point::new(pb.xm, pb.title_y),
                Size::new(w, pb.title_font_size + 6.0),
            ),
        );
    }

    if let Some(ax) = &m.x_axis {
        let w1 = (ax.first.len() as f64 * pb.x_axis_font_size * 0.55).max(60.0);
        let cx1 = if ax.second.is_some() {
            (pb.plot.x0 + pb.xm) * 0.5
        } else {
            pb.xm
        };
        rects.insert(
            ax.first_id,
            Rect::from_center_size(
                Point::new(cx1, pb.x_axis_y),
                Size::new(w1, pb.x_axis_font_size + 6.0),
            ),
        );
        if let (Some(sid), Some(sec)) = (ax.second_id, &ax.second) {
            let w2 = (sec.len() as f64 * pb.x_axis_font_size * 0.55).max(60.0);
            let cx2 = (pb.xm + pb.plot.x1) * 0.5;
            rects.insert(
                sid,
                Rect::from_center_size(
                    Point::new(cx2, pb.x_axis_y),
                    Size::new(w2, pb.x_axis_font_size + 6.0),
                ),
            );
        }
    }

    if let Some(ay) = &m.y_axis {
        let h1 = (ay.first.len() as f64 * pb.y_axis_font_size * 0.55).max(60.0);
        let cy1 = if ay.second.is_some() {
            (pb.ym + pb.plot.y1) * 0.5
        } else {
            pb.ym
        };
        rects.insert(
            ay.first_id,
            Rect::from_center_size(
                Point::new(pb.y_axis_x, cy1),
                Size::new(pb.y_axis_font_size + 8.0, h1),
            ),
        );
        if let (Some(sid), Some(sec)) = (ay.second_id, &ay.second) {
            let h2 = (sec.len() as f64 * pb.y_axis_font_size * 0.55).max(60.0);
            let cy2 = (pb.plot.y0 + pb.ym) * 0.5;
            rects.insert(
                sid,
                Rect::from_center_size(
                    Point::new(pb.y_axis_x, cy2),
                    Size::new(pb.y_axis_font_size + 8.0, h2),
                ),
            );
        }
    }

    let has_points = !m.points.is_empty();
    for (i, q) in m.quadrants.iter().enumerate() {
        if let Some(ql) = q {
            let qr = pb.quadrant_rect(i);
            let cy = if has_points {
                qr.y0 + pb.quadrant_text_top_padding + pb.quadrant_font_size * 0.5
            } else {
                qr.center().y
            };
            let w = (ql.text.len() as f64 * pb.quadrant_font_size * 0.55)
                .clamp(60.0, qr.width() - 8.0);
            rects.insert(
                ql.id,
                Rect::from_center_size(
                    Point::new(qr.center().x, cy),
                    Size::new(w, pb.quadrant_font_size + 6.0),
                ),
            );
        }
    }

    for p in &m.points {
        let r = m.effective_radius(p).max(4.0);
        let center = pb.to_canvas(p.x, p.y);
        rects.insert(p.id, Rect::from_center_size(center, Size::new(r * 2.0, r * 2.0)));
    }

    // The whole chart (plot, axis labels, title), so fit-to-view shows all of it.
    let extent = Rect::new(
        pb.y_axis_x - 20.0,
        pb.title_y - 20.0,
        pb.plot.x1 + 20.0,
        pb.x_axis_y + 20.0,
    );
    Geometry {
        rects,
        routes: HashMap::new(),
        label_pos: HashMap::new(),
        extent: Some(extent),
        ..Geometry::default()
    }
}

/// Element drag/resize rules.
pub fn element_behaviour(m: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
    let Some(q) = m.as_any().downcast_ref::<QuadrantChart>() else {
        return ElementBehaviour::default();
    };
    match q.locate(id) {
        Some(Located::Point(_)) => ElementBehaviour {
            drag: DragAxis::Free,
            resize: ResizeEdges::ALL,
        },
        _ => ElementBehaviour {
            drag: DragAxis::Locked,
            resize: ResizeEdges::NONE,
        },
    }
}

/// Translates a canvas drag/resize of a point into `ModelCommand`s updating `[x, y]` and/or `radius`.
pub fn placement_command(
    m: &dyn DiagramModel,
    geo: &Geometry,
    moved: &[(ElementId, Rect)],
) -> Option<ModelCommand> {
    let &(id, rect) = moved.first()?;
    let q = m.as_any().downcast_ref::<QuadrantChart>()?;
    let Located::Point(idx) = q.locate(id)? else {
        return None;
    };
    let pt = &q.points[idx];
    let pb = PlotBox::from_model(q);

    let mut cmds = Vec::new();
    let old_rect = geo.rects.get(&id).copied();
    let resized = old_rect.is_some_and(|old| {
        (rect.width() - old.width()).abs() > 0.5 || (rect.height() - old.height()).abs() > 0.5
    });

    if resized {
        let new_r = (rect.width().max(rect.height()) * 0.5)
            .round()
            .clamp(3.0, 40.0);
        if (new_r - q.effective_radius(pt)).abs() > 0.5 {
            cmds.push(ModelCommand::SetProperty {
                ids: vec![id],
                key: "radius".to_owned(),
                value: PropValue::Int(new_r as i64),
            });
        }
    } else {
        let (nx, ny) = pb.to_norm(rect.center());
        if (nx - pt.x).abs() > 1e-4 {
            cmds.push(ModelCommand::SetProperty {
                ids: vec![id],
                key: "x".to_owned(),
                value: PropValue::Num(nx),
            });
        }
        if (ny - pt.y).abs() > 1e-4 {
            cmds.push(ModelCommand::SetProperty {
                ids: vec![id],
                key: "y".to_owned(),
                value: PropValue::Num(ny),
            });
        }
    }

    match cmds.len() {
        0 => None,
        1 => cmds.pop(),
        _ => Some(ModelCommand::Batch(cmds)),
    }
}

/// Rewrites palette drops at canvas point `at` into slot coordinates or quadrant index.
pub fn slot_command(
    m: &dyn DiagramModel,
    _geo: &Geometry,
    cmd: &ModelCommand,
    at: Point,
) -> Option<ModelCommand> {
    let q = m.as_any().downcast_ref::<QuadrantChart>()?;
    let pb = PlotBox::from_model(q);
    let ModelCommand::AddElement {
        kind,
        id_hint,
        props,
        parent,
    } = cmd
    else {
        return None;
    };

    match kind.0.as_str() {
        nk::POINT => {
            let (nx, ny) = pb.to_norm(at);
            let mut new_props = props.clone();
            new_props.retain(|(k, _)| k != "x" && k != "y");
            new_props.push(("x".to_owned(), PropValue::Num(nx)));
            new_props.push(("y".to_owned(), PropValue::Num(ny)));
            Some(ModelCommand::AddElement {
                kind: kind.clone(),
                id_hint: id_hint.clone(),
                props: new_props,
                parent: *parent,
            })
        }
        nk::QUADRANT_LABEL => {
            let q_num = pb.quadrant_at(at);
            let mut new_props = props.clone();
            new_props.retain(|(k, _)| k != "quadrant");
            new_props.push(("quadrant".to_owned(), PropValue::Int(q_num)));
            Some(ModelCommand::AddElement {
                kind: kind.clone(),
                id_hint: id_hint.clone(),
                props: new_props,
                parent: *parent,
            })
        }
        _ => None,
    }
}

/// Drop indicator line when hovering over the plot box.
pub fn slot_indicator(
    m: &dyn DiagramModel,
    _geo: &Geometry,
    _moving: Option<ElementId>,
    at: Point,
) -> Option<(Point, Point)> {
    let q = m.as_any().downcast_ref::<QuadrantChart>()?;
    let pb = PlotBox::from_model(q);
    if pb.plot.contains(at) {
        Some((Point::new(at.x, pb.plot.y0), Point::new(at.x, pb.plot.y1)))
    } else {
        None
    }
}

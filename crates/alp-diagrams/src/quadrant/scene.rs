//! Scene builder for Quadrant Chart (spec §12.11).

use super::layout::PlotBox;
use super::model::QuadrantChart;
use alp_core::layout::{Geometry, SceneContext};
use alp_mermaid_common::config::EffectiveConfig;
use alp_render::mermaid_theme::{parse_color, theme_for, QuadrantColors};
use alp_render::{Prim, Scene, Stroke};
use kurbo::{BezPath, Circle, Point, Rect, RoundedRect, Shape};

fn resolve_colors(cfg: &EffectiveConfig) -> QuadrantColors {
    let mut c = theme_for(cfg.theme(), cfg.look()).quadrant;
    let tv = |k: &str| {
        cfg.get(&["themeVariables", k])
            .and_then(|v| v.as_str())
            .and_then(parse_color)
    };
    if let Some(v) = tv("quadrant1Fill") {
        c.fill[0] = v;
    }
    if let Some(v) = tv("quadrant2Fill") {
        c.fill[1] = v;
    }
    if let Some(v) = tv("quadrant3Fill") {
        c.fill[2] = v;
    }
    if let Some(v) = tv("quadrant4Fill") {
        c.fill[3] = v;
    }
    if let Some(v) = tv("quadrant1TextFill") {
        c.text[0] = v;
    }
    if let Some(v) = tv("quadrant2TextFill") {
        c.text[1] = v;
    }
    if let Some(v) = tv("quadrant3TextFill") {
        c.text[2] = v;
    }
    if let Some(v) = tv("quadrant4TextFill") {
        c.text[3] = v;
    }
    if let Some(v) = tv("quadrantPointFill") {
        c.point_fill = v;
    }
    if let Some(v) = tv("quadrantPointTextFill") {
        c.point_text = v;
    }
    if let Some(v) = tv("quadrantXAxisTextFill") {
        c.x_axis_text = v;
    }
    if let Some(v) = tv("quadrantYAxisTextFill") {
        c.y_axis_text = v;
    }
    if let Some(v) = tv("quadrantInternalBorderStrokeFill") {
        c.internal_border = v;
    }
    if let Some(v) = tv("quadrantExternalBorderStrokeFill") {
        c.external_border = v;
    }
    if let Some(v) = tv("quadrantTitleFill") {
        c.title = v;
    }
    c
}

/// Builds the render [`Scene`] for `m`.
pub fn build_scene(m: &QuadrantChart, _geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let mut s = Scene::new();
    let pb = PlotBox::from_config(m, cx.config);
    let colors = resolve_colors(cx.config);
    let look = cx.config.look();
    let is_neo = look == "neo";
    let is_hand = look == "handDrawn";
    let mut rng = cx.config.hand_drawn_seed().unwrap_or(1).max(1);

    // 1. Quadrant background fills.
    for (i, &fill_color) in colors.fill.iter().enumerate() {
        let r = pb.quadrant_rect(i);
        let path = if is_neo {
            RoundedRect::from_rect(r, 4.0).to_path(0.1)
        } else {
            r.to_path(0.1)
        };
        s.push(Prim::Path {
            path,
            fill: Some(fill_color),
            stroke: None,
        });
    }

    // 2. Internal crosshair borders.
    let int_stroke = Stroke {
        color: colors.internal_border,
        width: if is_neo {
            pb.internal_stroke_width + 0.5
        } else {
            pb.internal_stroke_width
        },
        dash: None,
    };
    let mut cross = BezPath::new();
    if is_hand {
        sketch_line(&mut cross, (pb.xm, pb.plot.y0), (pb.xm, pb.plot.y1), &mut rng);
        sketch_line(&mut cross, (pb.plot.x0, pb.ym), (pb.plot.x1, pb.ym), &mut rng);
    } else {
        cross.move_to((pb.xm, pb.plot.y0));
        cross.line_to((pb.xm, pb.plot.y1));
        cross.move_to((pb.plot.x0, pb.ym));
        cross.line_to((pb.plot.x1, pb.ym));
    }
    s.push(Prim::Path {
        path: cross,
        fill: None,
        stroke: Some(int_stroke),
    });

    // 3. External plot border.
    let ext_path = if is_hand {
        let mut p = BezPath::new();
        sketch_line(&mut p, (pb.plot.x0, pb.plot.y0), (pb.plot.x1, pb.plot.y0), &mut rng);
        sketch_line(&mut p, (pb.plot.x1, pb.plot.y0), (pb.plot.x1, pb.plot.y1), &mut rng);
        sketch_line(&mut p, (pb.plot.x1, pb.plot.y1), (pb.plot.x0, pb.plot.y1), &mut rng);
        sketch_line(&mut p, (pb.plot.x0, pb.plot.y1), (pb.plot.x0, pb.plot.y0), &mut rng);
        p
    } else if is_neo {
        RoundedRect::from_rect(pb.plot, 8.0).to_path(0.1)
    } else {
        pb.plot.to_path(0.1)
    };
    s.push(Prim::Path {
        path: ext_path,
        fill: None,
        stroke: Some(Stroke {
            color: colors.external_border,
            width: if is_neo {
                pb.external_stroke_width + 0.75
            } else {
                pb.external_stroke_width
            },
            dash: None,
        }),
    });

    // 4. Title.
    if let Some(t) = &m.title {
        s.push(Prim::Text {
            center: Point::new(pb.xm, pb.title_y),
            text: t.text.clone(),
            size: pb.title_font_size,
            color: colors.title,
            bold: true,
        });
    }

    // 5. Axis arrows (horizontal X axis left->right, vertical Y axis bottom->top).
    let x_top = cx
        .config
        .get(&["quadrantChart", "xAxisPosition"])
        .and_then(|v| v.as_str())
        .is_some_and(|s| s == "top");
    let y_right = cx
        .config
        .get(&["quadrantChart", "yAxisPosition"])
        .and_then(|v| v.as_str())
        .is_some_and(|s| s == "right");
    let arrow_offset = 10.0;
    let x_arrow_y = if x_top {
        pb.plot.y0 - arrow_offset
    } else {
        pb.plot.y1 + arrow_offset
    };
    let y_arrow_x = if y_right {
        pb.plot.x1 + arrow_offset
    } else {
        pb.plot.x0 - arrow_offset
    };
    let ax_stroke = Stroke {
        color: colors.x_axis_text,
        width: 1.5,
        dash: None,
    };
    let ay_stroke = Stroke {
        color: colors.y_axis_text,
        width: 1.5,
        dash: None,
    };
    // Horizontal X arrow: left -> right
    let mut x_line = BezPath::new();
    if is_hand {
        sketch_line(&mut x_line, (pb.plot.x0, x_arrow_y), (pb.plot.x1 - 4.0, x_arrow_y), &mut rng);
    } else {
        x_line.move_to((pb.plot.x0, x_arrow_y));
        x_line.line_to((pb.plot.x1 - 4.0, x_arrow_y));
    }
    s.push(Prim::Path {
        path: x_line,
        fill: None,
        stroke: Some(ax_stroke),
    });
    let mut x_head = BezPath::new();
    x_head.move_to((pb.plot.x1, x_arrow_y));
    x_head.line_to((pb.plot.x1 - 8.0, x_arrow_y - 4.0));
    x_head.line_to((pb.plot.x1 - 8.0, x_arrow_y + 4.0));
    x_head.close_path();
    s.push(Prim::Path {
        path: x_head,
        fill: Some(colors.x_axis_text),
        stroke: None,
    });

    // Vertical Y arrow: bottom-left -> top-left
    let mut y_line = BezPath::new();
    if is_hand {
        sketch_line(&mut y_line, (y_arrow_x, pb.plot.y1), (y_arrow_x, pb.plot.y0 + 4.0), &mut rng);
    } else {
        y_line.move_to((y_arrow_x, pb.plot.y1));
        y_line.line_to((y_arrow_x, pb.plot.y0 + 4.0));
    }
    s.push(Prim::Path {
        path: y_line,
        fill: None,
        stroke: Some(ay_stroke),
    });
    let mut y_head = BezPath::new();
    y_head.move_to((y_arrow_x, pb.plot.y0));
    y_head.line_to((y_arrow_x - 4.0, pb.plot.y0 + 8.0));
    y_head.line_to((y_arrow_x + 4.0, pb.plot.y0 + 8.0));
    y_head.close_path();
    s.push(Prim::Path {
        path: y_head,
        fill: Some(colors.y_axis_text),
        stroke: None,
    });

    // 6. X-axis labels.
    if let Some(ax) = &m.x_axis {
        let cx1 = if ax.second.is_some() {
            (pb.plot.x0 + pb.xm) * 0.5
        } else {
            pb.xm
        };
        s.push(Prim::Text {
            center: Point::new(cx1, pb.x_axis_y),
            text: ax.first.clone(),
            size: pb.x_axis_font_size,
            color: colors.x_axis_text,
            bold: false,
        });
        if let Some(sec) = &ax.second {
            let cx2 = (pb.xm + pb.plot.x1) * 0.5;
            s.push(Prim::Text {
                center: Point::new(cx2, pb.x_axis_y),
                text: sec.clone(),
                size: pb.x_axis_font_size,
                color: colors.x_axis_text,
                bold: false,
            });
        }
    }

    // 7. Y-axis labels (vertical, first letter at bottom).
    if let Some(ay) = &m.y_axis {
        let cy1 = if ay.second.is_some() {
            (pb.ym + pb.plot.y1) * 0.5
        } else {
            pb.ym
        };
        s.push(Prim::RotatedText {
            center: Point::new(pb.y_axis_x, cy1),
            text: ay.first.clone(),
            size: pb.y_axis_font_size,
            color: colors.y_axis_text,
            bold: false,
            angle: -std::f64::consts::FRAC_PI_2,
        });
        if let Some(sec) = &ay.second {
            let cy2 = (pb.plot.y0 + pb.ym) * 0.5;
            s.push(Prim::RotatedText {
                center: Point::new(pb.y_axis_x, cy2),
                text: sec.clone(),
                size: pb.y_axis_font_size,
                color: colors.y_axis_text,
                bold: false,
                angle: -std::f64::consts::FRAC_PI_2,
            });
        }
    }

    // 7. Quadrant labels.
    let has_points = !m.points.is_empty();
    for (i, q) in m.quadrants.iter().enumerate() {
        if let Some(ql) = q {
            let qr = pb.quadrant_rect(i);
            let cy = if has_points {
                qr.y0 + pb.quadrant_text_top_padding + pb.quadrant_font_size * 0.5
            } else {
                qr.center().y
            };
            s.push(Prim::Text {
                center: Point::new(qr.center().x, cy),
                text: ql.text.clone(),
                size: pb.quadrant_font_size,
                color: colors.text[i],
                bold: true,
            });
        }
    }

    // 8. Data points (dots) + labels.
    for p in &m.points {
        let center = pb.to_canvas(p.x, p.y);
        let r = m.effective_radius(p);
        let fill = m
            .effective_color(p)
            .and_then(parse_color)
            .unwrap_or(colors.point_fill);
        let stroke = m
            .effective_stroke_color(p)
            .and_then(parse_color)
            .map(|sc| Stroke {
                color: sc,
                width: m.effective_stroke_width(p).unwrap_or(1.5),
                dash: None,
            })
            .or(if is_neo {
                Some(Stroke {
                    color: colors.external_border,
                    width: 1.5,
                    dash: None,
                })
            } else {
                None
            });
        let pt_path = if is_hand {
            sketch_circle(center, r, &mut rng)
        } else {
            Circle::new(center, r).to_path(0.05)
        };
        s.push(Prim::Path {
            path: pt_path,
            fill: Some(fill),
            stroke,
        });
        s.push(Prim::Text {
            center: Point::new(
                center.x,
                center.y + r + pb.point_text_padding + pb.point_font_size * 0.5,
            ),
            text: p.name.clone(),
            size: pb.point_font_size,
            color: colors.point_text,
            bold: false,
        });
    }

    s
}

fn next_rand(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let bits = ((*seed >> 33) as f64) / (u32::MAX as f64);
    bits * 2.0 - 1.0
}

fn sketch_line(p: &mut BezPath, a: (f64, f64), b: (f64, f64), seed: &mut u64) {
    let steps = 6;
    p.move_to(a);
    for i in 1..steps {
        let t = i as f64 / steps as f64;
        let x = a.0 + (b.0 - a.0) * t + next_rand(seed) * 1.4;
        let y = a.1 + (b.1 - a.1) * t + next_rand(seed) * 1.4;
        p.line_to((x, y));
    }
    p.line_to(b);
}

fn sketch_circle(center: Point, r: f64, seed: &mut u64) -> BezPath {
    let mut p = BezPath::new();
    let n = 16;
    for i in 0..n {
        let ang = (i as f64 / n as f64) * std::f64::consts::TAU;
        let rr = (r + next_rand(seed) * 1.1).max(1.5);
        let pt = (center.x + rr * ang.cos(), center.y + rr * ang.sin());
        if i == 0 {
            p.move_to(pt);
        } else {
            p.line_to(pt);
        }
    }
    p.close_path();
    p
}

/// Computes the outer bounds of a `QuadrantChart` scene.
#[allow(dead_code)]
pub fn scene_bounds(m: &QuadrantChart, cfg: &EffectiveConfig) -> Rect {
    let pb = PlotBox::from_config(m, cfg);
    pb.plot.inflate(40.0, 40.0)
}

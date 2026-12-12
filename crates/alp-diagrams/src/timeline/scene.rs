//! Timeline scene builder: section strip, period boxes, events stacked under (or beside) their
//! period, the time axis with its arrowhead and the dashed connectors, the way Mermaid draws
//! them. Colours come from `alp_render::mermaid_theme`; section `i` uses `cScale[i % 12]`, and
//! without sections every period takes the next colour unless `disableMulticolor` is set.
//! Periods before the first section, which Mermaid does not draw when sections exist, are drawn
//! outlined and dashed.

use super::layout::{label_lines, FONT, LINE, TEXT_W};
use super::model::{Period, Timeline};
use super::syntax::Dir;
use alp_core::layout::{Geometry, SceneContext};
use alp_render::basic_shapes::rounded_rect;
use alp_render::mermaid_theme::{lighten, theme_for, Theme};
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Vec2};

fn text(center: Point, t: &str, size: f64, color: Color, bold: bool) -> Prim {
    Prim::Text {
        center,
        text: t.to_owned(),
        size,
        color,
        bold,
    }
}

fn line(a: Point, b: Point, color: Color, width: f64, dash: Option<(f64, f64)>) -> Prim {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    Prim::Path {
        path: p,
        fill: None,
        stroke: Some(Stroke { color, width, dash }),
    }
}

fn bar(r: Rect, color: Color) -> Prim {
    Prim::Path {
        path: kurbo::Shape::to_path(
            &Rect::new(r.x0, r.center().y - 2.0, r.x1, r.center().y + 2.0),
            0.1,
        ),
        fill: Some(Color(color.0, color.1, color.2, 110)),
        stroke: None,
    }
}

fn arrow(tip: Point, dir: Vec2, color: Color) -> Prim {
    let n = Vec2::new(-dir.y, dir.x);
    let mut p = BezPath::new();
    p.move_to(tip);
    p.line_to(tip - dir * 10.0 + n * 5.0);
    p.line_to(tip - dir * 10.0 - n * 5.0);
    p.close_path();
    Prim::Path {
        path: p,
        fill: Some(color),
        stroke: None,
    }
}

/// How one box is painted.
struct Paint {
    fill: Option<Color>,
    ink: Color,
    edge: Color,
    dashed: bool,
}

fn boxed(scene: &mut Scene, r: Rect, label: &str, bold: bool, p: &Paint, cx: &SceneContext<'_>) {
    scene.push(Prim::Path {
        path: rounded_rect(r, 5.0),
        fill: p.fill,
        stroke: p.dashed.then_some(Stroke {
            color: p.edge,
            width: 1.0,
            dash: Some((4.0, 3.0)),
        }),
    });
    if !p.dashed {
        scene.push(line(
            Point::new(r.x0 + 2.0, r.y1),
            Point::new(r.x1 - 2.0, r.y1),
            p.edge,
            3.0,
            None,
        ));
    }
    match cx.lod {
        Lod::Plain => {}
        Lod::Bars => scene.push(bar(
            Rect::new(r.x0 + 20.0, r.y0, r.x1 - 20.0, r.y1),
            p.ink,
        )),
        Lod::Full => {
            let lines = label_lines(label, (r.width() - 40.0).min(TEXT_W), bold, cx.measurer);
            let h = FONT * LINE;
            let top = r.center().y - h * lines.len() as f64 / 2.0;
            for (k, l) in lines.iter().enumerate() {
                let c = Point::new(r.center().x, top + h * (k as f64 + 0.5));
                scene.push(text(c, l, FONT, p.ink, bold));
            }
        }
    }
}

/// The paint of group colour `i`.
fn paint(theme: &Theme, i: usize, event: bool) -> Paint {
    let c = theme.c_scale[i % 12];
    let fill = if event { lighten(c, 10.0) } else { c };
    let mut ink = theme.c_scale_label[i % 12];
    // Lightening an event box can leave the group's white label on a pale fill: use the text
    // colour when the label would not be readable.
    if event && contrast(fill, ink) < 3.0 {
        ink = theme.text;
    }
    Paint {
        fill: Some(fill),
        ink,
        edge: theme.c_scale_inv[i % 12],
        dashed: false,
    }
}

/// Relative luminance of a colour, 0 (black) to 1 (white).
fn luminance(c: Color) -> f64 {
    let ch = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(c.0) + 0.7152 * ch(c.1) + 0.0722 * ch(c.2)
}

/// WCAG contrast ratio of two colours (1 to 21).
fn contrast(a: Color, b: Color) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn hidden_paint(theme: &Theme) -> Paint {
    Paint {
        fill: None,
        ink: theme.text,
        edge: theme.node_stroke,
        dashed: true,
    }
}

/// Build the scene of `t` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(t: &Timeline, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = theme_for(cx.config.theme(), cx.config.look());
    let mut scene = Scene::new();
    let td = t.dir() == Dir::Td;
    let show = |id| cx.visible.is_none_or(|v| v.contains(&id));
    let has_sections = !t.sections.is_empty();
    let mut ctx = Draw {
        theme: &theme,
        g,
        cx,
        td,
        scene: &mut scene,
    };
    for (k, p) in t.loose.iter().enumerate() {
        let (pa, ea) = if has_sections {
            (hidden_paint(&theme), hidden_paint(&theme))
        } else {
            let i = if t.disable_multicolor { 0 } else { k };
            (paint(&theme, i, false), paint(&theme, i, true))
        };
        ctx.period(p, Vec2::ZERO, &pa, &ea);
    }
    for (si, s) in t.sections.iter().enumerate() {
        let Some(&base) = g.rects.get(&s.eid) else {
            continue;
        };
        let rect = cx.preview.get(&s.eid).copied().unwrap_or(base);
        let shift = Vec2::new(rect.x0 - base.x0, rect.y0 - base.y0);
        if show(s.eid) {
            boxed(ctx.scene, rect, &s.name, true, &paint(&theme, si, false), cx);
        }
        let (pa, ea) = (paint(&theme, si, false), paint(&theme, si, true));
        for p in &s.periods {
            ctx.period(p, shift, &pa, &ea);
        }
    }
    ctx.furniture(t);
    scene
}

struct Draw<'a, 'b> {
    theme: &'a Theme,
    g: &'a Geometry,
    cx: &'a SceneContext<'b>,
    td: bool,
    scene: &'a mut Scene,
}

impl Draw<'_, '_> {
    fn rect_of(&self, id: alp_core::ElementId, shift: Vec2) -> Option<(Rect, Vec2)> {
        let base = *self.g.rects.get(&id)?;
        Some(match self.cx.preview.get(&id) {
            Some(r) => (*r, Vec2::new(r.x0 - base.x0, r.y0 - base.y0)),
            None => (base + shift, shift),
        })
    }

    fn period(&mut self, p: &Period, shift: Vec2, pa: &Paint, ea: &Paint) {
        let Some((r, own)) = self.rect_of(p.eid, shift) else {
            return;
        };
        if self.cx.visible.is_none_or(|v| v.contains(&p.eid)) {
            boxed(self.scene, r, &p.text, true, pa, self.cx);
        }
        // The dashed connector runs behind the events, so it is drawn before them.
        let event_rects: Vec<Rect> = p
            .events
            .iter()
            .filter_map(|e| self.rect_of(e.eid, own).map(|(er, _)| er))
            .collect();
        if let (Some(last), true) = (event_rects.last().copied(), self.cx.lod != Lod::Plain) {
            let ink = self.theme.line;
            let (a, b) = if self.td {
                (
                    Point::new(r.x1, r.center().y),
                    Point::new(last.x1 + 15.0, r.center().y),
                )
            } else {
                (
                    Point::new(r.center().x, r.y1),
                    Point::new(r.center().x, last.y1 + 15.0),
                )
            };
            self.scene.push(line(a, b, ink, 2.0, Some((5.0, 5.0))));
        }
        for e in &p.events {
            let Some((er, _)) = self.rect_of(e.eid, own) else {
                continue;
            };
            if self.cx.visible.is_none_or(|v| v.contains(&e.eid)) {
                boxed(self.scene, er, &e.text, false, ea, self.cx);
            }
        }
    }

    /// The time axis with its arrowhead, and the title above everything.
    fn furniture(&mut self, t: &Timeline) {
        let rects: Vec<Rect> = t
            .all_periods()
            .filter_map(|(_, _, p)| self.g.rects.get(&p.eid).copied())
            .collect();
        let all: Vec<Rect> = self.g.rects.values().copied().collect();
        let (Some(first), Some(all_first)) = (rects.first(), all.first()) else {
            return;
        };
        let per = rects.iter().skip(1).fold(*first, |a, r| a.union(*r));
        let bounds = all.iter().skip(1).fold(*all_first, |a, r| a.union(*r));
        if self.cx.lod != Lod::Plain {
            let ink = self.theme.line;
            let (a, b, dir) = if self.td {
                let x = per.x1 + 25.0;
                (
                    Point::new(x, per.y0 - 20.0),
                    Point::new(x, per.y1 + 30.0),
                    Vec2::new(0.0, 1.0),
                )
            } else {
                let y = per.y1 + 25.0;
                (
                    Point::new(per.x0 - 20.0, y),
                    Point::new(per.x1 + 30.0, y),
                    Vec2::new(1.0, 0.0),
                )
            };
            self.scene.push(line(a, b, ink, 3.0, None));
            self.scene.push(arrow(b + dir * 4.0, dir, ink));
        }
        if let (Some(title), Lod::Full) = (&t.title, self.cx.lod) {
            let c = Point::new(bounds.center().x, bounds.y0 - 40.0);
            self.scene
                .push(text(c, &title.text, FONT + 6.0, self.theme.text, true));
        }
    }
}

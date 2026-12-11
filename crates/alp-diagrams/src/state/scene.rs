//! State diagram scene builder (`DiagramKind::build_scene`): model plus geometry in, drawable
//! primitives out. The same scene feeds the canvas and the SVG export. Colours come from the
//! Mermaid theme tables in `alp-render`, never from literals here.

use super::derive::Elem;
use super::layout::{state_text, EDGE_FONT, FONT, LINE, NOTE_FONT, TITLE_FONT};
use super::model::{ScopeId, StateDiagram, Stereo, StmtKind, ROOT};
use alp_core::layout::{Geometry, SceneContext};
use alp_core::ElementId;
use alp_mermaid_common::text::display_text;
use alp_render::basic_shapes as shapes;
use alp_render::edge::{edge_prims, Marker};
use alp_render::mermaid_theme::{parse_css, theme_for, Css, Theme};
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{Point, Rect, Shape, Size};
use std::collections::HashMap;

fn text_prims(text: &str, center: Point, size: f64, color: Color, bold: bool) -> Vec<Prim> {
    let lines: Vec<&str> = text.split('\n').collect();
    let h = size * LINE;
    let top = center.y - h * lines.len() as f64 / 2.0;
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.is_empty())
        .map(|(i, l)| Prim::Text { center: Point::new(center.x, top + h * (i as f64 + 0.5)), text: (*l).to_string(), size, color, bold })
        .collect()
}

fn label_bar(rect: Rect, color: Color) -> Prim {
    Prim::Path {
        path: Rect::new(rect.x0, rect.center().y - 2.0, rect.x1, rect.center().y + 2.0).to_path(0.1),
        fill: Some(Color(color.0, color.1, color.2, 110)),
        stroke: None,
    }
}

/// Size, colour and weight of a text.
#[derive(Clone, Copy)]
struct Ink {
    size: f64,
    color: Color,
    bold: bool,
}

fn ink(size: f64, color: Color, bold: bool) -> Ink {
    Ink { size, color, bold }
}

/// Text at `center`, or a grey bar standing for it when zoomed out.
fn label(scene: &mut Scene, text: &str, center: Point, ink: Ink, max_w: f64, lod: Lod) {
    let Ink { size, color, bold } = ink;
    match lod {
        Lod::Full => text_prims(text, center, size, color, bold).into_iter().for_each(|p| scene.push(p)),
        Lod::Bars => {
            let longest = text.split('\n').map(|l| l.chars().count()).max().unwrap_or(0);
            let w = (longest as f64 * size * 0.55).min(max_w).max(6.0);
            scene.push(label_bar(Rect::from_center_size(center, Size::new(w, 4.0)), color));
        }
        Lod::Plain => {}
    }
}

/// The `classDef` and `style` statements of the diagram, merged per state.
struct Styles {
    defs: Vec<(Vec<String>, Css)>,
    style: HashMap<String, Css>,
}

impl Styles {
    fn new(m: &StateDiagram) -> Styles {
        let mut s = Styles { defs: Vec::new(), style: HashMap::new() };
        for (sid, sc) in m.scopes.iter().enumerate() {
            if !m.d.scopes.get(sid).is_some_and(|i| i.reachable) {
                continue;
            }
            for st in &sc.stmts {
                match &st.kind {
                    StmtKind::ClassDef { names, css } => s.defs.push((names.clone(), parse_css(css))),
                    StmtKind::Style { target, css } => s.style.entry(target.clone()).or_default().merge(&parse_css(css)),
                    _ => {}
                }
            }
        }
        s
    }

    fn css_for(&self, name: &str, classes: &[String]) -> Css {
        let mut css = Css::default();
        for (names, c) in &self.defs {
            if names.iter().any(|n| n == "default") {
                css.merge(c);
            }
        }
        for class in classes {
            for (names, c) in &self.defs {
                if names.contains(class) {
                    css.merge(c);
                }
            }
        }
        if let Some(c) = self.style.get(name) {
            css.merge(c);
        }
        css
    }
}

fn scope_depth(m: &StateDiagram, mut sid: ScopeId) -> usize {
    let mut d = 0;
    while sid != ROOT && d <= m.scopes.len() {
        sid = m.d.scopes.get(sid).map_or(ROOT, |i| i.parent);
        d += 1;
    }
    d
}

fn midpoint(route: &[Point]) -> Point {
    let total: f64 = route.windows(2).map(|w| (w[1] - w[0]).hypot()).sum();
    let mut left = total / 2.0;
    for w in route.windows(2) {
        let l = (w[1] - w[0]).hypot();
        if l >= left && l > 0.0 {
            return w[0] + (w[1] - w[0]) * (left / l);
        }
        left -= l;
    }
    route.get(route.len() / 2).copied().unwrap_or(Point::ORIGIN)
}

fn boundary(r: Rect, toward: Point) -> Point {
    let c = r.center();
    let d = toward - c;
    if d.hypot() < 1e-9 {
        return c;
    }
    let sx = if d.x.abs() > 1e-9 { (r.width() / 2.0) / d.x.abs() } else { f64::INFINITY };
    let sy = if d.y.abs() > 1e-9 { (r.height() / 2.0) / d.y.abs() } else { f64::INFINITY };
    c + d * sx.min(sy).min(1.0)
}

struct Cx<'a, 'b> {
    m: &'a StateDiagram,
    g: &'a Geometry,
    cx: &'a SceneContext<'b>,
    theme: Theme,
    styles: Styles,
}

impl Cx<'_, '_> {
    fn visible(&self, id: ElementId) -> bool {
        self.cx.visible.is_none_or(|v| v.contains(&id))
    }

    fn rect(&self, id: ElementId) -> Option<Rect> {
        self.cx.preview.get(&id).or_else(|| self.g.rects.get(&id)).copied()
    }

    fn stroke(&self, css: &Css, base: Color) -> Option<Stroke> {
        css.stroke.or(Some(base)).map(|color| Stroke { color, width: css.stroke_width.unwrap_or(self.theme.stroke_width), dash: css.dash })
    }
}

/// Build the scene of `m` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(m: &StateDiagram, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let c = Cx { m, g, cx, theme: theme_for(cx.config.theme(), cx.config.look()), styles: Styles::new(m) };
    let mut scene = Scene::new();
    // Containers first, outermost first.
    let mut conts: Vec<(usize, &Elem, ElementId)> = Vec::new();
    for (id, e) in &m.d.elems {
        match e {
            Elem::State(n) if m.d.states[n].composite.is_some() => conts.push((scope_depth(m, m.d.states[n].home), e, *id)),
            Elem::Region(sc) => conts.push((scope_depth(m, *sc), e, *id)),
            _ => {}
        }
    }
    conts.sort_by_key(|(d, _, _)| *d);
    for (_, e, id) in conts {
        if let (true, Some(r)) = (c.visible(id), c.rect(id)) {
            container(&mut scene, &c, e, r);
        }
    }
    let mut labels: Vec<Prim> = Vec::new();
    for ((id, e), r) in m.d.elems.iter().zip(&m.d.refs) {
        if let (Elem::Trans(sc, i), true) = (e, c.visible(*id)) {
            transition(&mut scene, &mut labels, &c, *id, (*sc, *i), r.ends);
        }
    }
    for (id, e) in &m.d.elems {
        if !c.visible(*id) {
            continue;
        }
        let Some(r) = c.rect(*id) else { continue };
        match e {
            Elem::State(n) if m.d.states[n].composite.is_none() => state(&mut scene, &c, n, r),
            Elem::Start(_) => mark(&mut scene, &c, r, false),
            Elem::End(_) => mark(&mut scene, &c, r, true),
            Elem::Note(sc, i) => note(&mut scene, &c, (*sc, *i), r),
            _ => {}
        }
    }
    for p in labels {
        scene.push(p);
    }
    scene
}

fn container(scene: &mut Scene, c: &Cx<'_, '_>, e: &Elem, r: Rect) {
    let t = &c.theme;
    match e {
        Elem::State(n) => {
            let info = &c.m.d.states[n];
            let css = c.styles.css_for(n, &info.classes);
            scene.push(Prim::Path {
                path: shapes::rounded_rect(r, 5.0),
                fill: css.fill.or(Some(t.composite_bg)),
                stroke: c.stroke(&css, t.cluster_stroke),
            });
            if c.cx.lod == Lod::Plain {
                return;
            }
            let (_, text) = state_text(n, &info.descs);
            let h = c.cx.measurer.measure(&text, TITLE_FONT, true).height + 14.0;
            let bar = Rect::new(r.x0, r.y0, r.x1, (r.y0 + h).min(r.y1));
            scene.push(Prim::Path { path: bar.to_path(0.1), fill: Some(t.composite_title_bg), stroke: None });
            let color = css.color.or(Some(t.text)).unwrap_or(t.text);
            label(scene, &text, bar.center(), ink(TITLE_FONT, color, true), bar.width() - 8.0, c.cx.lod);
        }
        _ => {
            // A concurrency region: a dashed outline.
            scene.push(Prim::Path {
                path: r.to_path(0.1),
                fill: None,
                stroke: Some(Stroke { color: t.cluster_stroke, width: 1.0, dash: Some((6.0, 4.0)) }),
            });
        }
    }
}

fn transition(scene: &mut Scene, labels: &mut Vec<Prim>, c: &Cx<'_, '_>, id: ElementId, loc: (ScopeId, usize), ends: Option<(ElementId, ElementId)>) {
    let StmtKind::Trans(t) = &c.m.scopes[loc.0].stmts[loc.1].kind else { return };
    let th = &c.theme;
    let route = edge_route(c, id, ends);
    if route.len() < 2 {
        return;
    }
    let stroke = Stroke { color: th.line, width: th.edge_width, dash: None };
    if c.cx.lod == Lod::Plain {
        scene.push(Prim::Path { path: alp_render::edge::rounded_polyline(&route, 0.0), fill: None, stroke: Some(Stroke { width: 1.0, ..stroke }) });
        return;
    }
    for p in edge_prims(&route, stroke, Marker::None, Marker::Arrow, 5.0, th.label_bg) {
        scene.push(p);
    }
    if let Some(l) = t.label.as_deref().filter(|l| !l.is_empty()) {
        let at = c.g.label_pos.get(&id).copied().unwrap_or_else(|| midpoint(&route));
        let text = display_text(l);
        let size = c.cx.measurer.measure(&text, EDGE_FONT, false);
        let r = Rect::from_center_size(at, Size::new(size.width + 8.0, size.height + 4.0));
        labels.push(Prim::Path { path: r.to_path(0.1), fill: Some(th.label_bg), stroke: None });
        let mut tmp = Scene::new();
        label(&mut tmp, &text, at, ink(EDGE_FONT, th.text, false), r.width(), c.cx.lod);
        labels.extend(tmp.prims);
    }
}

/// The laid-out route, or a straight line between the end rectangles while one is dragged.
fn edge_route(c: &Cx<'_, '_>, id: ElementId, ends: Option<(ElementId, ElementId)>) -> Vec<Point> {
    let Some((a, b)) = ends else { return Vec::new() };
    if !(c.cx.preview.contains_key(&a) || c.cx.preview.contains_key(&b)) {
        if let Some(r) = c.g.routes.get(&id).filter(|r| r.len() >= 2) {
            return r.clone();
        }
    }
    match (c.rect(a), c.rect(b)) {
        (Some(ra), Some(rb)) if a != b => vec![boundary(ra, rb.center()), boundary(rb, ra.center())],
        (Some(ra), _) if a == b => {
            let (x, y) = (ra.x1, ra.center().y);
            vec![Point::new(x, y - 8.0), Point::new(x + 24.0, y - 8.0), Point::new(x + 24.0, y + 8.0), Point::new(x, y + 8.0)]
        }
        _ => Vec::new(),
    }
}

fn mark(scene: &mut Scene, c: &Cx<'_, '_>, r: Rect, end: bool) {
    let t = &c.theme;
    let radius = r.width().min(r.height()) / 2.0;
    if c.cx.lod == Lod::Plain {
        scene.push(Prim::Path { path: r.to_path(0.1), fill: Some(t.special_state), stroke: None });
    } else if end {
        let stroke = Stroke { color: t.special_state, width: t.stroke_width, dash: None };
        for p in shapes::bullseye(r.center(), radius, stroke, t.special_state, t.inner_end) {
            scene.push(p);
        }
    } else {
        scene.push(Prim::Path { path: shapes::circle(r.center(), radius), fill: Some(t.special_state), stroke: None });
    }
}

fn state(scene: &mut Scene, c: &Cx<'_, '_>, name: &str, r: Rect) {
    let t = &c.theme;
    let info = &c.m.d.states[name];
    let css = c.styles.css_for(name, &info.classes);
    let fill = css.fill.or(Some(t.node_fill));
    let stroke = c.stroke(&css, t.node_stroke);
    let lod = c.cx.lod;
    match info.stereo {
        _ if lod == Lod::Plain => scene.push(Prim::Path { path: r.to_path(0.1), fill, stroke }),
        Some(Stereo::Fork | Stereo::Join) => scene.push(Prim::Path { path: shapes::bar(r), fill: Some(t.line), stroke: None }),
        Some(Stereo::Choice) => scene.push(Prim::Path { path: shapes::diamond(r), fill, stroke }),
        None => {
            scene.push(Prim::Path { path: shapes::rounded_rect(r, 8.0), fill, stroke });
            let color = css.color.or(Some(t.text)).unwrap_or(t.text);
            let (title, body) = state_text(name, &info.descs);
            match title {
                None => label(scene, &body, r.center(), ink(FONT, color, false), r.width() - 16.0, lod),
                Some(title) => {
                    let th = c.cx.measurer.measure(&title, FONT, true).height + 12.0;
                    let y = r.y0 + th;
                    label(scene, &title, Point::new(r.center().x, r.y0 + th / 2.0 + 2.0), ink(FONT, color, true), r.width() - 16.0, lod);
                    if let Some(s) = stroke {
                        let mut p = kurbo::BezPath::new();
                        p.move_to((r.x0, y));
                        p.line_to((r.x1, y));
                        scene.push(Prim::Path { path: p, fill: None, stroke: Some(Stroke { dash: None, ..s }) });
                    }
                    let rest = Rect::new(r.x0, y, r.x1, r.y1);
                    label(scene, &body, rest.center(), ink(FONT, color, false), r.width() - 16.0, lod);
                }
            }
        }
    }
}

fn note(scene: &mut Scene, c: &Cx<'_, '_>, loc: (ScopeId, usize), r: Rect) {
    let StmtKind::Note(n) = &c.m.scopes[loc.0].stmts[loc.1].kind else { return };
    let t = &c.theme;
    let stroke = Stroke { color: t.note_stroke, width: t.stroke_width, dash: None };
    // The dashed tie to the annotated state.
    if let Some(tr) = c.m.d.states.get(&n.target).and_then(|s| c.rect(s.eid)) {
        let mut p = kurbo::BezPath::new();
        p.move_to(boundary(r, tr.center()));
        p.line_to(boundary(tr, r.center()));
        scene.push(Prim::Path { path: p, fill: None, stroke: Some(Stroke { dash: Some((4.0, 3.0)), width: 1.0, ..stroke }) });
    }
    if c.cx.lod == Lod::Plain {
        scene.push(Prim::Path { path: r.to_path(0.1), fill: Some(t.note_fill), stroke: Some(stroke) });
        return;
    }
    for p in shapes::note(r, 8.0, t.note_fill, stroke) {
        scene.push(p);
    }
    let text = display_text(&n.text);
    label(scene, &text, r.center(), ink(NOTE_FONT, t.note_text, false), r.width() - 12.0, c.cx.lod);
}

//! Gantt scene builder (`DiagramKind::build_scene`): section bands, excluded days, the time axis
//! with its grid, task bars, milestones, vertical markers, dependency arrows, labels and the
//! rule chips, in Mermaid's colours.

use super::axis::{axis_ticks, d3_format, parse_tick_interval, weekday_number};
use super::compile::excluded_runs;
use super::dates::{end_of_day, start_of_day};
use super::layout::{layout, Layout};
use super::model::{ref_ids, Gantt, Item, SettingKind, Task};
use alp_core::layout::{Geometry, SceneContext};
use alp_mermaid_common::text::display_text;
use alp_render::bands::{axis_prims, Axis, AxisDir, AxisStyle, Tick};
use alp_render::basic_shapes::{bar, diamond, rounded_rect};
use alp_render::mermaid_theme::{GanttColors, Theme};
use alp_render::text::TextMeasurer;
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect};

/// Text size of titles and labels.
const TITLE_FONT: f64 = 18.0;
const SECTION_FONT: f64 = 11.0;

fn fill_rect(r: Rect, color: Color) -> Prim {
    Prim::Path { path: bar(r), fill: Some(color), stroke: None }
}

fn text(center: Point, s: &str, size: f64, color: Color, bold: bool) -> Prim {
    Prim::Text { center, text: s.to_owned(), size, color, bold }
}

/// `(fill, stroke, stroke width)` of a task by its tags, like Mermaid's CSS classes.
fn task_colors(t: &Task, c: &GanttColors) -> (Color, Color, f64) {
    let (active, done, crit) = (t.has_tag("active"), t.has_tag("done"), t.has_tag("crit"));
    match (active, done, crit) {
        (true, _, true) => (c.active_bkg, c.crit_border, 2.0),
        (true, _, false) => (c.active_bkg, c.active_border, 1.0),
        (false, true, true) => (c.done_bkg, c.crit_border, 2.0),
        (false, true, false) => (c.done_bkg, c.done_border, 2.0),
        (false, false, true) => (c.crit_bkg, c.crit_border, 2.0),
        _ => (c.task_bkg, c.task_border, 1.0),
    }
}

/// The axis label format: the statement, the config, `%d` for `dateFormat D`, else the ISO date.
fn axis_format(g: &Gantt) -> String {
    if let Some(s) = g.setting(SettingKind::AxisFormat) {
        return s.value.clone();
    }
    if g.date_format().trim() == "D" {
        return "%d".to_owned();
    }
    g.cfg.axis_format.clone().unwrap_or_else(|| "%Y-%m-%d".to_owned())
}

/// The week start for week ticks: the `weekday` statement, the config, else Sunday.
fn week_start(g: &Gantt) -> u32 {
    let name = g.setting(SettingKind::Weekday).map(|s| s.value.clone()).or_else(|| g.cfg.weekday.clone());
    name.and_then(|n| weekday_number(&n.to_lowercase())).unwrap_or(7)
}

/// The section category (index among distinct section names) of each row.
fn categories(g: &Gantt, lay: &Layout) -> Vec<usize> {
    let mut names: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for row in &lay.rows {
        let name = match row.section.map(|i| &g.items[i]) {
            Some(Item::Section(s)) => s.name.clone(),
            _ => String::new(),
        };
        let k = names.iter().position(|n| *n == name).unwrap_or_else(|| {
            names.push(name);
            names.len() - 1
        });
        out.push(k);
    }
    out
}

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

fn contrast(a: Color, b: Color) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// `ink` when it reads on `bg` (contrast of at least 3), else black or white, whichever reads better.
fn readable_on(ink: Color, bg: Color) -> Color {
    if contrast(ink, bg) >= 3.0 {
        return ink;
    }
    let (black, white) = (Color(0, 0, 0, 255), Color(255, 255, 255, 255));
    if contrast(black, bg) >= contrast(white, bg) {
        black
    } else {
        white
    }
}

pub fn build_scene(g: &Gantt, geometry: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th: Theme = cx.theme();
    let gc = th.gantt;
    let lay = layout(g);
    let full = cx.lod == Lod::Full;
    let mut scene = Scene::new();
    let right_edge = lay.width - g.cfg.right_padding / 2.0;
    // Section bands.
    let cats = categories(g, &lay);
    for (r, k) in cats.iter().enumerate() {
        let color = match k % g.cfg.section_styles.max(1) {
            0 => gc.section_bkg,
            1 | 3 => gc.alt_section_bkg,
            _ => gc.section_bkg2,
        };
        scene.push(fill_rect(Rect::new(0.0, lay.row_y(r) - 2.0, right_edge, lay.row_y(r) - 2.0 + lay.gap), color));
    }
    if let Some((lo, hi)) = lay.domain {
        for (a, b) in excluded_runs(g, &lay.compiled, lo, hi) {
            let (x0, x1) = (lay.x_of(start_of_day(a)), lay.x_of(end_of_day(b)));
            scene.push(fill_rect(Rect::new(x0, g.cfg.grid_start, x1.max(x0 + 1.0), lay.axis_y), gc.exclude_bkg));
        }
        let custom = g
            .setting(SettingKind::TickInterval)
            .map(|s| s.value.clone())
            .or_else(|| g.cfg.tick_interval.clone())
            .and_then(|v| parse_tick_interval(&v, week_start(g)));
        let fmt = axis_format(g);
        let ticks: Vec<Tick> = axis_ticks(lo, hi, custom)
            .into_iter()
            .map(|t| Tick { pos: lay.x_of(t), label: full.then(|| d3_format(t, &fmt)), major: true })
            .collect();
        let mut style = AxisStyle::from_theme(&th);
        style.grid = gc.grid;
        let axis = Axis { dir: AxisDir::Horizontal, cross: lay.axis_y, from: lay.left, to: lay.left + super::layout::PLOT_W, grid_to: Some(g.cfg.grid_start) };
        scene.prims.extend(axis_prims(&axis, &ticks, &style, cx.measurer));
    }
    dependency_arrows(g, &lay, &th, &mut scene);
    let preview = |id| cx.preview.get(&id).or_else(|| geometry.rects.get(&id)).or_else(|| lay.geom.rects.get(&id)).copied();
    let draw = Draw { g, lay: &lay, th: &th, full, m: cx.measurer };
    for item in &g.items {
        match item {
            Item::Task(t) => {
                let Some(r) = preview(t.eid) else { continue };
                task_prims(&draw, t, r, &mut scene);
            }
            Item::Setting(s) if matches!(s.kind, SettingKind::Excludes | SettingKind::Includes) => {
                let Some(r) = preview(s.eid) else { continue };
                scene.push(Prim::Path { path: rounded_rect(r, 4.0), fill: Some(th.cluster_fill), stroke: Some(Stroke { color: th.cluster_stroke, width: 1.0, dash: None }) });
                if full {
                    scene.push(text(r.center(), &display_text(&format!("{} {}", s.kind.keyword(), s.value)), 11.0, th.text, false));
                }
            }
            _ => {}
        }
    }
    today_line(g, &lay, &th, &mut scene);
    if full {
        for (i, item) in g.items.iter().enumerate() {
            if let (Item::Section(s), Some((a, b))) = (item, lay.section_rows.get(&i)) {
                let w = cx.measurer.measure(&s.name, SECTION_FONT, false).width;
                let y = lay.row_y(*a) + (*b - *a) as f64 * lay.gap / 2.0 - 2.0;
                // The label sits on the section's band: keep it readable on any theme's band colour.
                let band = match cats[*a] % g.cfg.section_styles.max(1) {
                    0 => gc.section_bkg,
                    1 | 3 => gc.alt_section_bkg,
                    _ => gc.section_bkg2,
                };
                let ink = readable_on(th.text, band);
                scene.push(text(Point::new(10.0 + w / 2.0, y), &display_text(&s.name), SECTION_FONT, ink, false));
            }
        }
        if let Some(t) = g.setting(SettingKind::Title) {
            scene.push(text(Point::new(lay.width / 2.0, 25.0), &display_text(&t.value), TITLE_FONT, th.title, false));
        }
    }
    scene
}

/// Mermaid's today marker: a vertical line at the current instant when it falls inside the time
/// scale. `todayMarker off` hides it; any other value is CSS such as `stroke-width:5px,stroke:green`
/// (the width and a `#hex` or named colour are read).
fn today_line(g: &Gantt, lay: &Layout, th: &Theme, scene: &mut Scene) {
    let css = g.setting(SettingKind::TodayMarker).map(|s| s.value.trim());
    if css.is_some_and(|v| v.eq_ignore_ascii_case("off")) {
        return;
    }
    let Some((lo, hi)) = lay.domain else { return };
    let now = g.today.unwrap_or_else(super::dates::now_ms);
    if now <= lo || now >= hi {
        return;
    }
    let (mut width, mut color) = (2.0, th.gantt.today_line);
    for part in css.unwrap_or("").split([',', ';']) {
        let Some((k, v)) = part.split_once(':') else { continue };
        let v = v.trim().trim_end_matches("!important").trim();
        match k.trim() {
            "stroke-width" => {
                if let Ok(w) = v.trim_end_matches("px").trim().parse::<f64>() {
                    width = w.clamp(0.5, 20.0);
                }
            }
            "stroke" => {
                if let Some(c) = alp_render::mermaid_theme::parse_color(v) {
                    color = c;
                }
            }
            _ => {}
        }
    }
    let x = lay.x_of(now);
    let mut path = BezPath::new();
    path.move_to((x, g.cfg.grid_start));
    path.line_to((x, lay.axis_y));
    scene.push(Prim::Path { path, fill: None, stroke: Some(Stroke { color, width, dash: None }) });
}

/// What drawing a task needs besides the task itself.
struct Draw<'a> {
    g: &'a Gantt,
    lay: &'a Layout,
    th: &'a Theme,
    full: bool,
    m: &'a dyn TextMeasurer,
}

fn task_prims(d: &Draw<'_>, t: &Task, r: Rect, scene: &mut Scene) {
    let (g, lay, gc) = (d.g, d.lay, &d.th.gantt);
    if t.has_tag("vert") {
        let mid = r.center().x;
        let line = Rect::new(mid - 0.04 * lay.bar_h, r.y0, mid + 0.04 * lay.bar_h, r.y1);
        scene.push(fill_rect(line, gc.vert_line));
        if d.full {
            let y = g.cfg.grid_start + lay.rows.len() as f64 * lay.gap + 60.0;
            scene.push(text(Point::new(mid, y), &display_text(&t.name), g.cfg.font_size, gc.task_text_outside, false));
        }
        return;
    }
    let (fill, stroke, width) = task_colors(t, gc);
    let stroke = Some(Stroke { color: stroke, width, dash: None });
    let path = if t.has_tag("milestone") { diamond(r) } else { rounded_rect(r, 3.0) };
    scene.push(Prim::Path { path, fill: Some(fill), stroke });
    if !d.full {
        return;
    }
    let label = display_text(&t.name);
    let tw = d.m.measure(&label, g.cfg.font_size, false).width;
    let dark = t.has_tag("done") || t.has_tag("active") || t.has_tag("crit");
    let (cx, color) = if tw <= r.width() {
        let ink = if dark { gc.task_text_dark } else { gc.task_text };
        (r.center().x, readable_task_text(ink, fill))
    } else if r.x1 + tw + 1.5 * g.cfg.left_padding > lay.width {
        (r.x0 - 5.0 - tw / 2.0, gc.task_text_outside)
    } else {
        (r.x1 + 5.0 + tw / 2.0, gc.task_text_outside)
    };
    scene.push(text(Point::new(cx, r.center().y), &label, g.cfg.font_size, color, false));
}

/// Normal-sized task text needs a 4.5:1 contrast ratio against its bar.
fn readable_task_text(ink: Color, fill: Color) -> Color {
    if contrast(ink, fill) >= 4.5 {
        ink
    } else {
        let black = Color(0, 0, 0, 255);
        let white = Color(255, 255, 255, 255);
        if contrast(black, fill) >= contrast(white, fill) { black } else { white }
    }
}

/// A thin elbow arrow from the end of each task a task follows (`after`) to its start.
fn dependency_arrows(g: &Gantt, lay: &Layout, th: &Theme, scene: &mut Scene) {
    let stroke = Stroke { color: th.line, width: 1.0, dash: None };
    for (i, item) in g.items.iter().enumerate() {
        let Item::Task(t) = item else { continue };
        let Some(s) = &t.start else { continue };
        let Some(ids) = ref_ids(&s.text, "after") else { continue };
        let Some(to) = lay.geom.rects.get(&t.eid) else { continue };
        for (id, _) in ids {
            let Some(&k) = lay.compiled.by_id.get(id) else { continue };
            let Some(from_item) = lay.compiled.tasks.get(k).map(|c| c.item) else { continue };
            let Some(Item::Task(p)) = g.items.get(from_item) else { continue };
            if from_item == i || p.has_tag("vert") {
                continue;
            }
            let Some(from) = lay.geom.rects.get(&p.eid) else { continue };
            if to.y0 <= from.y0 {
                continue;
            }
            let (x1, y1) = (from.x1 - 3.0, from.y1);
            let (x2, y2) = (to.x0, to.center().y);
            let mut path = BezPath::new();
            path.move_to((x1, y1));
            path.line_to((x1, y2));
            path.line_to((x2 - 4.0, y2));
            scene.push(Prim::Path { path, fill: None, stroke: Some(stroke) });
            let mut head = BezPath::new();
            head.move_to((x2, y2));
            head.line_to((x2 - 5.0, y2 - 3.0));
            head.line_to((x2 - 5.0, y2 + 3.0));
            head.close_path();
            scene.push(Prim::Path { path: head, fill: Some(th.line), stroke: None });
        }
    }
}

#[cfg(test)]
mod contrast_tests {
    use super::*;
    use alp_render::text::ApproxMeasurer;

    #[test]
    fn task_labels_inside_bars_are_readable_in_each_theme() {
        let g = super::super::tests::parse_ok("gantt\n dateFormat YYYY-MM-DD\n Task: 2024-01-01, 10d\n Active: active, 2024-01-01, 10d\n Done: done, 2024-01-01, 10d\n Critical: crit, 2024-01-01, 10d\n");
        let lay = layout(&g);
        for theme in ["default", "dark", "forest", "neutral"] {
            let th = alp_render::mermaid_theme::theme_for(theme, "classic");
            let draw = Draw { g: &g, lay: &lay, th: &th, full: true, m: &ApproxMeasurer };
            for task in g.items.iter().filter_map(|item| match item { Item::Task(t) => Some(t), _ => None }) {
                let mut scene = Scene::new();
                task_prims(&draw, task, Rect::new(0.0, 0.0, 500.0, 20.0), &mut scene);
                let (fill, _, _) = task_colors(task, &th.gantt);
                let ink = scene.prims.iter().find_map(|p| match p { Prim::Text { color, .. } => Some(*color), _ => None }).expect("task label");
                assert!(contrast(ink, fill) >= 4.5, "{theme}: {ink:?} on {fill:?}");
            }
        }
    }
}

#[cfg(test)]
mod today_tests {
    use super::*;

    fn line_of(src: &str) -> Option<(f64, f64, Color)> {
        let g = super::super::tests::parse_ok(src);
        let lay = layout(&g);
        let th = alp_render::mermaid_theme::theme_for("default", "classic");
        let mut scene = Scene::new();
        today_line(&g, &lay, &th, &mut scene);
        scene.prims.iter().find_map(|p| match p {
            Prim::Path { stroke: Some(s), fill: None, .. } => Some((lay.x_of(g.today_ms()), s.width, s.color)),
            _ => None,
        })
    }

    const IN: &str = "gantt\n dateFormat YYYY-MM-DD\n A: 2030-06-01, 30d\n";

    #[test]
    fn the_today_line_is_drawn_inside_the_scale_only() {
        let (_, width, color) = line_of(IN).expect("a today line");
        assert_eq!(width, 2.0);
        assert_eq!(color, alp_render::mermaid_theme::theme_for("default", "classic").gantt.today_line);
        // Today (2030-06-15) is outside this chart.
        assert!(line_of("gantt\n dateFormat YYYY-MM-DD\n A: 2030-01-01, 10d\n").is_none());
    }

    #[test]
    fn todaymarker_off_hides_it_and_css_sets_width_and_colour() {
        assert!(line_of(&format!("{IN} todayMarker off\n")).is_none());
        let (_, width, color) = line_of(&format!("{IN} todayMarker stroke-width:5px,stroke:#00ff00\n")).unwrap();
        assert_eq!(width, 5.0);
        assert_eq!(color, Color(0, 255, 0, 255));
    }
}

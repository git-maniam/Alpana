//! Palette, inspector schema, icons and starter templates for Gantt diagrams (spec §12.9,
//! §7.4, §7.5).

use alp_core::kind::Template;
use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem, PaletteSection};
use alp_render::basic_shapes::diamond;
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape};

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn add(id: &str, name: &str, hint: &str, kind: &str, props: Vec<(String, PropValue)>, aliases: &[&str]) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: aliases.iter().map(|a| (*a).to_owned()).collect(),
        syntax_hint: hint.to_owned(),
        icon_shape: id.to_owned(),
        action: PaletteAction::AddElement { kind: ElementKind::new(kind), props },
    }
}

fn p(k: &str, v: PropValue) -> (String, PropValue) {
    (k.to_owned(), v)
}

/// The Gantt palette: Chart (section, task, critical task, milestone, marker), Links (dependency)
/// and Rules (exclusion).
pub fn palette() -> Palette {
    let chart = PaletteSection {
        title: "Chart".to_owned(),
        items: vec![
            add("section:plain", "Section", "section Name", "section", vec![p("label", s("New section"))], &["group"]),
            add("task:plain", "Task", "Task :id, start, 3d", "task", vec![p("label", s("New task"))], &["bar"]),
            add("task:crit", "Critical task", "Task :crit, id, start, 3d", "task", vec![p("label", s("Critical task")), p("crit", PropValue::Bool(true))], &["critical"]),
            add("task:milestone", "Milestone", "Name :milestone, id, start, 0d", "task", vec![p("label", s("Milestone")), p("milestone", PropValue::Bool(true))], &["diamond"]),
            add("task:vert", "Vertical marker", "Name :vert, id, start, 1d", "task", vec![p("label", s("Marker")), p("vert", PropValue::Bool(true))], &["line", "deadline"]),
        ],
    };
    let links = PaletteSection {
        title: "Links".to_owned(),
        items: vec![PaletteItem {
            id: "link:after".to_owned(),
            name: "Dependency (after)".to_owned(),
            aliases: vec!["after".to_owned(), "depends".to_owned()],
            syntax_hint: "Task :after other, 3d".to_owned(),
            icon_shape: "link:after".to_owned(),
            action: PaletteAction::EdgeStyle { props: vec![p("dependency", s("after"))] },
        }],
    };
    let rules = PaletteSection {
        title: "Rules".to_owned(),
        items: vec![add("rule:excludes", "Exclusion rule", "excludes weekends", "rule", vec![p("mode", s("excludes")), p("label", s("weekends"))], &["weekends", "holiday"])],
    };
    Palette { sections: vec![chart, links, rules] }
}

fn field(key: &str, label: &str, ty: FieldType, help: Option<&str>) -> Field {
    Field { key: key.to_owned(), label: label.to_owned(), ty, help: help.map(str::to_owned) }
}

fn section(title: &str, kinds: &[&str], fields: Vec<Field>) -> InspectorSection {
    InspectorSection { title: title.to_owned(), applies_to: kinds.iter().map(|k| ElementKind::new(k)).collect(), fields }
}

fn days(none: bool) -> FieldType {
    let mut v: Vec<(String, String)> = Vec::new();
    if none {
        v.push((String::new(), "(default)".to_owned()));
    }
    for d in ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"] {
        v.push((d.to_owned(), d.to_owned()));
    }
    FieldType::Enum(v)
}

/// The inspector: task, section, rule and diagram sections.
pub fn inspector_schema() -> InspectorSchema {
    let task = section(
        "Task",
        &["task"],
        vec![
            field("label", "Name", FieldType::Text, None),
            field("id", "Id", FieldType::Identifier, Some("Other tasks refer to it with `after` and `until`.")),
            field("done", "Done", FieldType::Bool, None),
            field("active", "Active", FieldType::Bool, None),
            field("crit", "Critical", FieldType::Bool, None),
            field("milestone", "Milestone", FieldType::Bool, None),
            field("vert", "Vertical marker", FieldType::Bool, None),
            field("start", "Start", FieldType::Text, Some("A date in the diagram's date format, or `after id` (several ids: the latest end). Empty: starts when the previous task ends.")),
            field("end", "End", FieldType::Text, Some("A date, a duration (30d, 12h, 2w, 5m, 1M, 1y, ms, s), or `until id`.")),
            field("startDate", "Start date", FieldType::Date, Some("Pick a calendar day; it is written in the diagram's date format.")),
            field("endDate", "End date", FieldType::Date, Some("Pick a calendar day as the end (replaces a duration).")),
        ],
    );
    let sec = section("Section", &["section"], vec![field("label", "Name", FieldType::Text, None)]);
    let rule = section(
        "Rule",
        &["rule"],
        vec![
            field("mode", "Rule", FieldType::Enum(vec![("excludes".to_owned(), "Excludes".to_owned()), ("includes".to_owned(), "Includes".to_owned())]), None),
            field("value", "Days", FieldType::Text, Some("`weekends`, weekday names (sunday), or dates in the date format; separate with commas.")),
        ],
    );
    let diagram = InspectorSection {
        title: "Gantt diagram".to_owned(),
        applies_to: Vec::new(),
        fields: vec![
            field("title", "Title", FieldType::Text, None),
            field("dateFormat", "Date format", FieldType::Text, Some("dayjs tokens, for example YYYY-MM-DD or HH:mm.")),
            field("axisFormat", "Axis format", FieldType::Text, Some("d3 time format, for example %b %d or %H:%M.")),
            field("tickInterval", "Tick interval", FieldType::Text, Some("A count and a unit: 1day, 2week, 1month (also millisecond, second, minute, hour).")),
            field("weekday", "Week starts on", days(true), None),
            field("weekend", "Weekend starts on", FieldType::Enum(vec![("friday".to_owned(), "friday".to_owned()), ("saturday".to_owned(), "saturday".to_owned())]), None),
            field("todayMarker", "Today marker", FieldType::Text, Some("`off` or CSS such as `stroke-width:5px,stroke:green`.")),
            field("inclusiveEndDates", "Inclusive end dates", FieldType::Bool, None),
        ],
    };
    InspectorSchema { sections: vec![task, sec, rule, diagram] }
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "Release plan",
        source: "gantt\n    title Release plan\n    dateFormat YYYY-MM-DD\n    excludes weekends\n    section Build\n        Design :done, des, 2026-01-05, 5d\n        Implement :active, imp, after des, 10d\n    section Ship\n        QA :crit, qa, after imp, 4d\n        Release :milestone, rel, after qa, 0d\n        Code freeze :vert, frz, 2026-01-23, 1d\n",
    },
    Template {
        name: "Two-week sprint",
        source: "gantt\n    title Sprint 12\n    dateFormat YYYY-MM-DD\n    axisFormat %b %d\n    section Work\n        Plan :plan, 2026-03-02, 1d\n        Build :build, after plan, 6d\n        Review :review, after build, 2d\n",
    },
];

/// Starter diagrams for the gallery.
pub fn templates() -> &'static [Template] {
    TEMPLATES
}

// ---- icons ------------------------------------------------------------------------------------

fn ink() -> Color {
    theme_for("default", "classic").line
}

fn path(p: BezPath, dash: Option<(f64, f64)>) -> Prim {
    Prim::Path { path: p, fill: None, stroke: Some(Stroke { color: ink(), width: 1.5, dash }) }
}

fn line(a: Point, b: Point) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    p
}

fn bar(x0: f64, x1: f64, y: f64) -> Prim {
    path(Rect::new(x0, y, x1, y + 7.0).to_path(0.1), None)
}

/// The icon for a palette `icon_shape` (56 x 36 px).
pub fn icon_scene(key: &str) -> Option<Scene> {
    let mut sc = Scene::new();
    match key {
        "section:plain" => {
            sc.push(path(Rect::new(3.0, 4.0, 53.0, 32.0).to_path(0.1), None));
            sc.push(path(line(Point::new(9.0, 9.0), Point::new(22.0, 9.0)), None));
            sc.push(bar(24.0, 46.0, 14.0));
            sc.push(bar(14.0, 34.0, 23.0));
        }
        "task:plain" => sc.push(bar(8.0, 48.0, 14.0)),
        "task:crit" => {
            sc.push(bar(8.0, 48.0, 14.0));
            sc.push(bar(11.0, 45.0, 17.0));
        }
        "task:milestone" => sc.push(path(diamond(Rect::new(19.0, 8.0, 37.0, 26.0)), None)),
        "task:vert" => {
            sc.push(path(line(Point::new(28.0, 3.0), Point::new(28.0, 33.0)), Some((3.0, 2.0))));
            sc.push(bar(6.0, 22.0, 14.0));
        }
        "link:after" => {
            sc.push(bar(4.0, 24.0, 8.0));
            sc.push(bar(30.0, 52.0, 22.0));
            let mut a = BezPath::new();
            a.move_to((21.0, 15.0));
            a.line_to((21.0, 25.5));
            a.line_to((29.0, 25.5));
            sc.push(path(a, None));
        }
        "rule:excludes" => {
            sc.push(path(Rect::new(10.0, 4.0, 46.0, 32.0).to_path(0.1), Some((3.0, 2.0))));
            sc.push(path(line(Point::new(10.0, 32.0), Point::new(46.0, 4.0)), None));
        }
        _ => return None,
    }
    Some(sc)
}

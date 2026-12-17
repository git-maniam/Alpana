//! Architecture: header `architecture-beta`.
//!
//! Official docs: <https://mermaid.js.org/syntax/architecture.html>
//!
//! Code lives in `architecture/`: `syntax` (token shapes of the Langium grammar), `parser` (lossless
//! CST plus the model with every span, and the checks of Mermaid's database), `model`,
//! `serialize`, `layout` and `scene`. The kind is a folder because it passed ADR-0007's
//! 1,500-line mark. Spec: `docs/ENTERPRISE_HLD_SPEC.md` §4 and §8.
//!
//! Supported: (Mermaid 12.3 grammar) `group id(icon)[title] in parent`, `service id(icon)[title]
//! in group` with a pack icon (`aws:arch-amazon-ec2`), a built-in icon (`cloud`) or a text icon
//! (`service x "λ"`), `junction id in group`, edges `a{group}:R <-[label]-> L:b{group}` with every port,
//! arrow and `{group}` combination, `align row|column a b …`, `title`, `accTitle`, `accDescr`
//! (kept verbatim), `%%` comments, titles bare or quoted (`["a ] b"]`). Errors follow Mermaid's
//! database checks (duplicate ids, unknown or later parents, edges to groups or undeclared ids,
//! `{group}` inside one group, bad `align` members); an icon outside the bundled packs and the
//! built-ins is a warning (Mermaid draws a placeholder).
//! Canvas: layered placement with groups as clusters and edges routed from their ports (M-HLD
//! step 3; step 5 seeds placement from ports and `align`). Edits (`edits`, `plan`): add and remove
//! services, groups and junctions, rename, change icons, connect, reconnect, reparent, and change an
//! edge's label, sides and arrows; each rewrites only the affected lines (removal also drops the
//! node's edges and `align` mentions).
//! Unsupported: a statement on the same line as the header (Mermaid accepts it).
//! Oracle findings (`mmdc` 12.2): ids starting with a capital L, R, T or B, or with `title`, are
//! split by Mermaid's lexer and rejected (`id-split`); ids starting with a digit are fine; a text
//! icon is `service x "λ"`, not `("λ")`; an edge to a group crashes the renderer (`edge-to-group`).
//! Known gaps: Mermaid's built-in icons (`cloud`, `database`, `disk`, `internet`, `server`) draw
//! the placeholder on the canvas until they are bundled (step 5).
//! Limits: input of at most 10 MB, 4,096 bytes per id, icon or title.
//!
//! Gallery: hand-authored illustration
use alp_core::kind::{GalleryVariant, Template};
use alp_core::model::{DiagramModel, ModelCommand};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, Geometry, LayoutOptions, ParseInput,
    ParseOutcome, SceneContext, Since, SyntaxStatus, TextMeasurerRef,
};
use alp_mermaid_common::KindDefaults;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Circle, Ellipse, RoundedRect, Shape};

mod import;
mod infra;
mod assist;
mod edits;
mod layout;
mod model;
mod palette;
mod parser;
mod plan;
mod scene;
mod serialize;
mod syntax;
#[cfg(test)]
mod tests_edits;
#[cfg(test)]
mod tests_layout;
#[cfg(test)]
mod tests_parse;
#[cfg(test)]
mod tests_style;
#[cfg(test)]
mod tests_support;

/// The Architecture diagram type.
struct Architecture;

impl DiagramKind for Architecture {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("architecture")
    }
    fn display_name(&self) -> &'static str {
        "Architecture"
    }
    fn python_target(&self) -> alp_core::PythonTarget {
        alp_core::PythonTarget::Diagrams
    }
    fn import_graph(&self, g: &alp_core::ImportGraph) -> Option<String> {
        Some(import::architecture_text(g))
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::Architecture
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Beta
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &["architecture-beta"]
    }
    fn keywords(&self) -> &'static [&'static str] {
        &["group", "service", "junction"]
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["cloud", "infrastructure", "services"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "architecture",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::new(11, 1, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/architecture.html"
    }
    fn gallery_art(&self, dark: bool) -> Option<Scene> {
        Some(art(dark))
    }
    fn palette(&self) -> alp_core::schema::Palette {
        palette::palette()
    }
    fn icon_scene(&self, icon_shape: &str) -> Option<Scene> {
        palette::icon_scene(icon_shape)
    }
    fn inspector_schema(&self) -> alp_core::schema::InspectorSchema {
        palette::inspector_schema()
    }
    fn infra_graph(
        &self,
        model: &dyn DiagramModel,
        preset: Option<&str>,
    ) -> Option<alp_core::InfraGraph> {
        let m = model.as_any().downcast_ref::<model::Architecture>()?;
        Some(infra::graph(m, preset))
    }
    fn palette_scope(&self, model: &dyn DiagramModel, preset: Option<&str>) -> Option<String> {
        let m = model.as_any().downcast_ref::<model::Architecture>()?;
        palette::scope_of(m, preset)
    }
    fn complete(&self, text: &str, cursor: usize) -> Option<alp_core::Completion> {
        assist::complete(text, cursor)
    }
    fn hover(&self, text: &str, at: usize) -> Option<alp_core::HoverInfo> {
        assist::hover(text, at)
    }
    fn parse(&self, input: &ParseInput<'_>) -> ParseOutcome {
        parser::parse(input)
    }
    fn plan_edits(&self, before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
        plan::plan(before, cst, cmd)
    }
    /// The vendor reference architectures: gallery cards of the Architecture category
    /// category. Their starters are the `x-hld-*` corpus files, so the oracle and the conformance
    /// suite check what the gallery creates.
    fn gallery_variants(&self) -> &'static [GalleryVariant] {
        &[
            GalleryVariant {
                name: "Amazon Web Services",
                category: GalleryCategory::Architecture,
                synonyms: &["aws", "hld", "cloud", "high level design", "reference architecture"],
                templates: &[
                    Template { name: "Web app in a VPC", source: include_str!("../../../corpus/architecture/x-hld-aws-starter.mmd") },
                    Template { name: "Three tier", source: include_str!("../../../corpus/architecture/x-hld-aws-three-tier.mmd") },
                ],
            },
            GalleryVariant {
                name: "Microsoft Azure",
                category: GalleryCategory::Architecture,
                synonyms: &["azure", "microsoft", "hld", "cloud", "high level design", "reference architecture"],
                templates: &[
                    Template { name: "App Service and SQL", source: include_str!("../../../corpus/architecture/x-hld-azure-starter.mmd") },
                    Template { name: "Web app", source: include_str!("../../../corpus/architecture/x-hld-azure-web-app.mmd") },
                ],
            },
            GalleryVariant {
                name: "Google Cloud",
                category: GalleryCategory::Architecture,
                synonyms: &["gcp", "google", "hld", "cloud", "high level design", "reference architecture"],
                templates: &[
                    Template { name: "Cloud Run and SQL", source: include_str!("../../../corpus/architecture/x-hld-gcp-starter.mmd") },
                    Template { name: "Data platform", source: include_str!("../../../corpus/architecture/x-hld-gcp-data-platform.mmd") },
                ],
            },
        ]
    }
    /// The official example; the vendor starters arrive with the gallery presets (step 7).
    fn templates(&self) -> &'static [Template] {
        &[Template {
            name: "Services in a group",
            source: "architecture-beta\n    group api(cloud)[API]\n\n    service db(database)[Database] in api\n    service disk1(disk)[Storage] in api\n    service disk2(disk)[Storage] in api\n    service server(server)[Server] in api\n\n    db:L -- R:server\n    disk1:T -- B:server\n    disk2:T -- B:db\n",
        }]
    }
    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        match model.as_any().downcast_ref::<model::Architecture>() {
            Some(m) => layout::auto_layout(m, opts),
            None => Geometry::default(),
        }
    }
    fn reroute(&self, model: &dyn DiagramModel, geometry: &mut Geometry, measurer: TextMeasurerRef<'_>) {
        if let Some(m) = model.as_any().downcast_ref::<model::Architecture>() {
            layout::reroute(m, geometry, measurer);
        }
    }
    fn build_scene(&self, model: &dyn DiagramModel, geometry: &Geometry, cx: &SceneContext<'_>) -> Scene {
        match model.as_any().downcast_ref::<model::Architecture>() {
            Some(m) => scene::build_scene(m, geometry, cx),
            None => Scene::new(),
        }
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &Architecture;

// ---- Gallery illustration ----------------------------------------------------------------

/// Colours of the illustration.
struct Pal {
    service: (Color, Color),
    outside: (Color, Color),
    group_fill: Color,
    group_line: Color,
    group_ink: Color,
    ink: Color,
    line: Color,
    glyph: Color,
}

fn pal(dark: bool) -> Pal {
    let c = |r, g, b| Color(r, g, b, 255);
    if dark {
        Pal {
            service: (c(52, 110, 196), c(140, 185, 245)),
            outside: (c(84, 100, 130), c(150, 170, 205)),
            group_fill: c(36, 44, 60),
            group_line: c(110, 160, 230),
            group_ink: c(150, 190, 245),
            ink: c(225, 220, 210),
            line: c(190, 190, 200),
            glyph: c(250, 250, 250),
        }
    } else {
        Pal {
            service: (c(47, 116, 208), c(30, 84, 160)),
            outside: (c(88, 108, 140), c(60, 78, 110)),
            group_fill: c(234, 241, 252),
            group_line: c(47, 116, 208),
            group_ink: c(30, 84, 160),
            ink: c(60, 60, 70),
            line: c(80, 84, 96),
            glyph: c(255, 255, 255),
        }
    }
}

fn path(s: &mut Scene, path: BezPath, fill: Option<Color>, stroke: Option<Stroke>) {
    s.push(Prim::Path { path, fill, stroke });
}

fn stroke(color: Color, width: f64, dash: Option<(f64, f64)>) -> Option<Stroke> {
    Some(Stroke { color, width, dash })
}

fn rrect(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> BezPath {
    RoundedRect::new(x0, y0, x1, y1, r).to_path(0.1)
}

fn circle(cx: f64, cy: f64, r: f64) -> BezPath {
    Circle::new((cx, cy), r).to_path(0.1)
}

/// `p` cut into dashes (the canvas painter draws solid strokes only).
fn dashed(p: &BezPath, on: f64, off: f64) -> BezPath {
    kurbo::dash(p.iter(), 0.0, &[on, off]).collect()
}

fn polyline(pts: &[(f64, f64)]) -> BezPath {
    let mut p = BezPath::new();
    for (i, &pt) in pts.iter().enumerate() {
        if i == 0 {
            p.move_to(pt);
        } else {
            p.line_to(pt);
        }
    }
    p
}

fn label(s: &mut Scene, x: f64, y: f64, text: &str, size: f64, color: Color, bold: bool) {
    s.push(Prim::Text {
        center: (x, y).into(),
        text: text.to_owned(),
        size,
        color,
        bold,
    });
}

/// A line along `pts`, a port dot at its start and an arrow head at its end.
fn link(s: &mut Scene, pts: &[(f64, f64)], color: Color) {
    let n = pts.len();
    let (x1, y1) = pts[n - 1];
    let (x0, y0) = pts[n - 2];
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len = dx.hypot(dy).max(1e-9);
    let (ux, uy) = (dx / len, dy / len);
    let mut line = pts.to_vec();
    line[n - 1] = (x1 - ux * 4.0, y1 - uy * 4.0);
    path(s, polyline(&line), None, stroke(color, 1.5, None));
    let (bx, by) = (x1 - ux * 6.5, y1 - uy * 6.5);
    let head = [
        (x1, y1),
        (bx - uy * 3.2, by + ux * 3.2),
        (bx + uy * 3.2, by - ux * 3.2),
        (x1, y1),
    ];
    path(s, polyline(&head), Some(color), None);
    path(s, circle(pts[0].0, pts[0].1, 2.4), Some(color), None);
}

#[derive(Clone, Copy)]
enum Glyph {
    Server,
    Database,
    Disk,
    Cloud,
}

/// A service: a rounded square with a white pictogram, its centre at (`cx`, `cy`).
fn service(s: &mut Scene, cx: f64, cy: f64, glyph: Glyph, col: (Color, Color), ink: Color) {
    path(
        s,
        rrect(cx - 17.0, cy - 17.0, cx + 17.0, cy + 17.0, 5.0),
        Some(col.0),
        stroke(col.1, 1.5, None),
    );
    let white = Some(ink);
    let cut = Some(col.0);
    match glyph {
        Glyph::Server => {
            for dy in [-10.0, 2.0] {
                path(
                    s,
                    rrect(cx - 10.0, cy + dy, cx + 10.0, cy + dy + 8.0, 2.0),
                    white,
                    None,
                );
                path(s, circle(cx + 6.0, cy + dy + 4.0, 1.4), cut, None);
                path(
                    s,
                    polyline(&[(cx - 7.0, cy + dy + 4.0), (cx - 1.0, cy + dy + 4.0)]),
                    None,
                    stroke(col.0, 1.4, None),
                );
            }
        }
        Glyph::Database => {
            path(s, rrect(cx - 9.0, cy - 7.0, cx + 9.0, cy + 8.0, 0.1), white, None);
            path(
                s,
                Ellipse::new((cx, cy + 8.0), (9.0, 3.5), 0.0).to_path(0.1),
                white,
                None,
            );
            path(
                s,
                Ellipse::new((cx, cy - 7.0), (9.0, 3.5), 0.0).to_path(0.1),
                white,
                None,
            );
            for y in [-7.0, 0.5] {
                let mut band = BezPath::new();
                band.move_to((cx - 9.0, cy + y));
                band.quad_to((cx, cy + y + 7.0), (cx + 9.0, cy + y));
                path(s, band, None, stroke(col.0, 1.3, None));
            }
        }
        Glyph::Disk => {
            path(s, rrect(cx - 11.0, cy - 8.0, cx + 11.0, cy + 8.0, 2.5), white, None);
            path(s, circle(cx - 3.0, cy - 1.0, 4.6), None, stroke(col.0, 1.3, None));
            path(s, circle(cx - 3.0, cy - 1.0, 1.3), cut, None);
            path(s, circle(cx + 7.0, cy + 4.0, 1.4), cut, None);
        }
        Glyph::Cloud => {
            path(s, circle(cx - 8.0, cy + 2.0, 5.0), white, None);
            path(s, circle(cx - 2.0, cy - 3.0, 7.0), white, None);
            path(s, circle(cx + 6.0, cy + 1.0, 6.0), white, None);
            path(s, rrect(cx - 8.0, cy + 1.0, cx + 6.0, cy + 7.0, 0.1), white, None);
        }
    }
}

/// An architecture diagram: an internet service outside a dashed group of server, database and
/// disk services, joined by orthogonal links with port dots.
fn art(dark: bool) -> Scene {
    let p = pal(dark);
    let mut s = Scene::new();
    path(
        &mut s,
        rrect(62.0, 4.0, 232.0, 110.0, 6.0),
        Some(p.group_fill),
        None,
    );
    path(
        &mut s,
        dashed(&rrect(62.0, 4.0, 232.0, 110.0, 6.0), 5.0, 3.5),
        None,
        stroke(p.group_line, 1.5, None),
    );
    label(&mut s, 89.0, 15.0, "Group", 11.0, p.group_ink, true);
    // Links first, so the services sit on top of their ends.
    link(&mut s, &[(40.0, 60.0), (56.0, 60.0), (56.0, 46.0), (72.0, 46.0)], p.line);
    link(&mut s, &[(106.0, 46.0), (118.0, 46.0), (118.0, 74.0), (130.0, 74.0)], p.line);
    link(&mut s, &[(164.0, 74.0), (176.0, 74.0), (176.0, 46.0), (188.0, 46.0)], p.line);
    service(&mut s, 23.0, 60.0, Glyph::Cloud, p.outside, p.glyph);
    service(&mut s, 89.0, 46.0, Glyph::Server, p.service, p.glyph);
    service(&mut s, 147.0, 74.0, Glyph::Database, p.service, p.glyph);
    service(&mut s, 205.0, 46.0, Glyph::Disk, p.service, p.glyph);
    label(&mut s, 23.0, 87.0, "Internet", 11.0, p.ink, false);
    label(&mut s, 89.0, 73.0, "Server", 11.0, p.ink, false);
    label(&mut s, 147.0, 101.0, "Database", 11.0, p.ink, false);
    label(&mut s, 205.0, 73.0, "Disk", 11.0, p.ink, false);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finite(prims: &[Prim]) -> bool {
        prims.iter().all(|p| match p {
            Prim::Path { path, .. } => {
                let b = path.bounding_box();
                [b.x0, b.y0, b.x1, b.y1].iter().all(|v| v.is_finite())
            }
            Prim::Text { center, size, .. } | Prim::RotatedText { center, size, .. } => {
                center.x.is_finite() && center.y.is_finite() && size.is_finite()
            }
            Prim::Group { children, .. } => finite(children),
            Prim::Icon { rect, .. } => [rect.x0, rect.y0, rect.x1, rect.y1].iter().all(|v| v.is_finite()),
        })
    }

    #[test]
    fn gallery_art_exists_for_both_appearances() {
        for dark in [false, true] {
            let scene = Architecture.gallery_art(dark).expect("art");
            assert!(!scene.is_empty());
            assert!(finite(&scene.prims));
        }
    }
}

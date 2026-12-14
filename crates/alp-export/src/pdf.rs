//! PDF export: an SVG document (from `alp_render::svg::to_svg` or another writer) becomes a
//! one-page vector PDF whose page is the diagram's bounds (ADR-0020).
//!
//! Text stays text: usvg resolves labels against the system fonts and svg2pdf embeds the used
//! glyphs as subset fonts, so the PDF is searchable and scales without blur. PNG export is a GPU
//! readback of the canvas and does not go through here.

use std::sync::{Arc, OnceLock};

/// Font family used for text that names none (the SVG writer leaves it out).
const DEFAULT_FAMILY: &str = "Arial";

/// The system fonts, loaded once: scanning the font folders takes noticeable time.
fn fonts() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        db.set_sans_serif_family(DEFAULT_FAMILY);
        Arc::new(db)
    })
    .clone()
}

/// Convert `svg` to a PDF with one page the size of the SVG's `width` x `height`.
///
/// # Errors
/// The SVG does not parse (or has no usable size), or the PDF could not be written; the text is
/// the underlying message.
pub fn svg_to_pdf(svg: &str) -> Result<Vec<u8>, String> {
    let options = usvg::Options {
        font_family: DEFAULT_FAMILY.to_owned(),
        fontdb: fonts(),
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_str(svg, &options).map_err(|e| e.to_string())?;
    svg2pdf::to_pdf(
        &tree,
        svg2pdf::ConversionOptions::default(),
        svg2pdf::PageOptions::default(),
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alp_render::{svg::to_svg, Color, Prim, Scene, Stroke};
    use kurbo::{BezPath, Point, Rect, Shape};

    fn flowchart_svg() -> String {
        let mut s = Scene::new();
        for (i, label) in ["Start", "Decide"].into_iter().enumerate() {
            let x = 20.0 + 160.0 * i as f64;
            let r = Rect::new(x, 20.0, x + 120.0, 70.0);
            s.push(Prim::Path {
                path: r.to_path(0.1),
                fill: Some(Color(236, 236, 255, 255)),
                stroke: Some(Stroke {
                    color: Color(147, 112, 219, 255),
                    width: 1.5,
                    dash: None,
                }),
            });
            s.push(Prim::Text {
                center: Point::new(x + 60.0, 45.0),
                text: label.into(),
                size: 14.0,
                color: Color(20, 20, 40, 255),
                bold: false,
            });
        }
        let mut edge = BezPath::new();
        edge.move_to((140.0, 45.0));
        edge.line_to((180.0, 45.0));
        s.push(Prim::Path {
            path: edge,
            fill: None,
            stroke: Some(Stroke {
                color: Color(60, 60, 60, 255),
                width: 1.5,
                dash: None,
            }),
        });
        to_svg(&s, Rect::new(0.0, 0.0, 320.0, 90.0))
    }

    fn contains(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }

    #[test]
    fn output_is_a_pdf() {
        let pdf = svg_to_pdf(&flowchart_svg()).expect("pdf");
        assert!(pdf.starts_with(b"%PDF"));
        assert!(contains(&pdf, b"%%EOF"));
    }

    #[test]
    fn labels_stay_text_with_embedded_fonts() {
        let pdf = svg_to_pdf(&flowchart_svg()).expect("pdf");
        assert!(
            contains(&pdf, b"/Type0") || contains(&pdf, b"/FontFile") || contains(&pdf, b"/Font"),
            "no font object: labels were outlined or dropped"
        );
    }

    #[test]
    fn page_is_the_diagram_bounds() {
        let pdf = svg_to_pdf(&flowchart_svg()).expect("pdf");
        assert!(
            contains(&pdf, b"/MediaBox [0 0 320 90]")
                || contains(&pdf, b"/MediaBox [0.0 0.0 320.0 90.0]"),
            "{}",
            String::from_utf8_lossy(&pdf[..pdf.len().min(600)])
        );
    }

    /// Writes the sample PDF for an eye check: `ALPANA_PDF_OUT=/tmp/x.pdf cargo test -p alp-export -- --ignored`.
    #[test]
    #[ignore = "writes a file; set ALPANA_PDF_OUT"]
    fn write_sample_pdf() {
        let Ok(path) = std::env::var("ALPANA_PDF_OUT") else {
            return;
        };
        std::fs::write(path, svg_to_pdf(&flowchart_svg()).expect("pdf")).expect("write");
    }

    #[test]
    fn invalid_svg_is_an_error() {
        assert!(svg_to_pdf("this is not svg").is_err());
        assert!(svg_to_pdf("<svg xmlns=\"http://www.w3.org/2000/svg\"").is_err());
    }
}

//! The PDF and Markdown exports and Copy as Markdown: pure helpers over the libraries
//! `alp_export::pdf` (ADR-0020) and `alp_io::markdown` (ADR-0021). Exported files carry no brand
//! decoration (spec F.11) and no layout sidecar.

/// A PDF page the size of `svg`.
pub fn pdf_from_svg(svg: &str) -> Result<Vec<u8>, String> {
    alp_export::pdf::svg_to_pdf(svg)
}

/// The Markdown fence for a diagram's Mermaid text. The layout sidecar stays out of the export
/// (it is geometry for Alpana, not part of the diagram a reader sees), and `title` becomes a
/// `###` heading when it is not empty.
pub fn markdown_for(code: &str, title: &str) -> String {
    alp_io::markdown::export_block(alp_io::layout_block::strip_layout_block(code), title)
}

impl crate::App {
    /// The active Mermaid document as a Markdown fence, titled by its front-matter title.
    /// `None` for a mixed canvas (`.alpdiag`), which has no single Mermaid text.
    pub fn markdown_export(&self) -> Option<String> {
        if self.doc.diagram.is_some() {
            return None;
        }
        let engine = self.doc.editor.engine();
        let title = engine
            .model()
            .and_then(|m| m.diagram_property("title"))
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        Some(markdown_for(engine.body(), &title))
    }

    /// File > Copy as Markdown.
    pub fn copy_as_markdown(&mut self, ctx: &egui::Context) {
        self.flush_code();
        self.status = match self.markdown_export() {
            Some(text) => {
                ctx.copy_text(text);
                alp_i18n::tr("copy-markdown-done")
            }
            None => alp_i18n::tr("copy-markdown-unavailable"),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="#fff"/></svg>"##;

    #[test]
    fn a_pdf_starts_with_the_pdf_magic() {
        let pdf = pdf_from_svg(SVG).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf_from_svg("not svg").is_err());
    }

    #[test]
    fn markdown_has_a_fence_and_an_optional_heading() {
        let md = markdown_for("flowchart TD\n    A --> B\n", "");
        assert_eq!(md, "```mermaid\nflowchart TD\n    A --> B\n```\n");
        assert!(markdown_for("graph TD\n", "My flow").starts_with("### My flow\n\n```mermaid\n"));
    }

    #[test]
    fn the_exported_block_scans_back_to_the_same_code() {
        let code = "flowchart TD\n    A --> B\n";
        let md = markdown_for(code, "T");
        let blocks = alp_io::markdown::scan(&md);
        assert_eq!(blocks.len(), 1);
        assert_eq!(&md[blocks[0].body.clone()], code);
    }
}

//! Allow-list SVG sanitiser for icon packs (spec `docs/ENTERPRISE_HLD_SPEC.md` §6.2 step 3).
//!
//! Input is a whole `<svg>` document (vendor zips, Alpana's `shape/` pack, or a GCP Iconify `body`
//! wrapped in an `<svg>` by the caller). Output is an Iconify `body`: the children of the root, wrapped in a
//! `<g>` that carries the root's presentation attributes (for example AWS's `fill="none"`).
//!
//! Policy:
//! - Elements and attributes outside the allow-lists **fail** the run, so a new vendor release
//!   that uses something unreviewed is noticed instead of silently mis-drawn.
//! - Active content is **removed** and counted: `<script>`, `<foreignObject>`, `on*` handlers,
//!   `href` that is not a local `#fragment`, external `url(...)` (becomes `none`) and CSS `@import`.
//! - `<title>`, `<desc>` and `<metadata>` are dropped (text only; saves space).
//! - Every `id` becomes `<prefix><n>` (n = document order, base 36) and every reference follows it
//!   (`url(#…)` in attributes and CSS, `href`/`xlink:href`). Every class becomes `<prefix><class>`,
//!   in `class=` and in `<style>` selectors, so icons inlined into one page cannot restyle each
//!   other. References to ids that do not exist are removed.

use std::collections::HashMap;
use std::fmt::Write as _;

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";

/// Elements copied to the output.
const ELEMENTS: &[&str] = &[
    "g",
    "defs",
    "symbol",
    "use",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "clipPath",
    "mask",
    "linearGradient",
    "radialGradient",
    "stop",
    "style",
    "filter",
    "feBlend",
    "feColorMatrix",
    "feComposite",
    "feFlood",
    "feGaussianBlur",
    "feMerge",
    "feMergeNode",
    "feOffset",
];
/// Elements dropped with their subtree because they carry only text.
const DROP_QUIET: &[&str] = &["title", "desc", "metadata"];
/// Elements removed with their subtree because they can run code or load content.
const DROP_ACTIVE: &[&str] = &["script", "foreignObject", "image", "iframe", "a"];

/// Attributes copied to the output (values still pass through reference rewriting).
const ATTRS: &[&str] = &[
    "id",
    "class",
    "style",
    "d",
    "x",
    "y",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "fx",
    "fy",
    "width",
    "height",
    "points",
    "transform",
    "viewBox",
    "preserveAspectRatio",
    "gradientUnits",
    "gradientTransform",
    "spreadMethod",
    "offset",
    "stop-color",
    "stop-opacity",
    "color",
    "fill",
    "fill-rule",
    "fill-opacity",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "opacity",
    "clip-path",
    "clip-rule",
    "clipPathUnits",
    "mask",
    "maskUnits",
    "maskContentUnits",
    "isolation",
    "mix-blend-mode",
    "display",
    "visibility",
    "vector-effect",
    "filter",
    "filterUnits",
    "primitiveUnits",
    "color-interpolation-filters",
    "flood-color",
    "flood-opacity",
    "values",
    "type",
    "mode",
    "operator",
    "in",
    "in2",
    "result",
    "stdDeviation",
    "dx",
    "dy",
    "k1",
    "k2",
    "k3",
    "k4",
    "href",
];
/// Attributes dropped without notice (editor metadata).
const ATTRS_QUIET: &[&str] = &["version", "data-name", "xviewBox", "enable-background"];
/// Root attributes that are geometry of the whole icon, not presentation.
const ROOT_GEOMETRY: &[&str] = &["id", "x", "y", "width", "height", "viewBox", "class"];

/// A sanitised icon: Iconify `body` plus its view box size.
#[derive(Debug, Clone, PartialEq)]
pub struct Clean {
    pub body: String,
    /// View box size; integral for nearly every icon, but some Azure artwork is fractional.
    pub width: f64,
    pub height: f64,
    /// Number of removed active items (scripts, handlers, external references, imports).
    pub removed: usize,
}

/// Sanitise a complete SVG document.
pub fn clean_document(src: &str, prefix: &str) -> Result<Clean, String> {
    let doc = roxmltree::Document::parse(src).map_err(|e| format!("XML: {e}"))?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" || root.tag_name().namespace() != Some(SVG_NS) {
        return Err("root element is not <svg>".into());
    }
    let (width, height) = view_size(&root)?;
    let mut s = Sanitiser::new(prefix, &root);
    let mut wrap = String::new();
    for a in root.attributes() {
        let name = attr_name(&a);
        if ROOT_GEOMETRY.contains(&name.as_str()) || ATTRS_QUIET.contains(&name.as_str()) {
            continue;
        }
        s.attr(&name, a.value(), &mut wrap)?;
    }
    let mut inner = String::new();
    for c in root.children() {
        s.node(&c, &mut inner)?;
    }
    let body = if wrap.is_empty() {
        inner
    } else {
        format!("<g{wrap}>{inner}</g>")
    };
    Ok(Clean {
        body,
        width,
        height,
        removed: s.removed,
    })
}

/// Icon size from `viewBox` (origin must be 0 0), falling back to `width`/`height`.
fn view_size(root: &roxmltree::Node) -> Result<(f64, f64), String> {
    let int = |v: &str| -> Result<f64, String> {
        let f: f64 = v
            .trim()
            .trim_end_matches("px")
            .parse()
            .map_err(|_| format!("bad size {v:?}"))?;
        if !f.is_finite() || f <= 0.0 || f > 4096.0 {
            return Err(format!("out-of-range size {v:?}"));
        }
        Ok(f)
    };
    if let Some(vb) = root.attribute("viewBox") {
        let p: Vec<&str> = vb
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .collect();
        if p.len() != 4 || int_zero(p[0]).is_none() || int_zero(p[1]).is_none() {
            return Err(format!("unsupported viewBox {vb:?} (origin must be 0 0)"));
        }
        return Ok((int(p[2])?, int(p[3])?));
    }
    match (root.attribute("width"), root.attribute("height")) {
        (Some(w), Some(h)) => Ok((int(w)?, int(h)?)),
        _ => Err("no viewBox and no width/height".into()),
    }
}

fn int_zero(v: &str) -> Option<()> {
    (v.parse::<f64>().ok()? == 0.0).then_some(())
}

fn attr_name(a: &roxmltree::Attribute) -> String {
    match a.namespace() {
        Some(XLINK_NS) => format!("xlink:{}", a.name()),
        Some(ns) => format!("{{{ns}}}{}", a.name()),
        None => a.name().to_string(),
    }
}

struct Sanitiser<'p> {
    prefix: &'p str,
    ids: HashMap<String, String>,
    removed: usize,
    /// Set when CSS uses something the sanitiser cannot rewrite safely.
    unsupported: Option<String>,
}

impl<'p> Sanitiser<'p> {
    fn new(prefix: &'p str, root: &roxmltree::Node) -> Self {
        let mut ids = HashMap::new();
        for n in root.descendants().filter(|n| n.is_element()) {
            if let Some(id) = n.attribute("id") {
                let next = format!("{prefix}{}", base36(ids.len()));
                ids.entry(id.to_string()).or_insert(next);
            }
        }
        Self {
            prefix,
            ids,
            removed: 0,
            unsupported: None,
        }
    }

    fn node(&mut self, n: &roxmltree::Node, out: &mut String) -> Result<(), String> {
        if n.is_text() {
            let ignorable = |c: char| c.is_whitespace() || c == '\u{200b}' || c == '\u{feff}';
            if n.text().is_some_and(|t| !t.chars().all(ignorable)) {
                return Err(format!("unexpected text {:?}", n.text().unwrap_or("")));
            }
            return Ok(());
        }
        if !n.is_element() {
            return Ok(()); // comments, processing instructions
        }
        let tag = n.tag_name();
        let name = tag.name();
        if tag.namespace() != Some(SVG_NS) {
            return Err(format!("element <{name}> outside the SVG namespace"));
        }
        if DROP_QUIET.contains(&name) {
            return Ok(());
        }
        if DROP_ACTIVE.contains(&name) {
            self.removed += 1;
            return Ok(());
        }
        if !ELEMENTS.contains(&name) {
            return Err(format!("element <{name}> is not on the allow-list"));
        }
        let mut attrs = String::new();
        for a in n.attributes() {
            self.attr(&attr_name(&a), a.value(), &mut attrs)?;
        }
        if name == "style" {
            let css: String = n.children().filter_map(|c| c.text()).collect();
            let css = self.css(&css, true);
            if let Some(why) = self.unsupported.take() {
                return Err(why);
            }
            let _ = write!(out, "<style{attrs}>{}</style>", esc_text(&css));
            return Ok(());
        }
        let mut inner = String::new();
        for c in n.children() {
            self.node(&c, &mut inner)?;
        }
        if inner.is_empty() {
            let _ = write!(out, "<{name}{attrs}/>");
        } else {
            let _ = write!(out, "<{name}{attrs}>{inner}</{name}>");
        }
        Ok(())
    }

    /// Append ` name="value"` (rewritten) to `out`, or drop the attribute.
    fn attr(&mut self, name: &str, value: &str, out: &mut String) -> Result<(), String> {
        if name.starts_with("on") {
            self.removed += 1;
            return Ok(());
        }
        if ATTRS_QUIET.contains(&name) || name.starts_with("data-") || name.starts_with('{') {
            return Ok(());
        }
        let (name, value) = match name {
            "href" | "xlink:href" => {
                let Some(target) = value.strip_prefix('#').and_then(|id| self.ids.get(id)) else {
                    self.removed += 1;
                    return Ok(());
                };
                ("href", format!("#{target}"))
            }
            "id" => match self.ids.get(value) {
                Some(v) => ("id", v.clone()),
                None => return Ok(()),
            },
            "class" => {
                let v: Vec<String> = value
                    .split_whitespace()
                    .map(|c| format!("{}{c}", self.prefix))
                    .collect();
                ("class", v.join(" "))
            }
            n if ATTRS.contains(&n) => (n, self.css(value, false)),
            n => return Err(format!("attribute {n:?} is not on the allow-list")),
        };
        if value.trim().is_empty() {
            return Ok(());
        }
        let _ = write!(out, r#" {name}="{}""#, esc_attr(&value));
        Ok(())
    }

    /// Rewrite CSS (a `<style>` sheet when `sheet`, else a declaration or attribute value):
    /// local `url(#id)` follows the id map, any other `url(...)` becomes `none`, `@import` goes,
    /// and in a sheet `.class` selectors get the prefix.
    fn css(&mut self, src: &str, sheet: bool) -> String {
        let mut out = String::with_capacity(src.len() + 16);
        let b = src.as_bytes();
        let mut i = 0;
        let mut depth = 0usize;
        while i < b.len() {
            let rest = &src[i..];
            if sheet && rest.starts_with("@import") {
                self.removed += 1;
                i += rest.find(';').map_or(rest.len(), |p| p + 1);
                continue;
            }
            if rest.starts_with("url(") {
                let end = rest.find(')').map_or(rest.len(), |p| p + 1);
                let inner = rest[4..end.saturating_sub(1).max(4)].trim();
                let inner = inner.trim_matches(|c| c == '"' || c == '\'');
                match inner.strip_prefix('#').and_then(|id| self.ids.get(id)) {
                    Some(t) => {
                        let _ = write!(out, "url(#{t})");
                    }
                    None if inner.starts_with('#') => out.push_str("none"),
                    None => {
                        self.removed += 1;
                        out.push_str("none");
                    }
                }
                i += end;
                continue;
            }
            let c = rest.chars().next().unwrap_or(' ');
            match c {
                '{' => depth += 1,
                '}' => depth = depth.saturating_sub(1),
                '#' if sheet && depth == 0 => {
                    // Ids are renamed; an `#id` selector would silently stop matching.
                    self.unsupported = Some("`#id` selector in <style>".into());
                }
                '.' if sheet && depth == 0 => {
                    let ident = rest[1..]
                        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'))
                        .map_or(&rest[1..], |p| &rest[1..1 + p]);
                    if !ident.is_empty() {
                        let _ = write!(out, ".{}{ident}", self.prefix);
                        i += 1 + ident.len();
                        continue;
                    }
                }
                _ => {}
            }
            out.push(c);
            i += c.len_utf8();
        }
        out
    }
}

fn base36(mut n: usize) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut s = Vec::new();
    loop {
        s.push(D[n % 36]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

fn esc_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

fn esc_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(inner: &str) -> String {
        format!(
            r#"<svg xmlns="{SVG_NS}" xmlns:xlink="{XLINK_NS}" width="48" height="48" viewBox="0 0 48 48">{inner}</svg>"#
        )
    }

    #[test]
    fn removes_script_and_foreign_object() {
        let c = clean_document(
            &doc(r#"<script>alert(1)</script><foreignObject><div/></foreignObject><rect width="1" height="1"/>"#),
            "p-",
        )
        .unwrap();
        assert_eq!(c.body, r#"<rect width="1" height="1"/>"#);
        assert_eq!(c.removed, 2);
        assert_eq!((c.width, c.height), (48.0, 48.0));
    }

    #[test]
    fn removes_event_handlers_and_external_references() {
        let c = clean_document(
            &doc(r##"<use href="https://evil.test/x.svg#a"/><use xlink:href="javascript:alert(1)"/><rect onclick="x()" fill="url(https://evil.test/p)" style="fill:url('http://x/y')" width="1" height="1"/>"##),
            "p-",
        )
        .unwrap();
        assert_eq!(
            c.body,
            r#"<use/><use/><rect fill="none" style="fill:none" width="1" height="1"/>"#
        );
        assert_eq!(c.removed, 5);
    }

    #[test]
    fn prefixes_ids_references_and_classes() {
        let c = clean_document(
            &doc(r##"<defs><style>.cls-1{fill:url(#g)}@import url(x.css);</style><linearGradient id="g"/><path id="s" d="M0 0"/></defs><use xlink:href="#s" class="cls-1 b"/><rect clip-path="url(#nope)" width="1" height="1"/>"##),
            "aws-x-",
        )
        .unwrap();
        assert_eq!(
            c.body,
            r##"<defs><style>.aws-x-cls-1{fill:url(#aws-x-0)}</style><linearGradient id="aws-x-0"/><path id="aws-x-1" d="M0 0"/></defs><use href="#aws-x-1" class="aws-x-cls-1 aws-x-b"/><rect clip-path="none" width="1" height="1"/>"##
        );
        assert_eq!(c.removed, 1);
    }

    #[test]
    fn root_presentation_moves_to_a_group() {
        let c = clean_document(
            &format!(r#"<svg xmlns="{SVG_NS}" id="r" version="1.1" width="64" height="64" viewBox="0 0 64 64" fill="none"><title>t</title><path d="M0 0"/></svg>"#),
            "p-",
        )
        .unwrap();
        assert_eq!(c.body, r#"<g fill="none"><path d="M0 0"/></g>"#);
        assert_eq!((c.width, c.height), (64.0, 64.0));
    }

    #[test]
    fn unknown_elements_and_attributes_fail() {
        assert!(clean_document(&doc("<text>hi</text>"), "p-").is_err());
        assert!(clean_document(&doc(r#"<rect wobble="1"/>"#), "p-").is_err());
        assert!(clean_document("<!DOCTYPE svg [<!ENTITY a 'b'>]><svg/>", "p-").is_err());
    }

    #[test]
    fn id_selectors_in_style_sheets_fail() {
        let e = clean_document(&doc(r#"<style>#a{fill:red}</style><rect id="a"/>"#), "p-");
        assert!(e.is_err());
        // `#` inside a declaration (a colour) is fine.
        assert!(clean_document(&doc("<style>.c{fill:#fff}</style>"), "p-").is_ok());
    }

    #[test]
    fn missing_view_box_uses_width_and_height() {
        let c = clean_document(
            &format!(r#"<svg xmlns="{SVG_NS}" width="18" height="18" xviewBox="0 0 18 18"><path d="M0 0"/></svg>"#),
            "p-",
        )
        .unwrap();
        assert_eq!((c.width, c.height), (18.0, 18.0));
    }
}

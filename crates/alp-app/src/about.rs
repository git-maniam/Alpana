//! The About window: the kolam (Hrudaya Kamalam) design above the text of
//! `resources/about/ABOUT.md`, drawn with headings, bold and links. Also the application icon,
//! decoded from the same artwork, for the window and the Dock.

use alp_ui::theme::{font, Role, Theme};
use egui::{Context, FontId, RichText, TextureHandle, Ui};

/// The About text, in the Markdown subset it uses: `###` headings, `-` bullets, `**bold**`,
/// `[text](url)` links.
const ABOUT_MD: &str = include_str!("../../../resources/about/ABOUT.md");

/// The kolam artwork (512 px) that is also the application icon.
const KOLAM_PNG: &[u8] =
    include_bytes!("../../../resources/brand/icon/AppIcon.iconset/icon_512x512.png");

/// Decode the kolam PNG to RGBA8.
fn decode() -> Option<(Vec<u8>, u32, u32)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(KOLAM_PNG));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buf[..info.buffer_size()]
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => return None,
    };
    Some((rgba, info.width, info.height))
}

/// The application icon for the window and the Dock. Without it an unbundled run shows eframe's
/// default icon instead of the kolam.
pub fn app_icon() -> Option<egui::IconData> {
    let (rgba, width, height) = decode()?;
    Some(egui::IconData {
        rgba,
        width,
        height,
    })
}

/// State of the About window.
#[derive(Default)]
pub struct About {
    open: bool,
    kolam: Option<TextureHandle>,
    wordmark: crate::brand_art::Wordmark,
}

impl About {
    /// Show the window on the next frame.
    pub fn open(&mut self) {
        self.open = true;
    }

    /// Draw the window while it is open. Esc or the Close button closes it.
    pub fn show(&mut self, ctx: &Context, theme: &Theme) {
        if !self.open {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.open = false;
            return;
        }
        if self.kolam.is_none() {
            self.kolam = decode().map(|(rgba, w, h)| {
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                ctx.load_texture("kolam", image, egui::TextureOptions::LINEAR)
            });
        }
        let mut close = false;
        egui::Modal::new(egui::Id::unique("about_alpana")).show(ctx, |ui| {
            ui.set_width(540.0_f32.min((ctx.content_rect().width() - 64.0).max(100.0)));
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 140.0).max(240.0))
                .show(ui, |ui| {
                    self.header(ui, theme);
                    markdown(
                        ui,
                        theme,
                        ABOUT_MD
                            .strip_prefix("# About Alpana\n")
                            .unwrap_or(ABOUT_MD),
                    );
                });
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                if alp_ui::theme::chrome::primary_button(ui, theme, "Close").clicked() {
                    close = true;
                }
            });
        });
        self.open = !close;
    }

    /// The kolam, the name and the version.
    fn header(&mut self, ui: &mut Ui, theme: &Theme) {
        ui.vertical_centered(|ui| {
            if let Some(tex) = &self.kolam {
                ui.image((tex.id(), egui::vec2(128.0, 128.0)));
            }
            ui.add_space(6.0);
            let width = 200.0;
            if let Some(tex) = self.wordmark.texture(ui.ctx(), theme.appearance.is_dark()) {
                let size = egui::vec2(width, crate::brand_art::Wordmark::height_for(width));
                ui.add(egui::Image::new((tex.id(), size)).alt_text("Alpana"));
            } else {
                ui.label(
                    RichText::new("Alpana")
                        .font(font(ui.ctx(), Role::Title))
                        .size(22.0)
                        .color(theme.text_primary()),
                );
            }
            ui.label(
                RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                    .font(font(ui.ctx(), Role::Label))
                    .color(theme.text_secondary()),
            );
        });
        ui.add_space(10.0);
    }
}

/// One piece of an inline run.
enum Span<'a> {
    Text(&'a str, bool),
    Link(&'a str, &'a str),
}

/// Split a line into plain, **bold** and [link](url) pieces.
fn spans(line: &str) -> Vec<Span<'_>> {
    let mut out = Vec::new();
    let mut bold = false;
    let mut rest = line;
    while !rest.is_empty() {
        let star = rest.find("**");
        let link = rest.find('[').filter(|&i| {
            rest[i..]
                .find("](")
                .is_some_and(|m| rest[i + m..].contains(')'))
        });
        match (star, link) {
            (Some(s), l) if l.is_none_or(|l| s < l) => {
                if s > 0 {
                    out.push(Span::Text(&rest[..s], bold));
                }
                bold = !bold;
                rest = &rest[s + 2..];
            }
            (_, Some(l)) => {
                if l > 0 {
                    out.push(Span::Text(&rest[..l], bold));
                }
                let after = &rest[l + 1..];
                let mid = after.find("](").unwrap_or(0);
                let end = after[mid..].find(')').map_or(after.len(), |e| mid + e);
                out.push(Span::Link(&after[..mid], &after[mid + 2..end]));
                rest = &after[(end + 1).min(after.len())..];
            }
            _ => {
                out.push(Span::Text(rest, bold));
                break;
            }
        }
    }
    out
}

/// Draw `md` with headings, bullets, bold and links, one row per source line.
fn markdown(ui: &mut Ui, theme: &Theme, md: &str) {
    let body = font(ui.ctx(), Role::Body);
    let semibold = FontId::new(body.size, font(ui.ctx(), Role::Heading).family);
    for line in md.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            ui.add_space(6.0);
        } else if let Some(h) = line.strip_prefix("### ") {
            ui.add_space(10.0);
            ui.label(
                RichText::new(h)
                    .font(font(ui.ctx(), Role::HeadingLarge))
                    .size(15.0)
                    .color(theme.text_primary()),
            );
            ui.add_space(2.0);
        } else if let Some(h) = line.strip_prefix("# ") {
            ui.label(
                RichText::new(h)
                    .font(font(ui.ctx(), Role::Title))
                    .size(20.0)
                    .color(theme.text_primary()),
            );
        } else {
            let (bullet, text) = match line.strip_prefix("- ") {
                Some(t) => (true, t),
                None => (false, line),
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if bullet {
                    ui.label(
                        RichText::new("\u{2022}  ")
                            .font(body.clone())
                            .color(theme.text_secondary()),
                    );
                }
                for span in spans(text) {
                    match span {
                        Span::Text(t, true) => {
                            ui.label(
                                RichText::new(t)
                                    .font(semibold.clone())
                                    .color(theme.text_primary()),
                            );
                        }
                        Span::Text(t, false) => {
                            ui.label(
                                RichText::new(t)
                                    .font(body.clone())
                                    .color(theme.text_primary()),
                            );
                        }
                        Span::Link(t, url) => {
                            ui.hyperlink_to(
                                RichText::new(t).font(body.clone()).color(theme.link()),
                                url,
                            );
                        }
                    }
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kolam_decodes_to_an_icon() {
        let icon = app_icon().expect("the artwork decodes");
        assert_eq!((icon.width, icon.height), (512, 512));
        assert_eq!(icon.rgba.len(), 512 * 512 * 4);
    }

    #[test]
    fn the_wordmark_sits_above_the_unchanged_about_text() {
        use egui_kittest::kittest::Queryable;
        let mut about = About::default();
        about.open();
        let mut h = egui_kittest::Harness::new_ui_state(
            |ui, about: &mut About| {
                about.show(ui.ctx(), &Theme::new(alp_ui::theme::Appearance::Light))
            },
            about,
        );
        h.run();
        // The wordmark's alt text, the version, the first About heading and the Close button.
        h.get_by_label("The Inspiration Behind the Name");
        h.get_by_label("Close");
        let heading = h.get_by_label("The Inspiration Behind the Name").rect();
        let mark = h
            .get_all_by_label("Alpana")
            .next()
            .expect("the wordmark")
            .rect();
        assert!(mark.bottom() < heading.top(), "{mark:?} {heading:?}");
    }

    #[test]
    fn inline_markup_splits_into_text_bold_and_links() {
        let s = spans("a **b** [c](http://x) d");
        assert_eq!(s.len(), 5);
        assert!(matches!(s[1], Span::Text("b", true)));
        assert!(matches!(s[2], Span::Text(" ", false)));
        assert!(matches!(s[3], Span::Link("c", "http://x")));
        assert!(matches!(spans("plain")[0], Span::Text("plain", false)));
    }

    #[test]
    fn the_about_text_names_every_bundled_pack_owner_and_the_kolam() {
        for owner in [
            "Amazon Web Services",
            "Microsoft",
            "Google",
            "Mermaid",
            "Hrudaya Kamalam",
        ] {
            assert!(ABOUT_MD.contains(owner), "{owner}");
        }
        assert!(ABOUT_MD.contains("not affiliated with"));
    }
}

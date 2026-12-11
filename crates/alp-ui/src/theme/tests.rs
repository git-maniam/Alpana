//! Token-table tests: JSON parity, completeness and WCAG AA contrast (spec F.3).

use super::brand::{
    HuePalette, Palette, Rgba, SyntaxPalette, DARK, DARK_HUES, DARK_SYNTAX, LIGHT, LIGHT_HUES,
    LIGHT_SYNTAX,
};
use super::*;
use serde_json::Value;

const TOKENS_JSON: &str = include_str!("../../../../resources/brand/tokens.json");

const ALL_CLASSES: [TokenClass; 15] = [
    TokenClass::Plain,
    TokenClass::Header,
    TokenClass::Frontmatter,
    TokenClass::Directive,
    TokenClass::Comment,
    TokenClass::Keyword,
    TokenClass::Identifier,
    TokenClass::String,
    TokenClass::MarkdownString,
    TokenClass::Operator,
    TokenClass::Number,
    TokenClass::Date,
    TokenClass::Color,
    TokenClass::Metadata,
    TokenClass::Error,
];

fn json() -> Value {
    serde_json::from_str(TOKENS_JSON).expect("tokens.json parses")
}

/// Independent re-implementation of the build script's resolver, so the test checks the
/// generated constants rather than trusting them.
fn resolve(v: &Value, s: &str) -> Rgba {
    let (base, alpha) = match s.split_once('@') {
        Some((b, a)) => (b, (a.parse::<u32>().unwrap() * 255 + 50) / 100),
        None => (s, 255),
    };
    let hex = match base.strip_prefix("brand.") {
        Some(name) => v["brand"][name]
            .as_str()
            .unwrap_or_else(|| panic!("brand.{name}")),
        None => base,
    };
    let h = hex.trim_start_matches('#');
    let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap();
    Rgba::new(b(0), b(2), b(4), alpha as u8)
}

#[test]
fn tokens_json_parses_and_all_semantic_tokens_resolve() {
    let v = json();
    for (section, names, light, dark) in [
        (
            "semantic",
            &Palette::NAMES[..],
            &LIGHT as &dyn Get,
            &DARK as &dyn Get,
        ),
        (
            "syntax",
            &SyntaxPalette::NAMES[..],
            &LIGHT_SYNTAX,
            &DARK_SYNTAX,
        ),
        ("hues", &HuePalette::NAMES[..], &LIGHT_HUES, &DARK_HUES),
    ] {
        for (mode, pal) in [("light", light), ("dark", dark)] {
            let table = v[section][mode].as_object().expect("table");
            let table: serde_json::Map<String, Value> = table
                .iter()
                .filter(|(k, _)| !k.starts_with('$'))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            assert_eq!(table.len(), names.len(), "{section}.{mode} token count");
            for name in names {
                let raw = table[*name]
                    .as_str()
                    .unwrap_or_else(|| panic!("{section}.{mode}.{name}"));
                let want = resolve(&v, raw);
                assert_eq!(
                    pal.get_token(name),
                    Some(want),
                    "{section}.{mode}.{name} = {raw}"
                );
            }
        }
    }
}

trait Get {
    fn get_token(&self, name: &str) -> Option<Rgba>;
}
impl Get for Palette {
    fn get_token(&self, name: &str) -> Option<Rgba> {
        self.get(name)
    }
}
impl Get for SyntaxPalette {
    fn get_token(&self, name: &str) -> Option<Rgba> {
        self.get(name)
    }
}
impl Get for HuePalette {
    fn get_token(&self, name: &str) -> Option<Rgba> {
        self.get(name)
    }
}

#[test]
fn spec_palette_values_are_unchanged() {
    // F.3 and F.4 values; guards against silently editing a spec hex.
    use brand::*;
    let hex = |c: Rgba| format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b);
    assert_eq!(hex(RICE), "#FBF8F1");
    assert_eq!(hex(RICE_PAPER2), "#E6DFD0");
    assert_eq!(hex(EARTH), "#2B2420");
    assert_eq!(hex(EARTH2), "#4A3F37");
    assert_eq!(hex(TERRACOTTA), "#7A4A2E");
    assert_eq!(hex(VERMILION), "#C8372D");
    assert_eq!(hex(TURMERIC), "#E3A21A");
    assert_eq!(hex(MARIGOLD), "#D9822B");
    assert_eq!(hex(LEAF), "#3E7B4F");
    assert_eq!(hex(INDIGO), "#2E3A87");
    assert_eq!(hex(VERMILION_DARK), "#E0574C");
    assert_eq!(hex(LEAF_DARK), "#6FAE7F");
    assert_eq!(hex(INDIGO_DARK), "#8C98E8");
    // Crisp Studio light & dark surfaces.
    assert_eq!(hex(LIGHT.canvas_bg), "#FFFFFF");
    assert_eq!(hex(DARK.canvas_bg), "#14161A");
    assert_eq!(hex(LIGHT.grid_dot), "#D8DCE3");
    assert_eq!(hex(DARK.grid_dot), "#282C34");
    assert_eq!(LIGHT.motif_stroke.a, 20); // 8 %
    assert_eq!(DARK.motif_stroke.a, 20); // 8 %
}

#[test]
fn error_is_never_vermilion() {
    for p in [&LIGHT, &DARK] {
        assert_ne!(p.error, brand::VERMILION);
        assert_ne!(p.error, brand::VERMILION_DARK);
    }
}

#[test]
fn every_token_class_has_a_colour_in_both_appearances() {
    for appearance in [Appearance::Light, Appearance::Dark] {
        let t = Theme::new(appearance);
        for class in ALL_CLASSES {
            let c = t.syntax_rgba(class);
            assert_eq!(c.a, 255, "{class:?} must be opaque");
            assert_eq!(t.syntax_color(class), c.color32());
        }
    }
    assert_eq!(SyntaxPalette::NAMES.len(), ALL_CLASSES.len());
}

#[test]
fn style_uses_spec_sizes_and_tokens() {
    for appearance in [Appearance::Light, Appearance::Dark] {
        let t = Theme::new(appearance);
        let s = t.style();
        assert_eq!(s.text_styles[&TextStyle::Body].size, 13.0);
        assert_eq!(s.text_styles[&TextStyle::Small].size, 11.0);
        assert_eq!(s.visuals.hyperlink_color, t.link());
        assert_eq!(s.visuals.selection.stroke.color, t.accent());
        assert_eq!(s.visuals.panel_fill, t.panel_bg());
        assert_eq!(
            s.visuals.widgets.inactive.corner_radius,
            CornerRadius::same(5)
        );
        assert!(
            s.visuals.widgets.inactive.bg_stroke.is_empty(),
            "resting controls have no stroke"
        );
        assert_eq!(s.visuals.dark_mode, appearance.is_dark());
        assert_eq!(s.visuals.error_fg_color, t.error());
        assert_eq!(s.text_styles[&TextStyle::Heading].size, DISPLAY_SIZE);
        assert_eq!(s.text_styles[&TextStyle::Monospace].size, MONO_SIZE);
        assert_eq!(
            s.visuals.widgets.noninteractive.bg_stroke.color,
            t.separator()
        );
        assert!(!s.visuals.indent_has_left_vline);
        assert!(!s.visuals.collapsing_header_frame);
        assert_eq!(
            s.visuals.menu_corner_radius,
            CornerRadius::same(RADIUS_POPUP)
        );
        assert_eq!(
            s.visuals.window_corner_radius,
            CornerRadius::same(RADIUS_XL)
        );
        assert_eq!(s.spacing.button_padding, egui::vec2(10.0, 5.0));
        // Journey tests click at fixed coordinates: item spacing must not move.
        assert_eq!(s.spacing.item_spacing, egui::vec2(8.0, 6.0));
        assert_eq!(s.spacing.interact_size, egui::vec2(36.0, 24.0));
        assert_eq!(
            s.visuals.window_stroke,
            Stroke::new(1.0, t.border()),
            "popups and windows have a 1 px border"
        );
        assert_eq!(s.visuals.popup_shadow, t.popup_shadow());
        assert_eq!(s.visuals.window_shadow, t.window_shadow());
        assert_eq!(s.interaction.tooltip_delay, 0.35);
    }
}

#[test]
fn radii_follow_the_roles() {
    assert_eq!(
        (CORNER_RADIUS, RADIUS_ROW, RADIUS_POPUP, RADIUS_XL),
        (5, 4, 8, 10)
    );
}

#[test]
fn only_floating_things_have_a_shadow_and_it_is_the_popup_shadow() {
    let light = Theme::new(Appearance::Light);
    let dark = Theme::new(Appearance::Dark);
    let want = |a| egui::Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(a),
    };
    assert_eq!(light.popup_shadow(), want(24));
    assert_eq!(dark.popup_shadow(), want(90));
    for level in 0..=3 {
        assert_eq!(light.shadow(level), light.popup_shadow());
    }
    let w = light.window_shadow();
    assert_eq!((w.offset, w.blur), ([0, 8], 24));
}

#[test]
fn band_tokens_match_the_design() {
    let hex = |c: Rgba| format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b);
    assert_eq!(hex(LIGHT.band), "#1E222A");
    assert_eq!(hex(DARK.band), "#111317");
    assert_eq!(hex(LIGHT.band_edge), "#14171D");
    assert_eq!(hex(DARK.band_edge), "#0B0C0F");
    assert_eq!(hex(LIGHT.band_text), "#FFFFFF");
    assert_eq!(hex(DARK.band_text), "#F8FAFC");
    assert_eq!(hex(LIGHT.band_accent), "#818CF8");
    assert_eq!(hex(DARK.band_accent), "#818CF8");
    assert_eq!(LIGHT.band_text_muted.a, 173); // 68 %
    assert_eq!(DARK.band_text_muted.a, 163); // 64 %
    assert_eq!(hex(LIGHT.panel_bg), "#F7F8FA");
    assert_eq!(hex(DARK.panel_bg), "#1E2127");
    assert_eq!(LIGHT.gutter_bg, LIGHT.panel_bg);
    assert_eq!(DARK.gutter_bg, Color32::from_rgb(0x1A, 0x1D, 0x22));
    assert_eq!(hex(LIGHT.error), "#D70015");
}

#[test]
fn font_falls_back_to_proportional_without_the_families() {
    let ctx = egui::Context::default();
    for (role, size) in [
        (Role::Title, 15.0),
        (Role::Heading, 12.0),
        (Role::HeadingLarge, 13.0),
        (Role::Body, 13.0),
        (Role::Label, 11.0),
    ] {
        let f = font(&ctx, role);
        assert_eq!(f.family, egui::FontFamily::Proportional, "{role:?}");
        assert_eq!(f.size, size, "{role:?}");
    }
    assert_eq!(font(&ctx, Role::Code).family, egui::FontFamily::Monospace);
}

#[test]
fn font_uses_the_registered_semibold_and_rounded_families() {
    let ctx = egui::Context::default();
    let mut defs = egui::FontDefinitions::default();
    for name in [FONT_SEMIBOLD, FONT_ROUNDED] {
        defs.families
            .insert(egui::FontFamily::Name(name.into()), vec!["Hack".into()]);
    }
    ctx.set_fonts(defs);
    let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
    out.textures_delta.clear();
    assert_eq!(
        font(&ctx, Role::Title).family,
        egui::FontFamily::Name(FONT_ROUNDED.into())
    );
    assert_eq!(
        font(&ctx, Role::HeadingLarge).family,
        egui::FontFamily::Name(FONT_SEMIBOLD.into())
    );
}

#[test]
fn apply_and_preference_round_trip() {
    let ctx = egui::Context::default();
    let theme = AppearancePreference::Dark.apply(&ctx);
    assert_eq!(theme.appearance, Appearance::Dark);
    assert!(ctx.global_style().visuals.dark_mode);
    let theme = AppearancePreference::Light.apply(&ctx);
    assert_eq!(theme.appearance, Appearance::Light);
    Theme::new(Appearance::Dark).apply(&ctx);
    assert_eq!(ctx.theme(), egui::Theme::Dark);
    for p in AppearancePreference::ALL {
        assert_eq!(AppearancePreference::parse(p.as_str()), Some(p));
    }
    assert_eq!(AppearancePreference::parse("sepia"), None);
    assert_eq!(Appearance::from_system(&ctx), Appearance::Light);
}

#[test]
fn preview_renders_in_both_appearances() {
    for appearance in [Appearance::Light, Appearance::Dark] {
        let t = Theme::new(appearance);
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_style(t.style());
            preview_with(ui, &t);
        });
        out.textures_delta.clear();
    }
}

// ---- WCAG AA contrast over the token table ----------------------------------------------------

const TEXT: f64 = 4.5;
const GLYPH: f64 = 3.0;

/// Pairs that must pass: (foreground token, background token, minimum ratio).
/// Foreground alpha is ignored; translucent tokens are checked separately below.
const PAIRS: &[(&str, &str, f64)] = &[
    // Body text on every surface it is drawn on.
    ("textPrimary", "panelBg", TEXT),
    ("textPrimary", "panelBgAlt", TEXT),
    ("textPrimary", "controlBg", TEXT),
    ("textPrimary", "controlFill", TEXT),
    ("textPrimary", "controlHover", TEXT),
    ("textPrimary", "controlActive", TEXT),
    ("textPrimary", "canvasBg", TEXT),
    ("textPrimary", "editorBg", TEXT),
    ("textSecondary", "panelBg", TEXT),
    ("textSecondary", "panelBgAlt", TEXT),
    ("textSecondary", "editorBg", TEXT),
    // The threshold band.
    ("bandText", "band", TEXT),
    ("bandTextMuted", "band", TEXT),
    ("bandAccent", "band", GLYPH),
    // The code gutter's line numbers on the editor surface.
    ("lineNumber", "editorBg", GLYPH),
    ("textSecondary", "controlBg", TEXT),
    ("link", "panelBg", TEXT),
    ("link", "canvasBg", TEXT),
    ("link", "editorBg", TEXT),
    ("success", "canvasBg", TEXT),
    ("success", "editorBg", TEXT),
    ("warningText", "panelBg", TEXT),
    ("warningText", "editorBg", TEXT),
    ("onAccent", "accent", TEXT),
    // Cards, code gutter.
    ("textPrimary", "cardBg", TEXT),
    ("textSecondary", "cardBg", TEXT),
    ("accent", "cardBg", GLYPH),
    ("lineNumber", "gutterBg", GLYPH),
    // Error text (problems list, status bar). macOS system red, per F.3.
    ("error", "panelBg", TEXT),
    ("error", "canvasBg", TEXT),
    ("error", "editorBg", TEXT),
    // UI glyphs and graphics.
    ("accent", "canvasBg", GLYPH),
    ("accent", "panelBg", GLYPH),
    ("accent", "editorBg", GLYPH),
    ("accent", "controlFill", GLYPH),
    ("accent", "controlActive", GLYPH),
    ("accent", "handleFill", GLYPH),
    ("success", "panelBg", GLYPH),
    ("warning", "panelBg", GLYPH),
    ("error", "panelBg", GLYPH),
    ("error", "canvasBg", GLYPH),
    ("error", "editorBg", GLYPH),
    ("guide", "canvasBg", GLYPH),
    ("lineWork", "canvasBg", GLYPH),
    ("borderStrong", "panelBg", 1.5),
    // Colour system v2: canvas selection and the error chip.
    ("canvasSelect", "canvasBg", GLYPH),
    ("canvasSelect", "handleFill", GLYPH),
    ("canvasSelect", "minimapBg", GLYPH),
    ("textPrimary", "errorSoft", TEXT),
    ("error", "errorSoft", GLYPH),
];

/// Surfaces every hue may be drawn on (chrome panels, cards, rows, the floor).
const HUE_SURFACES: [&str; 5] = ["panelBg", "panelBgAlt", "cardBg", "canvasBg", "controlBg"];

#[test]
fn hues_meet_glyph_and_text_contrast_in_both_appearances() {
    let mut failures = Vec::new();
    for dark in [false, true] {
        let (p, h) = (pal(dark), if dark { &DARK_HUES } else { &LIGHT_HUES });
        for hue in Hue::ALL {
            let (vivid, soft, ink) = hue.rgba(h);
            assert_eq!((vivid.a, soft.a, ink.a), (255, 255, 255), "{hue:?} opaque");
            let mut check = |what: &str, r: f64, min: f64| {
                if r < min {
                    failures.push(format!("{hue:?} {what} dark={dark}: {r:.2} < {min}"));
                }
            };
            for s in HUE_SURFACES {
                let bg = p.get(s).unwrap();
                check(&format!("vivid on {s}"), vivid.contrast(bg), GLYPH);
                check(&format!("ink on {s}"), ink.contrast(bg), TEXT);
            }
            check("ink on soft", ink.contrast(soft), TEXT);
            check("vivid on soft", vivid.contrast(soft), GLYPH);
            check("textPrimary on soft", p.text_primary.contrast(soft), TEXT);
            // The band always uses the dark set; it is earth in both appearances.
            let band_vivid = hue.rgba(&DARK_HUES).0;
            check("band hue on band", band_vivid.contrast(p.band), GLYPH);
            // A tint has to read as a tint, not as the surface itself.
            if soft == p.panel_bg || soft == p.canvas_bg {
                failures.push(format!("{hue:?} soft equals panelBg, dark={dark}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "hue contrast:\n{}",
        failures.join("\n")
    );
}

#[test]
fn hue_accessors_wrap_and_match_the_tokens() {
    for appearance in [Appearance::Light, Appearance::Dark] {
        let t = Theme::new(appearance);
        assert_eq!(t.hue(0), t.hue(Hue::COUNT), "wraps");
        assert_eq!(t.hue(Hue::Teal.index()), t.hue_palette().teal.color32());
        assert_eq!(
            t.hue_soft(Hue::Leaf.index()),
            t.hue_palette().leaf_soft.color32()
        );
        assert_eq!(
            t.hue_ink(Hue::Jamun.index()),
            t.hue_palette().jamun_ink.color32()
        );
        assert_eq!(t.band_hue(1), DARK_HUES.turmeric.color32());
        let distinct: std::collections::HashSet<_> = (0..Hue::COUNT).map(|i| t.hue(i)).collect();
        assert_eq!(distinct.len(), Hue::COUNT, "eight distinct hues");
    }
    for (i, h) in Hue::ALL.iter().enumerate() {
        assert_eq!(h.index(), i);
        assert_eq!(Hue::of(i), *h);
    }
    // Error stays system red, distinct from every hue (and so from vermilion).
    for h in [&LIGHT_HUES, &DARK_HUES] {
        for hue in Hue::ALL {
            assert_ne!(hue.rgba(h).0, LIGHT.error);
            assert_ne!(hue.rgba(h).0, DARK.error);
        }
    }
}

/// A pair the spec's own values cannot satisfy. Recorded, not silently fixed: the hex values are
/// the designer's (F.3). `floor` is the lowest ratio we accept for it; the test also fails if the
/// pair starts passing, so the entry gets removed.
struct KnownException {
    dark: bool,
    fg: &'static str,
    bg: &'static str,
    min: f64,
    floor: f64,
    why: &'static str,
}

const KNOWN_EXCEPTIONS: &[KnownException] = &[
    KnownException {
        dark: true,
        fg: "accent",
        bg: "controlFill",
        min: GLYPH,
        floor: 2.8,
        why: "Dark resting controls sit on the stone panel (#362D27), so their fill must be lighter \
              than it; the fixed brand accent #E0574C is then 2.9:1 on it. Selected controls use \
              accentSoft, never controlFill; focus uses the ring and halo.",
    },
    KnownException {
        dark: true,
        fg: "error",
        bg: "panelBg",
        min: TEXT,
        floor: 3.9,
        why: "F.3 mandates the standard macOS system red for errors; on the dark stone panel \
              (#362D27) it is 3.95:1 as body text. Errors are always paired with an icon and a \
              message in primary text, never colour alone.",
    },
    KnownException {
        dark: true,
        fg: "onAccent",
        bg: "accent",
        min: TEXT,
        floor: 4.0,
        why: "F.4 dark accent #E0574C is only 4.1:1 against Earth Floor text (3.5:1 against rice). \
              Primary-button labels in dark mode are below 4.5:1; keep them bold and 13 pt+.",
    },
    KnownException {
        dark: false,
        fg: "warning",
        bg: "panelBg",
        min: GLYPH,
        floor: 1.8,
        why: "F.3 turmeric #E3A21A is 1.9:1 on light panels. Use it only as a fill with a text-safe \
              label (warningText), never as a lone glyph.",
    },
    KnownException {
        dark: true,
        fg: "error",
        bg: "canvasBg",
        min: TEXT,
        floor: 4.4,
        why: "F.3 mandates the standard macOS system red for errors; as body text it is below 4.5:1. Errors are always paired with an icon and a message in primary text, never colour alone.",
    },
    KnownException {
        dark: true,
        fg: "error",
        bg: "editorBg",
        min: TEXT,
        floor: 4.4,
        why: "F.3 mandates the standard macOS system red for errors; as body text it is below 4.5:1. Errors are always paired with an icon and a message in primary text, never colour alone.",
    },
];

fn pal(dark: bool) -> &'static Palette {
    if dark {
        &DARK
    } else {
        &LIGHT
    }
}

fn exception(dark: bool, fg: &str, bg: &str, min: f64) -> Option<&'static KnownException> {
    KNOWN_EXCEPTIONS
        .iter()
        .find(|e| e.dark == dark && e.fg == fg && e.bg == bg && e.min == min)
}

#[test]
fn contrast_meets_wcag_aa_except_documented_pairs() {
    let mut stale = Vec::new();
    let mut failures = Vec::new();
    for dark in [false, true] {
        let p = pal(dark);
        for &(fg, bg, min) in PAIRS {
            let (f, b) = (p.get(fg).unwrap(), p.get(bg).unwrap());
            let ratio = f.contrast(b);
            match exception(dark, fg, bg, min) {
                Some(e) => {
                    if ratio >= min {
                        stale.push(format!(
                            "{fg}/{bg} dark={dark} now passes ({ratio:.2}); remove the exception"
                        ));
                    }
                    assert!(
                        ratio >= e.floor,
                        "{fg}/{bg} dark={dark}: {ratio:.2} below recorded floor {}",
                        e.floor
                    );
                    eprintln!(
                        "known exception: {fg} on {bg} dark={dark} = {ratio:.2}:1 (< {min}). {}",
                        e.why
                    );
                }
                None if ratio < min => {
                    failures.push(format!("{fg} on {bg} dark={dark}: {ratio:.2} < {min}"))
                }
                None => {}
            }
        }
    }
    assert!(
        failures.is_empty(),
        "contrast failures:\n{}",
        failures.join("\n")
    );
    assert!(stale.is_empty(), "stale exceptions:\n{}", stale.join("\n"));
}

#[test]
fn syntax_colours_meet_text_contrast_on_the_editor_background() {
    for (dark, syn) in [(false, &LIGHT_SYNTAX), (true, &DARK_SYNTAX)] {
        let bg = pal(dark).editor_bg;
        for name in SyntaxPalette::NAMES {
            let ratio = syn.get(name).unwrap().contrast(bg);
            assert!(ratio >= TEXT, "syntax.{name} dark={dark}: {ratio:.2}");
        }
    }
}

#[test]
fn translucent_tokens_composite_to_visible_selection() {
    for dark in [false, true] {
        let p = pal(dark);
        for bg in [p.canvas_bg, p.panel_bg] {
            let tinted = p.selection_fill.over(bg);
            // The tint must be perceptible but leave the accent outline readable on top of it.
            assert!(
                tinted.contrast(bg) > 1.1,
                "selection tint invisible, dark={dark}"
            );
            assert!(
                p.accent.contrast(tinted) >= GLYPH,
                "accent outline on tint, dark={dark}"
            );
        }
    }
}

#[test]
fn selected_label_text_contrast_is_recorded() {
    // egui draws selected text (tabs, selected list rows, selected text in the editor) in
    // `selection.stroke.color` (the accent) on `selection.bg_fill` (the tint). Measure and bound it.
    for dark in [false, true] {
        let p = pal(dark);
        let r = p.accent.contrast(p.selection_fill.over(p.panel_bg));
        eprintln!("accent text on selection tint on panel, dark={dark}: {r:.2}:1");
        assert!(r >= GLYPH, "dark={dark}: {r:.2}");
    }
}

mod props {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn contrast_is_symmetric_and_bounded(a: [u8; 3], b: [u8; 3]) {
            let (x, y) = (Rgba::new(a[0], a[1], a[2], 255), Rgba::new(b[0], b[1], b[2], 255));
            let r = x.contrast(y);
            prop_assert!((1.0..=21.0 + 1e-9).contains(&r));
            prop_assert!((r - y.contrast(x)).abs() < 1e-12);
        }

        #[test]
        fn over_is_opaque_and_bounded(a: [u8; 4], b: [u8; 3]) {
            let fg = Rgba::new(a[0], a[1], a[2], a[3]);
            let bg = Rgba::new(b[0], b[1], b[2], 255);
            let o = fg.over(bg);
            prop_assert_eq!(o.a, 255);
            if a[3] == 255 { prop_assert_eq!(o, Rgba::new(a[0], a[1], a[2], 255)); }
            if a[3] == 0 { prop_assert_eq!(o, bg); }
        }
    }
}

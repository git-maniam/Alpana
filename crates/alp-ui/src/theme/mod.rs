//! Brand theme (spec Appendix F, section 7.9).
//!
//! Colours come from `resources/brand/tokens.json` through the generated [`brand`] module and are
//! exposed as semantic accessors on [`Theme`]. See docs/UI_DIRECTION.md, CR-011.
//! Neutral surfaces and indigo controls are shared across appearances. The eight
//! pigment hues are reserved for artwork, gallery categories and semantic details.
//! No fonts are loaded here: [`Theme::style`] only sets sizes on the text styles the application
//! installed, and [`font`] picks the semibold and rounded families when the app registered them.

pub mod brand;
pub mod chrome;
mod preview;

use alp_mermaid_common::highlight::TokenClass;
use egui::{Color32, Context, CornerRadius, Margin, Stroke, Style, TextStyle};

use brand::{HuePalette, Palette, Rgba, SyntaxPalette};

/// One of the eight pigment hues of colour system v2 (docs/UI_DIRECTION.md section 8): the
/// natural powders a kolam is drawn with. Chrome only; diagrams and exports never use them.
/// The order is the categorical order of [`Theme::hue`], chosen so neighbours differ in both
/// hue and lightness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hue {
    /// Kumkum vermilion.
    Vermilion,
    /// Turmeric yellow.
    Turmeric,
    /// Neem leaf green.
    Leaf,
    /// Indigo.
    Indigo,
    /// Lotus pink.
    Lotus,
    /// Teal.
    Teal,
    /// Marigold orange.
    Marigold,
    /// Jamun (Indian blackberry) violet.
    Jamun,
}

impl Hue {
    /// Number of hues.
    pub const COUNT: usize = 8;
    /// Every hue in categorical order.
    pub const ALL: [Hue; Hue::COUNT] = [
        Hue::Vermilion,
        Hue::Turmeric,
        Hue::Leaf,
        Hue::Indigo,
        Hue::Lotus,
        Hue::Teal,
        Hue::Marigold,
        Hue::Jamun,
    ];

    /// The hue at categorical index `i`, wrapping.
    pub fn of(i: usize) -> Hue {
        Hue::ALL[i % Hue::COUNT]
    }

    /// This hue's categorical index.
    pub fn index(self) -> usize {
        self as usize
    }

    /// (vivid, soft, ink) of this hue in `p`.
    fn rgba(self, p: &HuePalette) -> (Rgba, Rgba, Rgba) {
        match self {
            Hue::Vermilion => (p.vermilion, p.vermilion_soft, p.vermilion_ink),
            Hue::Turmeric => (p.turmeric, p.turmeric_soft, p.turmeric_ink),
            Hue::Leaf => (p.leaf, p.leaf_soft, p.leaf_ink),
            Hue::Indigo => (p.indigo, p.indigo_soft, p.indigo_ink),
            Hue::Lotus => (p.lotus, p.lotus_soft, p.lotus_ink),
            Hue::Teal => (p.teal, p.teal_soft, p.teal_ink),
            Hue::Marigold => (p.marigold, p.marigold_soft, p.marigold_ink),
            Hue::Jamun => (p.jamun, p.jamun_soft, p.jamun_ink),
        }
    }
}

pub use preview::{preview, preview_with};

/// Body text size in points (spec: 13 pt).
pub const BODY_SIZE: f32 = 13.0;
/// Small text size in points (spec: 11 pt).
pub const SMALL_SIZE: f32 = 11.0;
/// Caption text size in points (badges, counters).
pub const CAPTION_SIZE: f32 = 10.0;
/// Title text size in points (panel and element titles).
pub const TITLE_SIZE: f32 = 15.0;
/// Heading text size in points ([`Role::Heading`]).
pub const HEADING_SIZE: f32 = 12.0;
/// Large heading text size in points ([`Role::HeadingLarge`]: tabs, gallery categories).
pub const HEADING_LARGE_SIZE: f32 = 13.0;
/// Display text size in points ([`TextStyle::Heading`]).
pub const DISPLAY_SIZE: f32 = 20.0;
/// Monospace text size in points.
pub const MONO_SIZE: f32 = 12.0;

/// Spacing scale: 2 pt.
pub const S1: f32 = 2.0;
/// Spacing scale: 4 pt.
pub const S2: f32 = 4.0;
/// Spacing scale: 6 pt.
pub const S3: f32 = 6.0;
/// Spacing scale: 8 pt.
pub const S4: f32 = 8.0;
/// Spacing scale: 12 pt.
pub const S5: f32 = 12.0;
/// Spacing scale: 16 pt.
pub const S6: f32 = 16.0;
/// Spacing scale: 24 pt.
pub const S7: f32 = 24.0;

/// Corner radius, in points, of buttons, fields, combos and palette cells.
pub const CORNER_RADIUS: u8 = 5;
/// Row radius: list rows, menu items, the canvas selection outline.
pub const RADIUS_ROW: u8 = 4;
/// Popup radius: menus, tooltips, the minimap, the canvas notice and gallery wells.
pub const RADIUS_POPUP: u8 = 8;
/// Extra large radius: windows and dialogs.
pub const RADIUS_XL: u8 = 10;
/// Small radius of the old floating-card look. Kept until WP-5 removes its last users.
pub const RADIUS_SM: u8 = 6;
/// Large radius of the old floating-card look. Kept until WP-5 removes its last users.
pub const RADIUS_LG: u8 = 12;

/// Font family name of the semibold UI face (SF Pro, wght 590), registered by the app.
pub const FONT_SEMIBOLD: &str = "ui-semibold";
/// Font family name of the rounded title face (SF Rounded, wght 600), registered by the app.
pub const FONT_ROUNDED: &str = "ui-rounded";

/// A typographic role of the chrome (docs/UI_DIRECTION.md section 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// Document and panel titles: SF Rounded semibold, 15 pt.
    Title,
    /// Section headings and the like: SF Pro semibold, 12 pt.
    Heading,
    /// Tabs and gallery categories: SF Pro semibold, 13 pt.
    HeadingLarge,
    /// Body text: SF Pro, 13 pt.
    Body,
    /// Labels and facts: SF Pro, 11 pt.
    Label,
    /// Code: SF Mono (Menlo fallback), 12 pt.
    Code,
}

/// The [`egui::FontId`] of `role`. When the semibold or rounded family is not registered (the app
/// loads fonts at startup; tests do not) this falls back to the proportional family, so it is
/// always safe to call.
pub fn font(ctx: &Context, role: Role) -> egui::FontId {
    let named = |name: &str, size: f32| {
        let family = egui::FontFamily::Name(name.into());
        if ctx.fonts(|f| f.families().contains(&family)) {
            egui::FontId::new(size, family)
        } else {
            egui::FontId::proportional(size)
        }
    };
    match role {
        Role::Title => named(FONT_ROUNDED, TITLE_SIZE),
        Role::Heading => named(FONT_SEMIBOLD, HEADING_SIZE),
        Role::HeadingLarge => named(FONT_SEMIBOLD, HEADING_LARGE_SIZE),
        Role::Body => egui::FontId::proportional(BODY_SIZE),
        Role::Label => egui::FontId::proportional(SMALL_SIZE),
        Role::Code => egui::FontId::monospace(MONO_SIZE),
    }
}

/// Which colour set is in use. The canvas can follow it even where the OS has no Dark Mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Appearance {
    /// Rice paper canvas, light panels.
    #[default]
    Light,
    /// Earth floor canvas with rice-white line work, dark panels.
    Dark,
}

impl Appearance {
    /// The OS appearance as reported by egui, or [`Appearance::Light`] when unknown (macOS before 10.14).
    pub fn from_system(ctx: &Context) -> Self {
        ctx.system_theme()
            .map_or(Appearance::Light, Self::from_egui)
    }

    /// Maps an egui theme to the matching appearance.
    pub fn from_egui(theme: egui::Theme) -> Self {
        match theme {
            egui::Theme::Dark => Appearance::Dark,
            egui::Theme::Light => Appearance::Light,
        }
    }

    /// The egui theme with the same name.
    pub fn to_egui(self) -> egui::Theme {
        match self {
            Appearance::Dark => egui::Theme::Dark,
            Appearance::Light => egui::Theme::Light,
        }
    }

    /// True for [`Appearance::Dark`].
    pub fn is_dark(self) -> bool {
        self == Appearance::Dark
    }
}

/// The user's appearance setting: follow the system or force one appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppearancePreference {
    /// Follow the operating system.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl AppearancePreference {
    /// All choices, in menu order.
    pub const ALL: [AppearancePreference; 3] = [Self::System, Self::Light, Self::Dark];

    /// Resolves the preference to a concrete appearance.
    pub fn resolve(self, ctx: &Context) -> Appearance {
        match self {
            Self::System => Appearance::from_system(ctx),
            Self::Light => Appearance::Light,
            Self::Dark => Appearance::Dark,
        }
    }

    /// Stable lowercase key for the preferences file.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// Parses [`AppearancePreference::as_str`] output; unknown text yields `None`.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == s)
    }

    /// Installs the Alpana style for both egui themes, hands the choice to egui (so a System
    /// preference keeps following the OS live) and returns the resolved [`Theme`].
    pub fn apply(self, ctx: &Context) -> Theme {
        ctx.set_style_of(egui::Theme::Light, Theme::new(Appearance::Light).style());
        ctx.set_style_of(egui::Theme::Dark, Theme::new(Appearance::Dark).style());
        ctx.set_theme(match self {
            Self::System => egui::ThemePreference::System,
            Self::Light => egui::ThemePreference::Light,
            Self::Dark => egui::ThemePreference::Dark,
        });
        Theme::new(self.resolve(ctx))
    }
}

macro_rules! accessors {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        $(
            $(#[$doc])*
            pub fn $name(&self) -> Color32 {
                self.palette().$name.color32()
            }
        )*
    };
}

/// Semantic colours and the egui style for one [`Appearance`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Theme {
    /// Which palette the accessors read.
    pub appearance: Appearance,
}

impl Theme {
    /// A theme for the given appearance.
    pub fn new(appearance: Appearance) -> Self {
        Self { appearance }
    }

    /// The raw semantic palette (tokens as [`Rgba`]).
    pub fn palette(&self) -> &'static Palette {
        match self.appearance {
            Appearance::Light => &brand::LIGHT,
            Appearance::Dark => &brand::DARK,
        }
    }

    /// The raw syntax palette.
    pub fn syntax_palette(&self) -> &'static SyntaxPalette {
        match self.appearance {
            Appearance::Light => &brand::LIGHT_SYNTAX,
            Appearance::Dark => &brand::DARK_SYNTAX,
        }
    }

    accessors! {
        /// Canvas background in the active appearance.
        canvas_bg,
        /// Canvas dot grid (the pulli echo).
        grid_dot,
        /// Default line work on the canvas.
        line_work,
        /// Primary accent: indigo. Selection, focus rings, primary buttons.
        accent,
        /// Text and glyphs drawn on top of [`Theme::accent`].
        on_accent,
        /// Success states (valid Mermaid).
        success,
        /// Links and information.
        link,
        /// Empty-state motif stroke, already carrying its low alpha (never exported).
        motif_stroke,
        /// Window and panel background.
        panel_bg,
        /// Toolbars, status bar and code blocks inside panels.
        panel_bg_alt,
        /// Code editor background.
        editor_bg,
        /// Text field background.
        control_bg,
        /// Button fill at rest.
        control_fill,
        /// Button fill under the pointer.
        control_hover,
        /// Button fill while pressed or open.
        control_active,
        /// Hairlines and separators.
        border,
        /// Borders of hovered controls.
        border_strong,
        /// Body text.
        text_primary,
        /// Secondary and disabled-looking text.
        text_secondary,
        /// Translucent tint for selected elements on the canvas and in lists.
        selection_fill,
        /// Fill of resize and connection handles (stroked with the accent).
        handle_fill,
        /// Smart guides and snapping hints.
        guide,
        /// Minimap background.
        minimap_bg,
        /// Errors: macOS system red, never vermilion.
        error,
        /// Warnings: turmeric. For text use [`Theme::warning_text`].
        warning,
        /// Text-safe warning colour.
        warning_text,
        /// The "Mermaid" format label under a gallery card: magenta.
        format_mermaid,
        /// The "Python" format label under a gallery card: cobalt blue.
        format_python,
        /// Raised card surface (gallery cards, floating pills, palette hover).
        card_bg,
        /// Hairline between sections and bars; softer than [`Theme::border`].
        separator,
        /// Soft accent wash for selected rows, segments and toolbar toggles.
        accent_soft,
        /// Halo around a focused control (drawn outside the control).
        focus_halo,
        /// Code editor gutter background.
        gutter_bg,
        /// Code editor line numbers.
        line_number,
        /// Band behind the caret line in the code editor.
        current_line,
        /// Gallery creeper band stroke (never exported).
        brand_band,
        /// Document toolbar surface.
        band,
        /// One pixel line under the band (dark appearance only).
        band_edge,
        /// Text and glyphs on the band.
        band_text,
        /// Muted text and glyphs on the band.
        band_text_muted,
        /// Hover wash on the band.
        band_hover,
        /// Pressed wash on the band.
        band_pressed,
        /// Text field fill on the band.
        band_field,
        /// Active toolbar control.
        band_accent,
        /// Indigo outlines, handles, marquee edge and minimap viewport.
        canvas_select,
        /// Translucent canvas selection wash (marquee, drop target).
        canvas_select_fill,
        /// Opaque error tint behind error chips and error rows.
        error_soft,
        /// Suggested neutral fill for explicit inspector edits.
        fill_neutral,
        /// Suggested indigo fill for explicit inspector edits.
        fill_indigo,
        /// Suggested teal fill for explicit inspector edits.
        fill_teal,
        /// Suggested amber fill for explicit inspector edits.
        fill_amber,
        /// Suggested rose fill for explicit inspector edits.
        fill_rose,
        /// Suggested lavender fill for explicit inspector edits.
        fill_lavender,
    }

    /// The raw hue palette (colour system v2).
    pub fn hue_palette(&self) -> &'static HuePalette {
        match self.appearance {
            Appearance::Light => &brand::LIGHT_HUES,
            Appearance::Dark => &brand::DARK_HUES,
        }
    }

    /// The vivid form of hue `i` (wraps modulo [`Hue::COUNT`]): glyphs, strokes, bindus and dots.
    /// At least 3:1 on panels, cards and the floor.
    pub fn hue(&self, i: usize) -> Color32 {
        Hue::of(i).rgba(self.hue_palette()).0.color32()
    }

    /// The opaque soft tint of hue `i`: chip, row and header fills.
    pub fn hue_soft(&self, i: usize) -> Color32 {
        Hue::of(i).rgba(self.hue_palette()).1.color32()
    }

    /// The text-safe form of hue `i`: at least 4.5:1 on [`Theme::hue_soft`] and on panels.
    pub fn hue_ink(&self, i: usize) -> Color32 {
        Hue::of(i).rgba(self.hue_palette()).2.color32()
    }

    /// Hue `i` for the threshold band, adapting to light or dark frosted glass.
    pub fn band_hue(&self, i: usize) -> Color32 {
        Hue::of(i).rgba(self.hue_palette()).0.color32()
    }

    /// Shadow of everything that floats (menus, popups, tooltips, the canvas notice): `[0, 4]`,
    /// blur 16, black at 24 (light) or 90 (dark). Nothing docked has a shadow.
    pub fn popup_shadow(&self) -> egui::Shadow {
        egui::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(if self.appearance.is_dark() { 90 } else { 24 }),
        }
    }

    /// Shadow of windows and dialogs: `[0, 8]`, blur 24.
    pub fn window_shadow(&self) -> egui::Shadow {
        egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(if self.appearance.is_dark() { 90 } else { 24 }),
        }
    }

    /// Legacy elevation scale; every level now returns [`Theme::popup_shadow`].
    // Not `#[deprecated]`: the editor and the app still call it, and clippy runs with `-D warnings`.
    // WP-5 deletes it.
    pub fn shadow(&self, _level: u8) -> egui::Shadow {
        self.popup_shadow()
    }

    /// Selection tint (alias of [`Theme::selection_fill`]).
    pub fn selection(&self) -> Color32 {
        self.selection_fill()
    }

    /// Handle fill (alias of [`Theme::handle_fill`]).
    pub fn handle(&self) -> Color32 {
        self.handle_fill()
    }

    /// Colour of a syntax-highlight token class.
    pub fn syntax_color(&self, class: TokenClass) -> Color32 {
        self.syntax_rgba(class).color32()
    }

    /// Like [`Theme::syntax_color`] but as an [`Rgba`] token.
    pub fn syntax_rgba(&self, class: TokenClass) -> Rgba {
        let s = self.syntax_palette();
        match class {
            TokenClass::Plain => s.plain,
            TokenClass::Header => s.header,
            TokenClass::Frontmatter => s.frontmatter,
            TokenClass::Directive => s.directive,
            TokenClass::Comment => s.comment,
            TokenClass::Keyword => s.keyword,
            TokenClass::Identifier => s.identifier,
            TokenClass::String => s.string,
            TokenClass::MarkdownString => s.markdown_string,
            TokenClass::Operator => s.operator,
            TokenClass::Number => s.number,
            TokenClass::Date => s.date,
            TokenClass::Color => s.color,
            TokenClass::Metadata => s.metadata,
            TokenClass::Error => s.error,
        }
    }

    /// Builds the egui [`Style`] for this appearance: spacing, 13 pt body and 11 pt small text,
    /// native-like control fills, vermilion selection and focus ring. Fonts are not touched.
    pub fn style(&self) -> Style {
        let dark = self.appearance.is_dark();
        let mut style = Style {
            visuals: if dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            },
            ..Style::default()
        };

        for (ts, size) in [
            (TextStyle::Small, SMALL_SIZE),
            (TextStyle::Body, BODY_SIZE),
            (TextStyle::Button, BODY_SIZE),
            (TextStyle::Heading, DISPLAY_SIZE),
            (TextStyle::Monospace, MONO_SIZE),
        ] {
            if let Some(f) = style.text_styles.get_mut(&ts) {
                f.size = size;
            }
        }

        let sp = &mut style.spacing;
        sp.item_spacing = egui::vec2(8.0, 6.0);
        sp.button_padding = egui::vec2(10.0, 5.0);
        sp.interact_size = egui::vec2(36.0, 24.0);
        sp.window_margin = Margin::same(12);
        sp.menu_margin = Margin::same(6);
        sp.indent = 16.0;
        sp.scroll = egui::style::ScrollStyle::floating();
        style.interaction.tooltip_delay = 0.35;

        let radius = CornerRadius::same(CORNER_RADIUS);
        let v = &mut style.visuals;
        v.dark_mode = dark;
        v.override_text_color = None;
        v.weak_text_color = Some(self.text_secondary());
        v.hyperlink_color = self.link();
        v.faint_bg_color = self.panel_bg_alt();
        v.extreme_bg_color = self.control_bg();
        v.text_edit_bg_color = Some(self.control_bg());
        v.code.bg_color = self.panel_bg_alt();
        v.code.stroke = Stroke::new(1.0, self.border());
        v.code.corner_radius = CornerRadius::same(4);
        v.warn_fg_color = self.warning_text();
        v.error_fg_color = self.error();
        v.panel_fill = self.panel_bg();
        v.window_fill = self.card_bg();
        v.window_stroke = Stroke::new(1.0, self.border());
        v.window_corner_radius = CornerRadius::same(RADIUS_XL);
        v.menu_corner_radius = CornerRadius::same(RADIUS_POPUP);
        v.indent_has_left_vline = false;
        v.collapsing_header_frame = false;
        v.window_shadow = self.window_shadow();
        v.popup_shadow = self.popup_shadow();
        v.slider_trailing_fill = true;
        v.text_cursor.stroke = Stroke::new(2.0, self.accent());

        // egui paints selected text and the focus outline of a text field with these two.
        v.selection.bg_fill = self.selection_fill();
        v.selection.stroke = Stroke::new(1.0, self.accent());

        let w = &mut v.widgets;
        let text = Stroke::new(1.0, self.text_primary());
        w.noninteractive.bg_fill = self.panel_bg();
        w.noninteractive.weak_bg_fill = self.panel_bg();
        w.noninteractive.bg_stroke = Stroke::new(1.0, self.separator());
        w.noninteractive.fg_stroke = text;
        w.inactive.bg_fill = self.control_fill();
        w.inactive.weak_bg_fill = self.control_fill();
        w.inactive.bg_stroke = Stroke::NONE;
        w.inactive.fg_stroke = text;
        w.hovered.bg_fill = self.control_hover();
        w.hovered.weak_bg_fill = self.control_hover();
        w.hovered.bg_stroke = Stroke::NONE;
        w.hovered.fg_stroke = text;
        w.active.bg_fill = self.control_active();
        w.active.weak_bg_fill = self.control_active();
        w.active.bg_stroke = Stroke::NONE;
        w.active.fg_stroke = text;
        w.open.bg_fill = self.control_active();
        w.open.weak_bg_fill = self.control_active();
        w.open.bg_stroke = Stroke::NONE;
        w.open.fg_stroke = text;
        for wv in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
        ] {
            wv.corner_radius = radius;
            wv.expansion = 0.0;
        }
        style
    }

    /// Makes this the style of the whole app: installs it for the egui theme of this appearance
    /// and forces that theme. Prefer [`AppearancePreference::apply`] for a user-facing setting.
    pub fn apply(&self, ctx: &Context) {
        let egui_theme = self.appearance.to_egui();
        ctx.set_style_of(egui_theme, self.style());
        ctx.set_theme(egui_theme);
    }
}

#[cfg(test)]
mod tests;

//! Brand theme (spec Appendix F, section 7.9).
//!
//! Colours come from `resources/brand/tokens.json` through the generated [`brand`] module and are
//! exposed as semantic accessors on [`Theme`]. Panels use neutral, native-looking macOS greys;
//! the canvas and the code editor use rice paper (light) and earth floor (dark); vermilion is the
//! accent for selection and focus. No fonts are loaded here: [`Theme::style`] only sets sizes on
//! the text styles that the application already installed.

pub mod brand;
pub mod chrome;
mod preview;

use alp_mermaid_common::highlight::TokenClass;
use egui::{Color32, Context, CornerRadius, Margin, Stroke, Style, TextStyle};

use brand::{Palette, Rgba, SyntaxPalette};

pub use preview::{preview, preview_with};

/// Body text size in points (spec: 13 pt).
pub const BODY_SIZE: f32 = 13.0;
/// Small text size in points (spec: 11 pt).
pub const SMALL_SIZE: f32 = 11.0;
/// Caption text size in points (badges, counters).
pub const CAPTION_SIZE: f32 = 10.0;
/// Title text size in points (panel and element titles).
pub const TITLE_SIZE: f32 = 15.0;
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

/// Corner radius, in points, of buttons and other controls.
pub const CORNER_RADIUS: u8 = 8;
/// Small radius: list rows, small thumbs, focus rings.
pub const RADIUS_SM: u8 = 6;
/// Large radius: cards, floating panels, menus, tooltips and the minimap.
pub const RADIUS_LG: u8 = 12;
/// Extra large radius: windows and dialogs.
pub const RADIUS_XL: u8 = 14;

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
        /// Canvas background: rice paper (light) or earth floor (dark).
        canvas_bg,
        /// Canvas dot grid (the pulli echo).
        grid_dot,
        /// Default line work on the canvas: earth on light, rice-white on dark (F.2 #2).
        line_work,
        /// Primary accent: vermilion. Selection, focus rings, primary buttons.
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
    }

    /// A soft drop shadow. Level 1 is a resting card, 2 a floating panel, 3 a lifted (hovered)
    /// card or a popup. Panel-sized shadows stay within 8 pt so a panel gutter does not clip them.
    pub fn shadow(&self, level: u8) -> egui::Shadow {
        let dark = self.appearance.is_dark();
        let (offset, blur, light_a) = match level {
            0 | 1 => (1, 6, 14u8),
            2 => (2, 12, 26),
            _ => (6, 20, 40),
        };
        egui::Shadow {
            offset: [0, offset],
            blur,
            spread: 0,
            color: Color32::from_black_alpha(if dark { light_a * 3 } else { light_a }),
        }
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
        v.window_stroke = Stroke::NONE;
        v.window_corner_radius = CornerRadius::same(RADIUS_XL);
        v.menu_corner_radius = CornerRadius::same(RADIUS_LG);
        v.indent_has_left_vline = false;
        v.collapsing_header_frame = false;
        let shadow_alpha = if dark { 130 } else { 42 };
        v.window_shadow = egui::Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(shadow_alpha),
        };
        v.popup_shadow = egui::Shadow {
            offset: [0, 6],
            blur: 20,
            spread: 0,
            color: Color32::from_black_alpha(shadow_alpha),
        };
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

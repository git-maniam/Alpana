//! Mermaid's `base` theme: the palette is derived from `primaryColor`, `background`,
//! `noteBkgColor`, `lineColor` and the other seeds the way `theme-base.js` (mermaid 12.3.0) does,
//! then every `themeVariables` entry replaces its derived value. Colour maths follows khroma
//! (`adjust`, `lighten`, `darken`, `invert`).
//!
//! `BaseVars::get` answers with Mermaid's variable names; `mermaid_theme::build` turns those into
//! a [`Theme`](crate::mermaid_theme::Theme).

use std::cell::RefCell;
use std::collections::HashMap;

use crate::mermaid_theme::{darken, hsl_to_rgb, is_dark, lighten, parse_color, to_hsl};
use crate::Color;

/// A user override source: `themeVariables.<name>` as text.
pub type UserVars<'a> = &'a dyn Fn(&str) -> Option<String>;

/// khroma `adjust` on HSL channels.
fn adjust(c: Color, dh: f64, ds: f64, dl: f64) -> Color {
    let (h, s, l) = to_hsl(c);
    let (r, g, b) = hsl_to_rgb(
        h + dh,
        (s + ds).clamp(0.0, 100.0),
        (l + dl).clamp(0.0, 100.0),
    );
    Color(r, g, b, c.3)
}

/// khroma `adjust` on RGB channels.
fn adjust_rgb(c: Color, d: i32) -> Color {
    let f = |v: u8| (v as i32 + d).clamp(0, 255) as u8;
    Color(f(c.0), f(c.1), f(c.2), c.3)
}

/// khroma `invert` at full weight.
fn invert(c: Color) -> Color {
    Color(255 - c.0, 255 - c.1, 255 - c.2, c.3)
}

/// `mkBorder` from `theme-helpers.js`.
fn mk_border(c: Color, dark: bool) -> Color {
    if dark {
        adjust(c, 0.0, -40.0, 10.0)
    } else {
        adjust(c, 0.0, -40.0, -10.0)
    }
}

fn named(s: &str) -> Color {
    parse_color(s).unwrap_or(Color(0, 0, 0, 255))
}

/// Variables of the `base` theme after user overrides.
pub struct BaseVars<'a> {
    user: UserVars<'a>,
    memo: RefCell<HashMap<String, Option<Color>>>,
    dark: bool,
}

impl<'a> BaseVars<'a> {
    /// A base theme with `user` overrides (`darkMode: true` flips the dark derivations).
    pub fn new(user: UserVars<'a>) -> Self {
        let dark = user("darkMode").is_some_and(|v| v.trim() == "true");
        BaseVars {
            user,
            memo: RefCell::new(HashMap::new()),
            dark,
        }
    }

    fn user_color(&self, k: &str) -> Option<Color> {
        (self.user)(k).and_then(|v| parse_color(&v))
    }

    /// The final value of `k`: the user's raw value, else the derived one.
    pub fn get(&self, k: &str) -> Option<Color> {
        self.user_color(k).or_else(|| self.calc(k))
    }

    /// The value other derivations see (user value, else derived; `cScaleN` and `gitN` are shifted).
    fn calc(&self, k: &str) -> Option<Color> {
        if let Some(c) = self.memo.borrow().get(k) {
            return *c;
        }
        // khroma keeps hue and saturation when lightness hits 100, so `cScale8` (`l: +150`) is
        // finished in HSL rather than through the clamped RGB colour.
        if k == "cScale8" && self.user_color(k).is_none() {
            let (h, s, l) = to_hsl(self.c("primaryColor"));
            let end = if self.dark { 75.0 } else { 25.0 };
            let (r, g, b) = hsl_to_rgb(h + 210.0, s, (l + 150.0).min(100.0) - end);
            let v = Some(Color(r, g, b, 255));
            self.memo.borrow_mut().insert(k.to_string(), v);
            return v;
        }
        let v = self.user_color(k).or_else(|| self.derive(k));
        let v = match (index_of(k, "cScale"), index_of(k, "git"), v) {
            (Some(i), _, Some(c)) if !k.starts_with("cScaleInv") && i < 12 => {
                Some(darken_or(c, self.dark, 75.0, 25.0))
            }
            (_, Some(i), Some(c)) if i < 8 && k.len() == 4 => Some(if self.dark {
                lighten(c, 25.0)
            } else {
                darken(c, 25.0)
            }),
            _ => v,
        };
        self.memo.borrow_mut().insert(k.to_string(), v);
        v
    }

    fn c(&self, k: &str) -> Color {
        self.calc(k).unwrap_or(Color(0, 0, 0, 255))
    }

    fn derive(&self, k: &str) -> Option<Color> {
        let d = self.dark;
        let c = |n: &str| self.c(n);
        let out = match k {
            "background" => named("#f4f4f4"),
            "primaryColor" => named("#fff4dd"),
            "noteBkgColor" => named("#fff5ad"),
            "noteTextColor" => named("#333"),
            "primaryTextColor" => named(if d { "#eee" } else { "#333" }),
            "secondaryColor" => adjust(c("primaryColor"), -120.0, 0.0, 0.0),
            "tertiaryColor" => adjust(c("primaryColor"), 180.0, 0.0, 5.0),
            "primaryBorderColor" => mk_border(c("primaryColor"), d),
            "secondaryBorderColor" => mk_border(c("secondaryColor"), d),
            "tertiaryBorderColor" => mk_border(c("tertiaryColor"), d),
            "noteBorderColor" => mk_border(c("noteBkgColor"), d),
            "secondaryTextColor" => invert(c("secondaryColor")),
            "tertiaryTextColor" => invert(c("tertiaryColor")),
            "lineColor" => invert(c("background")),
            "textColor" | "nodeTextColor" | "actorTextColor" => c("primaryTextColor"),
            "nodeBkg"
            | "mainBkg"
            | "actorBkg"
            | "sectionBkgColor2"
            | "taskBkgColor"
            | "activeTaskBorderColor"
            | "requirementBackground"
            | "tagLabelBackground" => c("primaryColor"),
            "nodeBorder"
            | "actorBorder"
            | "taskBorderColor"
            | "requirementBorderColor"
            | "tagLabelBorder" => c("primaryBorderColor"),
            "clusterBkg" | "sectionBkgColor" => c("tertiaryColor"),
            "clusterBorder" => c("tertiaryBorderColor"),
            "titleColor" => c("tertiaryTextColor"),
            "edgeLabelBackground" => {
                if d {
                    darken(c("secondaryColor"), 30.0)
                } else {
                    c("secondaryColor")
                }
            }
            "flowContainerStroke" => c("secondaryBorderColor"),
            "actorLineColor" | "labelBoxBorderColor" => c("actorBorder"),
            "labelBoxBkgColor" => c("actorBkg"),
            "signalColor"
            | "signalTextColor"
            | "taskTextColor"
            | "taskTextOutsideColor"
            | "taskTextLightColor"
            | "taskTextDarkColor" => c("textColor"),
            "labelTextColor" | "loopTextColor" => c("actorTextColor"),
            "activationBorderColor" => darken(c("secondaryColor"), 10.0),
            "activationBkgColor" | "commitLabelBackground" => c("secondaryColor"),
            "sequenceNumberColor" => invert(c("lineColor")),
            "altSectionBkgColor" => named("white"),
            "excludeBkgColor" => named("#eeeeee"),
            "activeTaskBkgColor" => lighten(c("primaryColor"), 23.0),
            "gridColor" | "doneTaskBkgColor" => named("lightgrey"),
            "doneTaskBorderColor" => named("grey"),
            "critBorderColor" => named("#ff8888"),
            "critBkgColor" | "todayLineColor" => named("red"),
            "vertLineColor" => named("navy"),
            "taskTextClickableColor" => named("#003163"),
            "attributeBackgroundColorOdd" => named("#ffffff"),
            "attributeBackgroundColorEven" => named("#f2f2f2"),
            "compositeBackground" => c("background"),
            "compositeTitleBackground" => c("mainBkg"),
            "innerEndBackground" => c("nodeBorder"),
            "specialStateColor" | "relationColor" => c("lineColor"),
            "relationLabelBackground" => c("edgeLabelBackground"),
            "commitLabelColor" => c("secondaryTextColor"),
            "tagLabelColor" => c("primaryTextColor"),
            "scaleLabelColor" => c("labelTextColor"),
            "branchLabelColor" => {
                if d {
                    named("black")
                } else {
                    c("labelTextColor")
                }
            }
            "cScale0" => c("primaryColor"),
            "cScale1" => c("secondaryColor"),
            "cScale2" => c("tertiaryColor"),
            "cScale3" => adjust(c("primaryColor"), 30.0, 0.0, 0.0),
            "cScale4" => adjust(c("primaryColor"), 60.0, 0.0, 0.0),
            "cScale5" => adjust(c("primaryColor"), 90.0, 0.0, 0.0),
            "cScale6" => adjust(c("primaryColor"), 120.0, 0.0, 0.0),
            "cScale7" => adjust(c("primaryColor"), 150.0, 0.0, 0.0),
            "cScale8" => adjust(c("primaryColor"), 210.0, 0.0, 150.0),
            "cScale9" => adjust(c("primaryColor"), 270.0, 0.0, 0.0),
            "cScale10" => adjust(c("primaryColor"), 300.0, 0.0, 0.0),
            "cScale11" => adjust(c("primaryColor"), 330.0, 0.0, 0.0),
            "git0" => c("primaryColor"),
            "git1" => c("secondaryColor"),
            "git2" => c("tertiaryColor"),
            "git3" => adjust(c("primaryColor"), -30.0, 0.0, 0.0),
            "git4" => adjust(c("primaryColor"), -60.0, 0.0, 0.0),
            "git5" => adjust(c("primaryColor"), -90.0, 0.0, 0.0),
            "git6" => adjust(c("primaryColor"), 60.0, 0.0, 0.0),
            "git7" => adjust(c("primaryColor"), 120.0, 0.0, 0.0),
            "fillType0" => c("primaryColor"),
            "fillType1" => c("secondaryColor"),
            "fillType2" => adjust(c("primaryColor"), 64.0, 0.0, 0.0),
            "fillType3" => adjust(c("secondaryColor"), 64.0, 0.0, 0.0),
            "fillType4" => adjust(c("primaryColor"), -64.0, 0.0, 0.0),
            "fillType5" => adjust(c("secondaryColor"), -64.0, 0.0, 0.0),
            "fillType6" => adjust(c("primaryColor"), 128.0, 0.0, 0.0),
            "fillType7" => adjust(c("secondaryColor"), 128.0, 0.0, 0.0),
            "quadrant1Fill" => c("primaryColor"),
            "quadrant2Fill" => adjust_rgb(c("primaryColor"), 5),
            "quadrant3Fill" => adjust_rgb(c("primaryColor"), 10),
            "quadrant4Fill" => adjust_rgb(c("primaryColor"), 15),
            "quadrant1TextFill"
            | "quadrantPointTextFill"
            | "quadrantXAxisTextFill"
            | "quadrantYAxisTextFill"
            | "quadrantTitleFill" => c("primaryTextColor"),
            "quadrant2TextFill" => adjust_rgb(c("primaryTextColor"), -5),
            "quadrant3TextFill" => adjust_rgb(c("primaryTextColor"), -10),
            "quadrant4TextFill" => adjust_rgb(c("primaryTextColor"), -15),
            "quadrantInternalBorderStrokeFill" | "quadrantExternalBorderStrokeFill" => {
                c("primaryBorderColor")
            }
            _ => return self.derive_indexed(k),
        };
        Some(out)
    }

    /// `cScaleInvN`, `cScaleLabelN`, `gitInvN` and `gitBranchLabelN`.
    fn derive_indexed(&self, k: &str) -> Option<Color> {
        if let Some(i) = index_of(k, "cScaleInv") {
            return Some(invert(self.c(&format!("cScale{i}"))));
        }
        if index_of(k, "cScaleLabel").is_some() {
            return Some(self.c("scaleLabelColor"));
        }
        if let Some(i) = index_of(k, "gitInv") {
            return Some(invert(self.c(&format!("git{i}"))));
        }
        if index_of(k, "gitBranchLabel").is_some() {
            return Some(self.c("branchLabelColor"));
        }
        None
    }

    /// Whether the resolved background reads as dark.
    pub fn background_is_dark(&self) -> bool {
        is_dark(self.c("background"))
    }
}

fn darken_or(c: Color, dark: bool, if_dark: f64, otherwise: f64) -> Color {
    darken(c, if dark { if_dark } else { otherwise })
}

/// The trailing index of `k` when it is exactly `prefix` + digits.
fn index_of(k: &str, prefix: &str) -> Option<usize> {
    k.strip_prefix(prefix)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &str) -> Option<String> {
        None
    }

    fn near(a: Option<Color>, css: &str) {
        let (a, b) = (a.expect("resolved"), parse_color(css).expect("css"));
        let d = |x: u8, y: u8| (x as i32 - y as i32).abs() <= 2;
        assert!(
            d(a.0, b.0) && d(a.1, b.1) && d(a.2, b.2),
            "{a:?} vs {css} {b:?}"
        );
    }

    #[test]
    fn defaults_match_mermaid() {
        // Values printed by mermaid 12.3.0's `getThemeVariables()` for the base theme.
        let b = BaseVars::new(&none);
        near(b.get("primaryColor"), "#fff4dd");
        near(b.get("lineColor"), "#0b0b0b");
        near(
            b.get("secondaryColor"),
            "hsl(-79.4117647059, 100%, 93.3333333333%)",
        );
        near(b.get("cScale3"), "hsl(70.5882352941, 100%, 68.3333333333%)");
        near(b.get("cScale8"), "hsl(250.5882352941, 100%, 75%)");
        near(
            b.get("noteBorderColor"),
            "hsl(52.6829268293, 60%, 73.9215686275%)",
        );
        near(b.get("git3"), "hsl(10.5882352941, 100%, 68.3333333333%)");
        near(b.get("quadrant2Fill"), "#fff9e2");
        assert!(!b.background_is_dark());
    }

    #[test]
    fn overrides_flow_into_derived_values() {
        // `getThemeVariables({ primaryColor: "#ff0000", lineColor: "#00aa00", background: "#112233" })`.
        let user = |k: &str| match k {
            "primaryColor" => Some("#ff0000".to_string()),
            "lineColor" => Some("#00aa00".to_string()),
            "background" => Some("#112233".to_string()),
            _ => None,
        };
        let b = BaseVars::new(&user);
        near(b.get("secondaryColor"), "hsl(-120, 100%, 50%)");
        near(b.get("cScale1"), "hsl(-120, 100%, 25%)");
        near(b.get("fillType2"), "hsl(64, 100%, 50%)");
        near(b.get("primaryBorderColor"), "hsl(0, 60%, 40%)");
        near(b.get("tertiaryColor"), "hsl(180, 100%, 55%)");
        assert_eq!(b.get("lineColor"), Some(Color(0, 0xaa, 0, 255)));
        assert!(b.background_is_dark());
    }
}

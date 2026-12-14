//! The "Alpana (base)" theme presets (spec §13.4).
//!
//! A preset is not a Mermaid theme: choosing one writes `theme: base` plus `themeVariables`,
//! which every Mermaid renderer understands. Colours come from the brand constants, so the
//! hex strings below are produced, never typed.

use serde_json::{json, Map, Value};

use crate::theme::brand::{self, Rgba};

/// Menu value of the dark preset.
pub const RICE_ON_EARTH: &str = "alpana-rice-on-earth";
/// Menu value of the light preset.
pub const FESTIVAL: &str = "alpana-festival";
/// Menu value shown when `theme: base` carries variables that match no preset.
pub const CUSTOM_BASE: &str = "custom-base";

/// `#rrggbb`.
fn hex(c: Rgba) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
}

/// `c` at `percent` opacity over `bg`.
fn mix(c: Rgba, percent: u8, bg: Rgba) -> Rgba {
    Rgba::new(c.r, c.g, c.b, (u16::from(percent) * 255 / 100) as u8).over(bg)
}

/// The `themeVariables` of a preset, or `None` for an unknown value.
pub fn variables(preset: &str) -> Option<Map<String, Value>> {
    let v = match preset {
        RICE_ON_EARTH => {
            let (rice, earth) = (brand::RICE, brand::EARTH);
            let panel = mix(brand::EARTH2, 50, earth);
            json!({
                "darkMode": true,
                "background": hex(earth),
                "primaryColor": hex(panel),
                "primaryTextColor": hex(rice),
                "primaryBorderColor": hex(rice),
                "lineColor": hex(rice),
                "secondaryColor": hex(brand::EARTH2),
                "tertiaryColor": hex(earth),
                "noteBkgColor": hex(brand::TURMERIC),
                "noteTextColor": hex(earth),
                "fontFamily": "trebuchet ms, verdana, arial, sans-serif",
            })
        }
        FESTIVAL => {
            let rice = brand::RICE;
            let scale = [
                brand::VERMILION,
                brand::TURMERIC,
                brand::LEAF,
                brand::INDIGO,
                brand::TERRACOTTA,
                brand::MARIGOLD,
            ];
            let mut m = json!({
                "background": hex(rice),
                "primaryColor": hex(rice),
                "primaryTextColor": hex(brand::EARTH),
                "primaryBorderColor": hex(brand::VERMILION),
                "lineColor": hex(brand::TERRACOTTA),
                "secondaryColor": hex(mix(brand::TURMERIC, 40, rice)),
                "tertiaryColor": hex(mix(brand::LEAF, 12, rice)),
                "noteBkgColor": hex(mix(brand::TURMERIC, 40, rice)),
                "noteTextColor": hex(brand::EARTH),
            });
            let o = m.as_object_mut()?;
            for (i, c) in scale.iter().enumerate() {
                o.insert(format!("cScale{i}"), Value::String(hex(*c)));
                o.insert(format!("pie{}", i + 1), Value::String(hex(*c)));
            }
            m
        }
        _ => return None,
    };
    match v {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

/// Every preset as `(menu value, label)`.
pub fn all() -> [(&'static str, String); 2] {
    [
        (
            RICE_ON_EARTH,
            alp_i18n::tr("inspector-theme-preset-rice-on-earth"),
        ),
        (FESTIVAL, alp_i18n::tr("inspector-theme-preset-festival")),
    ]
}

/// Which menu entry describes `theme` plus `theme_variables` (as read from the frontmatter):
/// a preset when the variables are exactly its, [`CUSTOM_BASE`] for any other variables on
/// `base`, and the theme name itself otherwise.
pub fn current(theme: &str, theme_variables: Option<&Value>) -> String {
    let vars = theme_variables
        .and_then(Value::as_object)
        .filter(|m| !m.is_empty());
    match (theme, vars) {
        ("base", Some(m)) => [RICE_ON_EARTH, FESTIVAL]
            .into_iter()
            .find(|p| variables(p).as_ref() == Some(m))
            .unwrap_or(CUSTOM_BASE)
            .to_owned(),
        _ => theme.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colour(vars: &Map<String, Value>, key: &str) -> Rgba {
        let h = vars[key].as_str().unwrap().trim_start_matches('#');
        let n = u32::from_str_radix(h, 16).unwrap();
        Rgba::new((n >> 16) as u8, (n >> 8) as u8, n as u8, 255)
    }

    #[test]
    fn node_text_meets_wcag_aa_in_both_presets() {
        for p in [RICE_ON_EARTH, FESTIVAL] {
            let v = variables(p).unwrap();
            let ratio = colour(&v, "primaryTextColor").contrast(colour(&v, "primaryColor"));
            assert!(ratio >= 4.5, "{p}: {ratio:.2}");
            let note = colour(&v, "noteTextColor").contrast(colour(&v, "noteBkgColor"));
            assert!(note >= 4.5, "{p} note: {note:.2}");
        }
    }

    #[test]
    fn the_menu_recognises_presets_and_custom_variables() {
        let v = Value::Object(variables(FESTIVAL).unwrap());
        assert_eq!(current("base", Some(&v)), FESTIVAL);
        let mut edited = variables(FESTIVAL).unwrap();
        edited.insert("lineColor".into(), Value::from("#000000"));
        assert_eq!(current("base", Some(&Value::Object(edited))), CUSTOM_BASE);
        assert_eq!(current("base", None), "base");
        assert_eq!(current("forest", Some(&v)), "forest");
        assert!(variables("nope").is_none());
    }
}

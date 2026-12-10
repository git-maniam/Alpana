//! Effective Mermaid configuration (spec §6.4, §6.5).
//!
//! Pure functions over `serde_json::Value`; no I/O. Frontmatter, directives and site config are
//! all passed in as JSON objects, so the YAML/JSON5 parsing lives elsewhere.
//!
//! Precedence, highest first:
//! 1. frontmatter `config` (a diagram-scoped key beats a global key),
//! 2. `%%{init}%%` directives (same rule),
//! 3. app site config (same rule),
//! 4. the per-kind defaults from [`KindDefaults`],
//! 5. the global defaults (`theme: default`, `look: classic`).

use serde_json::Value;

use crate::defaults::KindDefaults;

/// Global default theme (precedence level 5).
pub const GLOBAL_THEME: &str = "default";
/// Global default look (precedence level 5).
pub const GLOBAL_LOOK: &str = "classic";
/// Global default layout engine (precedence level 5) for types that name none.
pub const GLOBAL_LAYOUT: &str = "dagre";

/// Valid values of the `theme` key (§6.5). `null` is written as the string `"null"`.
pub const THEMES: &[&str] = &[
    "default",
    "base",
    "dark",
    "forest",
    "neutral",
    "neo",
    "neo-dark",
    "redux",
    "redux-dark",
    "redux-color",
    "redux-dark-color",
    "null",
];

/// Valid values of the `look` key (§6.5).
pub const LOOKS: &[&str] = &["classic", "neo", "handDrawn"];

/// Valid values of the `layout` key (§6.5). Which are valid depends on the diagram type.
pub const LAYOUTS: &[&str] = &[
    "elk",
    "elk.stress",
    "elk.force",
    "elk.mrtree",
    "elk.sporeOverlap",
    "elk.box",
    "elk.rectpacking",
    "dagre",
    "grid",
    "layered",
    "cose-bilkent",
    "tidy-tree",
];

/// Valid values of the `logLevel` key; numeric 0–5 is also accepted by Mermaid.
pub const LOG_LEVELS: &[&str] = &["trace", "debug", "info", "warn", "error", "fatal"];

/// Keys Mermaid treats as secure: they cannot be overridden from a diagram's own text, so the
/// inspector shows them read-only and warns when a file sets them (§6.5).
pub const SECURE_KEYS: &[&str] = &[
    "secure",
    "securityLevel",
    "startOnLoad",
    "maxTextSize",
    "suppressErrorRendering",
    "maxEdges",
];

/// Config keys that scope a block of settings to one diagram type (§6.5 "Diagram-specific
/// blocks"; per-type details are in §12).
pub const DIAGRAM_BLOCK_KEYS: &[&str] = &[
    "agentflow",
    "architecture",
    "block",
    "c4",
    "class",
    "er",
    "flowchart",
    "gantt",
    "gitGraph",
    "journey",
    "kanban",
    "mindmap",
    "packet",
    "pie",
    "quadrantChart",
    "radar",
    "requirement",
    "sankey",
    "sequence",
    "state",
    "swimlane",
    "timeline",
    "treemap",
    "usecase",
    "venn",
    "xyChart",
];

/// Config keys whose v12 defaults are theme `redux-color` and look `neo` (§6.4).
pub const REDUX_NEO_KEYS: &[&str] = &[
    "agentflow",
    "flowchart",
    "swimlane",
    "class",
    "er",
    "requirement",
    "sequence",
    "state",
    "usecase",
    "venn",
];

/// Value type of a top-level config key, for the inspector and completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigType {
    /// One of a fixed list of strings.
    Enum(&'static [&'static str]),
    /// `true` or `false`.
    Bool,
    /// A number.
    Number,
    /// A number or a string such as `16px`.
    NumberOrString,
    /// A single-line string.
    String,
    /// A multi-line string (editor with several lines).
    MultilineString,
    /// A nested object (a per-key editor is shown).
    Map,
}

/// Description of one top-level config key (§6.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigKeySpec {
    /// The key as written in YAML or JSON.
    pub key: &'static str,
    /// What kind of value it takes.
    pub ty: ConfigType,
    /// Help text shown in the inspector.
    pub notes: &'static str,
}

const fn spec(key: &'static str, ty: ConfigType, notes: &'static str) -> ConfigKeySpec {
    ConfigKeySpec { key, ty, notes }
}

/// The top-level keys the inspector must expose (§6.5), in display order.
pub const TOP_LEVEL_KEYS: &[ConfigKeySpec] = &[
    spec(
        "theme",
        ConfigType::Enum(THEMES),
        "Only `base` can be customised with themeVariables.",
    ),
    spec(
        "look",
        ConfigType::Enum(LOOKS),
        "Visual style of shapes and lines.",
    ),
    spec(
        "handDrawnSeed",
        ConfigType::Number,
        "0 means a random seed.",
    ),
    spec(
        "layout",
        ConfigType::Enum(LAYOUTS),
        "Which engines are valid depends on the diagram type.",
    ),
    spec(
        "themeVariables",
        ConfigType::Map,
        "Hex colours only; Mermaid ignores colour names. Only used by the `base` theme.",
    ),
    spec(
        "themeCSS",
        ConfigType::MultilineString,
        "Extra CSS injected into the SVG.",
    ),
    spec(
        "darkMode",
        ConfigType::Bool,
        "Derive colours for a dark background.",
    ),
    spec(
        "htmlLabels",
        ConfigType::Bool,
        "Root level; `flowchart.htmlLabels` is deprecated.",
    ),
    spec("fontFamily", ConfigType::String, "Font used for labels."),
    spec("altFontFamily", ConfigType::String, "Fallback font."),
    spec(
        "fontSize",
        ConfigType::NumberOrString,
        "Base font size in pixels.",
    ),
    spec(
        "markdownAutoWrap",
        ConfigType::Bool,
        "Wrap Markdown strings automatically.",
    ),
    spec("wrap", ConfigType::Bool, "Wrap long labels."),
    spec(
        "deterministicIds",
        ConfigType::Bool,
        "Recommended for version-controlled documents.",
    ),
    spec(
        "deterministicIDSeed",
        ConfigType::String,
        "Seed for deterministic ids.",
    ),
    spec(
        "maxTextSize",
        ConfigType::Number,
        "Secure key, default 50000. Renderers with defaults refuse larger diagrams.",
    ),
    spec(
        "maxEdges",
        ConfigType::Number,
        "Secure key, default 500. Renderers with defaults refuse larger diagrams.",
    ),
    spec(
        "logLevel",
        ConfigType::Enum(LOG_LEVELS),
        "Names, or numbers 0 to 5, are accepted.",
    ),
    spec("elk", ConfigType::Map, "ELK layout options."),
    spec("grid", ConfigType::Map, "Grid layout options."),
    spec("layered", ConfigType::Map, "Layered layout options (beta)."),
];

/// Looks up the spec for a top-level key.
pub fn key_spec(key: &str) -> Option<&'static ConfigKeySpec> {
    TOP_LEVEL_KEYS.iter().find(|s| s.key == key)
}

/// True if `key` is a secure key (see [`SECURE_KEYS`]).
pub fn is_secure_key(key: &str) -> bool {
    SECURE_KEYS.contains(&key)
}

/// The v12 per-kind defaults for a config key (§6.4), for kinds that do not need anything more
/// specific.
pub fn v12_defaults(config_key: &'static str) -> KindDefaults {
    let redux = REDUX_NEO_KEYS.contains(&config_key);
    let layout = match config_key {
        "flowchart" | "state" | "class" | "er" | "requirement" | "usecase" | "agentflow" => "elk",
        "swimlane" => "swimlane",
        "mindmap" => "cose-bilkent",
        _ => GLOBAL_LAYOUT,
    };
    KindDefaults {
        config_key,
        theme: if redux { "redux-color" } else { GLOBAL_THEME },
        look: if redux { "neo" } else { GLOBAL_LOOK },
        layout,
    }
}

/// Reads `path` from `root`, descending through objects only. An empty path returns `root`.
pub fn deep_get<'a>(root: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut cur = root;
    for seg in path {
        cur = cur.as_object()?.get(*seg)?;
    }
    Some(cur)
}

/// The three user-controlled config layers. Each is a JSON object (or `Null` when absent).
#[derive(Debug, Clone, Copy)]
pub struct ConfigSources<'a> {
    /// The `config:` map of the diagram's YAML frontmatter.
    pub frontmatter: &'a Value,
    /// All `%%{init: …}%%` directives merged into one object, later ones winning.
    pub directives: &'a Value,
    /// The app's site config (Preferences > Mermaid defaults).
    pub site: &'a Value,
}

/// Configuration resolved for one diagram.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveConfig {
    /// Layers from highest to lowest precedence.
    layers: [Value; 3],
    kind: KindDefaults,
}

impl EffectiveConfig {
    /// Builds the effective config from the three layers and the diagram type's defaults.
    pub fn resolve(sources: ConfigSources<'_>, kind: &KindDefaults) -> Self {
        Self {
            layers: [
                sources.frontmatter.clone(),
                sources.directives.clone(),
                sources.site.clone(),
            ],
            kind: *kind,
        }
    }

    /// The per-kind defaults this config was resolved with.
    pub fn kind(&self) -> &KindDefaults {
        &self.kind
    }

    /// Every candidate for `path`, in precedence order. In each layer the diagram-scoped key
    /// (`<config_key>.<path>`) comes before the global key.
    fn candidates(&self, path: &[&str]) -> Vec<&Value> {
        let scope = self.kind.config_key;
        let mut out = Vec::new();
        for layer in &self.layers {
            if let Some(v) = layer.get(scope).and_then(|v| deep_get(v, path)) {
                out.push(v);
            }
            if let Some(v) = deep_get(layer, path) {
                out.push(v);
            }
        }
        out
    }

    /// Deep lookup: the first value found for `path`, trying the diagram-scoped key and then the
    /// global key in each layer, highest-precedence layer first. Defaults are not consulted.
    pub fn get(&self, path: &[&str]) -> Option<&Value> {
        self.candidates(path).into_iter().next()
    }

    /// Like [`get`](Self::get) but looks only at the diagram-scoped block (`<config_key>.<path>`).
    pub fn get_scoped(&self, path: &[&str]) -> Option<&Value> {
        let scope = self.kind.config_key;
        self.layers
            .iter()
            .filter_map(|l| l.get(scope))
            .find_map(|v| deep_get(v, path))
    }

    /// Like [`get`](Self::get) but looks only at global keys, ignoring diagram-scoped blocks.
    pub fn get_global(&self, path: &[&str]) -> Option<&Value> {
        self.layers.iter().find_map(|l| deep_get(l, path))
    }

    /// First string found for a single-segment key, skipping values of the wrong type.
    fn string_key(&self, key: &str) -> Option<&str> {
        self.candidates(&[key]).into_iter().find_map(Value::as_str)
    }

    /// The theme in effect. An explicit `theme: null` is reported as `"null"`.
    pub fn theme(&self) -> &str {
        let found = self
            .candidates(&["theme"])
            .into_iter()
            .find_map(|v| match v {
                Value::String(s) => Some(s.as_str()),
                Value::Null => Some("null"),
                _ => None,
            });
        found.unwrap_or(if self.kind.theme.is_empty() {
            GLOBAL_THEME
        } else {
            self.kind.theme
        })
    }

    /// The look in effect (`classic`, `neo` or `handDrawn`).
    pub fn look(&self) -> &str {
        self.string_key("look")
            .unwrap_or(if self.kind.look.is_empty() {
                GLOBAL_LOOK
            } else {
                self.kind.look
            })
    }

    /// The layout engine in effect.
    pub fn layout(&self) -> &str {
        self.string_key("layout")
            .unwrap_or(if self.kind.layout.is_empty() {
                GLOBAL_LAYOUT
            } else {
                self.kind.layout
            })
    }

    /// The hand-drawn seed, or `None` for a random seed (key absent or `0`).
    pub fn hand_drawn_seed(&self) -> Option<u64> {
        let n = self
            .candidates(&["handDrawnSeed"])
            .into_iter()
            .find_map(|v| {
                v.as_u64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite() && *f >= 0.0 && *f <= u64::MAX as f64)
                        .map(|f| f as u64)
                })
            })?;
        (n != 0).then_some(n)
    }

    /// A boolean key, or `None` if unset or not a boolean.
    pub fn bool_key(&self, key: &str) -> Option<bool> {
        self.candidates(&[key]).into_iter().find_map(Value::as_bool)
    }

    /// True when `theme` is one of [`THEMES`].
    pub fn theme_is_known(&self) -> bool {
        THEMES.contains(&self.theme())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn flow() -> KindDefaults {
        v12_defaults("flowchart")
    }
    fn gantt() -> KindDefaults {
        v12_defaults("gantt")
    }
    fn resolve(fm: &Value, dir: &Value, site: &Value, kind: &KindDefaults) -> EffectiveConfig {
        EffectiveConfig::resolve(
            ConfigSources {
                frontmatter: fm,
                directives: dir,
                site,
            },
            kind,
        )
    }

    #[test]
    fn v12_defaults_match_spec() {
        for k in REDUX_NEO_KEYS {
            let d = v12_defaults(k);
            assert_eq!((d.theme, d.look), ("redux-color", "neo"), "{k}");
        }
        let g = gantt();
        assert_eq!((g.theme, g.look, g.layout), ("default", "classic", "dagre"));
        assert_eq!(v12_defaults("swimlane").layout, "swimlane");
        assert_eq!(v12_defaults("mindmap").layout, "cose-bilkent");
        assert_eq!(v12_defaults("flowchart").layout, "elk");
    }

    #[test]
    fn defaults_when_nothing_set() {
        let n = Value::Null;
        let c = resolve(&n, &n, &n, &flow());
        assert_eq!(c.theme(), "redux-color");
        assert_eq!(c.look(), "neo");
        assert_eq!(c.layout(), "elk");
        assert_eq!(c.hand_drawn_seed(), None);
        let c = resolve(&n, &n, &n, &gantt());
        assert_eq!(
            (c.theme(), c.look(), c.layout()),
            ("default", "classic", "dagre")
        );
    }

    #[test]
    fn empty_kind_defaults_fall_to_global() {
        let n = Value::Null;
        let k = KindDefaults {
            config_key: "x",
            theme: "",
            look: "",
            layout: "",
        };
        let c = resolve(&n, &n, &n, &k);
        assert_eq!(
            (c.theme(), c.look(), c.layout()),
            ("default", "classic", "dagre")
        );
    }

    #[test]
    fn precedence_matrix() {
        let fm = json!({"theme": "dark"});
        let dir = json!({"theme": "forest"});
        let site = json!({"theme": "neutral"});
        let n = Value::Null;
        assert_eq!(resolve(&fm, &dir, &site, &flow()).theme(), "dark");
        assert_eq!(resolve(&n, &dir, &site, &flow()).theme(), "forest");
        assert_eq!(resolve(&n, &n, &site, &flow()).theme(), "neutral");
        assert_eq!(resolve(&n, &n, &n, &flow()).theme(), "redux-color");
        assert_eq!(resolve(&fm, &n, &site, &flow()).theme(), "dark");
        assert_eq!(resolve(&fm, &dir, &n, &flow()).theme(), "dark");
    }

    #[test]
    fn scoped_beats_global_within_a_layer() {
        let fm = json!({"theme": "dark", "flowchart": {"theme": "forest"}});
        let n = Value::Null;
        assert_eq!(resolve(&fm, &n, &n, &flow()).theme(), "forest");
        assert_eq!(resolve(&fm, &n, &n, &gantt()).theme(), "dark");
    }

    #[test]
    fn layer_beats_scope_of_lower_layer() {
        let fm = json!({"look": "handDrawn"});
        let dir = json!({"flowchart": {"look": "classic"}});
        let n = Value::Null;
        assert_eq!(resolve(&fm, &dir, &n, &flow()).look(), "handDrawn");
    }

    #[test]
    fn wrong_types_are_skipped() {
        let fm = json!({"theme": 5, "look": ["x"], "layout": {"a": 1}});
        let site = json!({"theme": "dark", "look": "neo", "layout": "dagre"});
        let n = Value::Null;
        let c = resolve(&fm, &n, &site, &gantt());
        assert_eq!((c.theme(), c.look(), c.layout()), ("dark", "neo", "dagre"));
    }

    #[test]
    fn theme_null_is_reported() {
        let fm = json!({"theme": null});
        let n = Value::Null;
        let c = resolve(&fm, &n, &n, &flow());
        assert_eq!(c.theme(), "null");
        assert!(c.theme_is_known());
    }

    #[test]
    fn seed() {
        let n = Value::Null;
        let fm = json!({"handDrawnSeed": 42});
        assert_eq!(resolve(&fm, &n, &n, &flow()).hand_drawn_seed(), Some(42));
        let fm = json!({"handDrawnSeed": 0});
        assert_eq!(resolve(&fm, &n, &n, &flow()).hand_drawn_seed(), None);
        let fm = json!({"handDrawnSeed": -3});
        assert_eq!(resolve(&fm, &n, &n, &flow()).hand_drawn_seed(), None);
        let fm = json!({"handDrawnSeed": 7.0});
        assert_eq!(resolve(&fm, &n, &n, &flow()).hand_drawn_seed(), Some(7));
    }

    #[test]
    fn deep_get_and_scoped_lookup() {
        let fm = json!({"flowchart": {"nodeSpacing": 80, "x": {"y": true}}, "nodeSpacing": 10});
        let site = json!({"flowchart": {"rankSpacing": 30}});
        let n = Value::Null;
        let c = resolve(&fm, &n, &site, &flow());
        assert_eq!(c.get(&["nodeSpacing"]), Some(&json!(80)));
        assert_eq!(c.get_scoped(&["nodeSpacing"]), Some(&json!(80)));
        assert_eq!(c.get_global(&["nodeSpacing"]), Some(&json!(10)));
        assert_eq!(c.get(&["x", "y"]), Some(&json!(true)));
        assert_eq!(c.get(&["rankSpacing"]), Some(&json!(30)));
        assert_eq!(c.get(&["nothing", "here"]), None);
        assert_eq!(c.get_scoped(&["x", "y", "z"]), None);
        // another kind sees only the global key
        let c = resolve(&fm, &n, &site, &gantt());
        assert_eq!(c.get(&["nodeSpacing"]), Some(&json!(10)));
        assert_eq!(c.get(&["rankSpacing"]), None);
    }

    #[test]
    fn non_object_layers_are_harmless() {
        let junk = json!([1, 2, 3]);
        let s = json!("text");
        let c = resolve(&junk, &s, &json!(5), &flow());
        assert_eq!(c.theme(), "redux-color");
        assert_eq!(c.get(&["a"]), None);
        assert_eq!(c.bool_key("darkMode"), None);
    }

    #[test]
    fn tables_are_consistent() {
        assert!(key_spec("theme").is_some());
        assert!(key_spec("bogus").is_none());
        for s in TOP_LEVEL_KEYS {
            assert!(!s.notes.is_empty());
        }
        assert_eq!(key_spec("look").unwrap().ty, ConfigType::Enum(LOOKS),);
        assert!(is_secure_key("maxEdges") && !is_secure_key("theme"));
        for k in ["maxTextSize", "maxEdges"] {
            assert!(SECURE_KEYS.contains(&k) && key_spec(k).is_some());
        }
        let mut keys: Vec<_> = TOP_LEVEL_KEYS.iter().map(|s| s.key).collect();
        let n = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), n);
        assert!(THEMES.contains(&"redux-color") && LAYOUTS.contains(&"cose-bilkent"));
    }
}

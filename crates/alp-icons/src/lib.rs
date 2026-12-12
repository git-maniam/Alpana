//! Bundled icon packs for architecture diagrams (spec `docs/ENTERPRISE_HLD_SPEC.md` §6–§7,
//! ADR-0014).
//!
//! - **Registry:** [`registry()`] resolves a Mermaid icon code such as `aws:arch-amazon-ec2` to its
//!   sanitised SVG body. Packs are the Iconify JSON files that `cargo xtask icon-packs` writes to
//!   `resources/icon-packs/generated/`; they are embedded at build time and each prefix is
//!   decompressed on first use. A pack `<prefix>-dark` holds dark-appearance artwork under the
//!   same codes. `resources/icon-packs/aliases/<prefix>.tsv` maps superseded codes to preferred ones.
//! - **Appearance rule** ([`Resolved::pick`]): in dark appearance use the dark artwork when there is
//!   one; otherwise draw the light artwork on a light backing plate, so vendor artwork is never
//!   recoloured. Icons drawn in `currentColor` (Alpana's `shape:` pack) are tinted instead.
//! - **Rasteriser** (feature `raster`, on by default): [`rasterize`] renders an icon to straight-
//!   alpha RGBA with resvg. Callers cache the result (the canvas keeps GPU textures).
//!
//! This crate depends on no other workspace crate; no pack name appears in its source.

use std::collections::HashMap;
use std::io::Read as _;
use std::sync::{Arc, OnceLock};

mod packs {
    include!(concat!(env!("OUT_DIR"), "/packs.rs"));
}

#[cfg(feature = "raster")]
mod raster;
#[cfg(feature = "raster")]
pub use raster::{rasterize, Rgba, MAX_PX};

/// Pack that answers names written without a prefix (`cloud`, `database`, …).
pub const BUILTIN_PREFIX: &str = "builtin";

/// Suffix of the pack that holds dark-appearance artwork for `<prefix>`.
const DARK_SUFFIX: &str = "-dark";

/// One icon's artwork.
#[derive(Debug, Clone, PartialEq)]
pub struct Icon {
    /// View box width and height (origin is always 0 0).
    pub width: f64,
    pub height: f64,
    /// Sanitised SVG markup for the inside of `<svg viewBox="0 0 width height">`.
    pub body: Arc<str>,
}

impl Icon {
    /// True when the artwork takes its colour from the caller (`currentColor`).
    pub fn tintable(&self) -> bool {
        self.body.contains("currentColor")
    }

    /// A standalone SVG document for this icon, `currentColor` resolving to `tint`.
    pub fn svg_document(&self, tint: [u8; 3]) -> String {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" color="#{:02x}{:02x}{:02x}">{}</svg>"##,
            tint[0],
            tint[1],
            tint[2],
            self.body,
            w = self.width,
            h = self.height,
        )
    }
}

/// The result of resolving a code.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    /// The preferred code, `prefix:name`. Differs from the code asked for when that was an alias.
    pub code: String,
    /// True when the code asked for is an alias of [`Resolved::code`].
    pub aliased: bool,
    pub light: Icon,
    pub dark: Option<Icon>,
}

/// What to draw for one appearance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pick<'a> {
    pub icon: &'a Icon,
    /// True for the dark artwork (part of a cache key).
    pub dark_art: bool,
    /// Draw a light backing plate behind the icon (dark appearance, no dark artwork).
    pub plate: bool,
}

impl Resolved {
    /// The artwork for an appearance (see the crate docs).
    pub fn pick(&self, dark_appearance: bool) -> Pick<'_> {
        match (&self.dark, dark_appearance) {
            (Some(d), true) => Pick {
                icon: d,
                dark_art: true,
                plate: false,
            },
            (None, true) => Pick {
                icon: &self.light,
                dark_art: false,
                plate: !self.light.tintable(),
            },
            (_, false) => Pick {
                icon: &self.light,
                dark_art: false,
                plate: false,
            },
        }
    }
}

type Pack = HashMap<String, Icon>;

/// Display name and grouping of one icon, from the generated manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconMeta {
    /// Display name (`"Amazon EC2"`).
    pub name: String,
    /// Source set (`"Service"`, `"Resource"`, …).
    pub set: String,
    /// Vendor category (`"Compute"`); empty when the vendor has none.
    pub category: String,
    /// How sure the generator is of the name and category (`"high"`, `"medium"`, `"low"`).
    pub confidence: String,
}

/// A vendor preset: the display name and the common services of one cloud.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preset {
    /// Preset id (`"aws"`).
    pub id: String,
    /// Display name (`"Amazon Web Services"`).
    pub name: String,
    /// Icon prefix the preset draws from.
    pub prefix: String,
    /// Codes of the common services, in display order.
    pub common: Vec<String>,
}

fn manifest() -> &'static HashMap<String, IconMeta> {
    static M: OnceLock<HashMap<String, IconMeta>> = OnceLock::new();
    M.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(packs::MANIFEST).unwrap_or_default();
        let text = |o: &serde_json::Value, k: &str| {
            o.get(k)
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_owned()
        };
        v.get("icons")
            .and_then(|i| i.as_object())
            .map(|o| {
                o.iter()
                    .map(|(code, m)| {
                        let meta = IconMeta {
                            name: text(m, "name"),
                            set: text(m, "set"),
                            category: text(m, "category"),
                            confidence: text(m, "confidence"),
                        };
                        (code.clone(), meta)
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// The vendor presets, in file-name order (`aws`, `azure`, `gcp`).
pub fn presets() -> &'static [Preset] {
    static P: OnceLock<Vec<Preset>> = OnceLock::new();
    P.get_or_init(|| {
        packs::PRESETS
            .iter()
            .filter_map(|(id, text)| {
                let v: serde_json::Value = serde_json::from_str(text).ok()?;
                let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_owned);
                Some(Preset {
                    id: (*id).to_owned(),
                    name: s("name")?,
                    prefix: s("prefix")?,
                    common: v
                        .get("common")?
                        .as_array()?
                        .iter()
                        .filter_map(|c| c.as_str().map(str::to_owned))
                        .collect(),
                })
            })
            .collect()
    })
}

/// All embedded packs and aliases.
pub struct Registry {
    packs: HashMap<&'static str, (&'static [u8], OnceLock<Option<Pack>>)>,
    aliases: OnceLock<HashMap<String, String>>,
}

/// The process-wide registry of the embedded packs.
pub fn registry() -> &'static Registry {
    static R: OnceLock<Registry> = OnceLock::new();
    R.get_or_init(|| Registry::from_parts(packs::PACKS, packs::ALIASES))
}

impl Registry {
    fn from_parts(
        packs: &'static [(&'static str, &'static [u8])],
        aliases: &'static [(&str, &str)],
    ) -> Self {
        let r = Registry {
            packs: packs
                .iter()
                .map(|(p, bytes)| (*p, (*bytes, OnceLock::new())))
                .collect(),
            aliases: OnceLock::new(),
        };
        let _ = r.aliases.set(parse_aliases(aliases));
        r
    }

    /// Prefixes a diagram can use (dark-artwork packs excluded), sorted.
    pub fn prefixes(&self) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = self
            .packs
            .keys()
            .copied()
            .filter(|p| !p.ends_with(DARK_SUFFIX))
            .collect();
        v.sort_unstable();
        v
    }

    /// Every icon name of `prefix`, sorted. Empty for an unknown prefix.
    pub fn names(&self, prefix: &str) -> Vec<String> {
        let mut v: Vec<String> = self
            .pack(prefix)
            .map(|p| p.keys().cloned().collect())
            .unwrap_or_default();
        v.sort_unstable();
        v
    }

    /// An Iconify JSON pack named `prefix` that holds only the icons of `codes` that belong to
    /// it, under the names they are written with (an old alias keeps its old name, so the
    /// document still renders). Light artwork only: the dark packs are never exported. `None` when
    /// none of `codes` resolves in `prefix`.
    pub fn export_pack(&self, prefix: &str, codes: &[&str]) -> Option<String> {
        let mut icons = serde_json::Map::new();
        for code in codes {
            let Some((p, name)) = code.split_once(':') else {
                continue;
            };
            if p != prefix {
                continue;
            }
            let Some(r) = self.resolve(code) else {
                continue;
            };
            icons.insert(
                name.to_owned(),
                serde_json::json!({
                    "body": &*r.light.body,
                    "width": r.light.width,
                    "height": r.light.height,
                }),
            );
        }
        if icons.is_empty() {
            return None;
        }
        let pack = serde_json::json!({ "prefix": prefix, "icons": icons });
        serde_json::to_string_pretty(&pack).ok()
    }

    /// Display name and category of `code` (`None` for codes the manifest does not list, such as
    /// the built-in icons).
    pub fn meta(&self, code: &str) -> Option<&'static IconMeta> {
        manifest().get(code)
    }

    /// The icons of `prefix` grouped by category (sorted by category, then by display name). Icons
    /// without a category come under the empty string.
    pub fn categories(&self, prefix: &str) -> Vec<(String, Vec<String>)> {
        let mut by: std::collections::BTreeMap<String, Vec<(String, String)>> = Default::default();
        for (code, m) in manifest() {
            if code.split_once(':').is_some_and(|(p, _)| p == prefix) {
                by.entry(m.category.clone())
                    .or_default()
                    .push((m.name.clone(), code.clone()));
            }
        }
        by.into_iter()
            .map(|(c, mut v)| {
                v.sort();
                (c, v.into_iter().map(|(_, code)| code).collect())
            })
            .collect()
    }

    /// Resolve `prefix:name` (aliases followed once). `None` for an unknown prefix or name, or a
    /// pack that failed to load.
    pub fn resolve(&self, code: &str) -> Option<Resolved> {
        // A name without a prefix is one of the diagram language's own built-in icons.
        if !code.contains(':') {
            let mut r = self.resolve(&format!("{BUILTIN_PREFIX}:{code}"))?;
            r.code = code.to_string();
            return Some(r);
        }
        let (code, aliased) = match self.aliases.get().and_then(|a| a.get(code)) {
            Some(preferred) => (preferred.as_str(), true),
            None => (code, false),
        };
        let (prefix, name) = code.split_once(':')?;
        if prefix.ends_with(DARK_SUFFIX) {
            return None;
        }
        let light = self.pack(prefix)?.get(name)?.clone();
        let dark = self
            .pack(&format!("{prefix}{DARK_SUFFIX}"))
            .and_then(|p| p.get(name).cloned());
        Some(Resolved {
            code: code.to_string(),
            aliased,
            light,
            dark,
        })
    }

    fn pack(&self, prefix: &str) -> Option<&Pack> {
        let (bytes, cell) = self.packs.get(prefix)?;
        cell.get_or_init(|| parse_pack(bytes).ok()).as_ref()
    }
}

fn parse_aliases(files: &[(&str, &str)]) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for (prefix, text) in files {
        for line in text.lines() {
            if line.starts_with('#') {
                continue;
            }
            if let Some((old, new)) = line.split_once('\t') {
                m.insert(
                    format!("{prefix}:{}", old.trim()),
                    format!("{prefix}:{}", new.trim()),
                );
            }
        }
    }
    m
}

/// Parse a gzip Iconify JSON pack (`{"icons": {name: {body, width?, height?}}, "width"?, ...}`).
fn parse_pack(gz: &[u8]) -> Result<Pack, String> {
    let mut text = String::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let dw = v["width"].as_f64().unwrap_or(16.0);
    let dh = v["height"].as_f64().unwrap_or(16.0);
    let icons = v["icons"].as_object().ok_or("no icons")?;
    let mut pack = HashMap::with_capacity(icons.len());
    for (name, icon) in icons {
        let Some(body) = icon["body"].as_str() else {
            continue;
        };
        pack.insert(
            name.clone(),
            Icon {
                width: icon["width"].as_f64().unwrap_or(dw),
                height: icon["height"].as_f64().unwrap_or(dh),
                body: Arc::from(body),
            },
        );
    }
    Ok(pack)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pack_loads() {
        let r = registry();
        let prefixes = r.prefixes();
        assert!(prefixes.len() >= 4, "{prefixes:?}");
        for p in prefixes {
            assert!(!r.names(p).is_empty(), "{p} is empty or failed to load");
        }
    }

    #[test]
    fn resolves_codes_aliases_and_dark_artwork() {
        let r = registry();
        let ec2 = r
            .resolve("aws:arch-amazon-ec2")
            .expect("aws:arch-amazon-ec2");
        assert_eq!(ec2.code, "aws:arch-amazon-ec2");
        assert!(!ec2.aliased);
        assert!(ec2.light.width > 0.0 && ec2.light.body.contains("<"));

        let users = r.resolve("aws:res-users-48-light").expect("alias resolves");
        assert_eq!(users.code, "aws:res-users");
        assert!(users.aliased);
        assert!(users.dark.is_some(), "General icons have dark artwork");
        assert!(users.pick(true).dark_art);

        assert!(r.resolve("aws:arch-amazon-ec3").is_none());
        assert!(r.resolve("nope:x").is_none());
        assert!(r.resolve("no-colon").is_none());
        let cloud = r
            .resolve("cloud")
            .expect("built-in icons resolve without a prefix");
        assert_eq!(cloud.code, "cloud");
        assert!(r.resolve("unknown").is_none() && r.resolve("nonsense").is_none());
        assert!(
            r.resolve("aws-dark:res-users").is_none(),
            "dark packs are not addressable"
        );
        assert!(!r.prefixes().iter().any(|p| p.ends_with(DARK_SUFFIX)));
    }

    #[test]
    fn appearance_rule() {
        let r = registry();
        let gcp = r.resolve("gcp:cloud-run").unwrap();
        assert!(gcp.dark.is_none());
        let p = gcp.pick(true);
        assert!(
            p.plate && !p.dark_art,
            "vendor art without dark variant gets a plate"
        );
        assert!(!gcp.pick(false).plate);
        let shape = r.resolve("shape:diamond").unwrap();
        assert!(shape.light.tintable());
        assert!(
            !shape.pick(true).plate,
            "tintable shapes are tinted, not plated"
        );
    }

    #[test]
    fn svg_document_sets_color_for_current_color() {
        let s = registry().resolve("shape:circle").unwrap();
        let doc = s.light.svg_document([0x12, 0x34, 0x56]);
        assert!(doc.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 48 48\""));
        assert!(doc.contains("color=\"#123456\""));
    }
}

#[cfg(test)]
mod meta_tests {
    use super::*;

    #[test]
    fn presets_list_resolvable_codes() {
        let ps = presets();
        assert_eq!(
            ps.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["aws", "azure", "gcp"]
        );
        for p in ps {
            assert!(!p.common.is_empty());
            for c in &p.common {
                assert!(registry().resolve(c).is_some(), "{c} does not resolve");
                assert!(registry().meta(c).is_some(), "{c} has no manifest entry");
                assert!(c.starts_with(&format!("{}:", p.prefix)));
            }
        }
    }

    #[test]
    fn exported_pack_holds_only_the_used_icons() {
        let json = registry()
            .export_pack(
                "aws",
                &[
                    "aws:arch-amazon-ec2",
                    "aws:res-users-48-light",
                    "gcp:cloud-run",
                    "aws:nope",
                ],
            )
            .expect("pack");
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["prefix"], "aws");
        let icons = v["icons"].as_object().unwrap();
        // The old alias is exported under the name the document uses.
        let mut names: Vec<&str> = icons.keys().map(String::as_str).collect();
        names.sort_unstable();
        assert_eq!(names, ["arch-amazon-ec2", "res-users-48-light"]);
        assert!(icons["arch-amazon-ec2"]["body"]
            .as_str()
            .unwrap()
            .contains('<'));
        assert!(registry().export_pack("aws", &["gcp:cloud-run"]).is_none());
    }

    #[test]
    fn meta_and_categories() {
        let m = registry().meta("aws:arch-amazon-ec2").expect("ec2");
        assert_eq!(m.name, "Amazon EC2");
        let cats = registry().categories("aws");
        assert!(cats.len() > 5);
        let total: usize = cats.iter().map(|(_, v)| v.len()).sum();
        assert!(total >= 800, "{total}");
    }
}

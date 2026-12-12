//! `cargo xtask icon-packs [--check | --review]`: build the bundled icon packs (spec
//! `docs/ENTERPRISE_HLD_SPEC.md` §6).
//!
//! Inputs:
//! - `ZipFiles/AWS Icons.zip` and `ZipFiles/Azure Icons.zip` (vendor asset packages, read in memory);
//! - `resources/icon-packs/vendor/gcp/icons.json` (`@iconify-json/gcp`, Apache-2.0; names verbatim);
//! - `resources/icon-packs/shape/*.svg` (Alpana's basic shapes);
//! - `resources/icon-packs/builtin/*.svg` (Mermaid's built-in architecture icons, MIT).
//!
//! Outputs (committed):
//! - `resources/icon-packs/generated/<prefix>.json.gz`: Iconify JSON (`registerIconPacks` format),
//!   gzip with a zero mtime. `aws-dark.json.gz` holds the `_Dark` artwork under the same codes; it
//!   is never registered with Mermaid (the Mermaid code is always `aws:<code>`).
//! - `resources/icon-packs/generated/manifest.json`: `"<prefix>:<code>"` → name, set, category, …
//! - `docs/enterprise-hld/icons-{aws,azure,gcp}.md`: the appendices. They were first produced by the
//!   Python prototype `docs/enterprise-hld/gen_icon_tables.py`; this generator reproduces them
//!   byte for byte, so `--check` is also the parity test against the prototype.
//!
//! `--review` writes `target/icon-review.html`, a page with every icon and its code, and opens it.
//!
//! `--check` regenerates in memory and fails if any output differs. Packs are compared after
//! decompression, so a change of deflate backend cannot fail the check.

mod review;
mod svg;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

/// Display-name words written in capitals for the GCP set (same list as the prototype).
const GCP_ACRONYMS: &[&str] = &[
    "api", "apis", "ai", "gke", "gce", "iot", "sql", "dns", "cdn", "nat", "vpn", "gpu", "tpu",
    "hsm", "ekm", "ids", "nlp", "os", "ssd", "cx", "dlp", "qna", "ip", "vmware",
];

/// One icon of a vendor pack.
#[derive(Debug, Clone)]
struct Icon {
    code: String,
    name: String,
    /// `Service`, `Resource`, `Group`, `Category`, `Product` or `Shape`.
    set: &'static str,
    category: String,
    also: Vec<String>,
    /// Source path of the light artwork (appendix column).
    source: String,
    light: Option<String>,
    dark: Option<String>,
    confidence: &'static str,
}

/// Everything the generator writes, keyed by repository-relative path.
#[derive(Default)]
struct Outputs {
    /// Iconify JSON text of each pack (written gzip-compressed).
    packs: BTreeMap<String, String>,
    /// Plain text files.
    text: BTreeMap<String, String>,
}

pub fn run(args: &[String]) -> Result<(), String> {
    let check = args.iter().any(|a| a == "--check");
    let root = crate::root();
    let outputs = generate(&root)?;
    if args.iter().any(|a| a == "--review") {
        return review(&root, &outputs);
    }
    if check {
        verify(&root, &outputs)
    } else {
        write(&root, &outputs)
    }
}

fn generate(root: &Path) -> Result<Outputs, String> {
    let zips = root.join("ZipFiles");
    let res = root.join("resources/icon-packs");
    let (aws, aws_aliases) = aws_icons(&zips.join("AWS Icons.zip"))?;
    let azure = azure_icons(&zips.join("Azure Icons.zip"))?;
    let (gcp, gcp_version) = gcp_icons(&res.join("vendor/gcp"))?;
    let shape = dir_icons(&res.join("shape"), "Shape", "Basic shapes")?;
    let builtin = dir_icons(&res.join("builtin"), "Builtin", "Mermaid built-in")?;

    let mut out = Outputs::default();
    let mut manifest_icons = Map::new();
    let mut manifest_packs = Map::new();
    let mut removed_total = 0usize;
    let vendors: [(&str, &str, &str, &Vec<Icon>); 5] = [
        ("aws", "Amazon Web Services", "AWS Architecture Icons", &aws),
        (
            "azure",
            "Microsoft Azure",
            "Azure Public Service Icons",
            &azure,
        ),
        ("gcp", "Google Cloud", "Google Cloud Icons", &gcp),
        ("shape", "Alpana basic shapes", "Alpana", &shape),
        (
            "builtin",
            "Mermaid built-in icons",
            "Mermaid architecture icons",
            &builtin,
        ),
    ];
    for (prefix, title, set_name, icons) in vendors {
        check_codes(prefix, icons)?;
        let (light, removed) = pack_json(prefix, set_name, icons, false)?;
        removed_total += removed;
        out.packs.insert(format!("{prefix}.json.gz"), light);
        let mut entry = Map::new();
        entry.insert("title".into(), json!(title));
        entry.insert("file".into(), json!(format!("{prefix}.json.gz")));
        entry.insert("count".into(), json!(icons.len()));
        if icons.iter().any(|i| i.dark.is_some()) {
            let (dark, removed) = pack_json(prefix, set_name, icons, true)?;
            removed_total += removed;
            out.packs.insert(format!("{prefix}-dark.json.gz"), dark);
            entry.insert("dark_file".into(), json!(format!("{prefix}-dark.json.gz")));
        }
        if prefix == "aws" {
            entry.insert(
                "aliases".into(),
                json!("resources/icon-packs/aliases/aws.tsv"),
            );
        }
        if prefix == "gcp" {
            entry.insert(
                "source".into(),
                json!(format!("@iconify-json/gcp@{gcp_version}")),
            );
            entry.insert("license".into(), json!("Apache-2.0"));
        }
        manifest_packs.insert(prefix.into(), Value::Object(entry));
        let mut sorted: Vec<&Icon> = icons.iter().collect();
        sorted.sort_by(|a, b| a.code.cmp(&b.code));
        for i in sorted {
            let mut m = Map::new();
            m.insert("name".into(), json!(i.name));
            m.insert("set".into(), json!(i.set));
            m.insert("category".into(), json!(i.category));
            if !i.also.is_empty() {
                m.insert("also".into(), json!(i.also));
            }
            if i.dark.is_some() {
                m.insert("dark".into(), json!(true));
            }
            m.insert("confidence".into(), json!(i.confidence));
            manifest_icons.insert(format!("{prefix}:{}", i.code), Value::Object(m));
        }
        if !matches!(prefix, "shape" | "builtin") {
            let md = appendix(prefix, title, icons, &gcp_version);
            out.text
                .insert(format!("docs/enterprise-hld/icons-{prefix}.md"), md);
        }
    }
    let mut tsv = String::from(
        "# Generated by `cargo xtask icon-packs`; do not edit. old code<TAB>preferred code (spec §6.4).\n\
         # Codes the first prototype derived from `_<size>_Light` and `_Light_<size>` file names.\n",
    );
    for (old, new) in &aws_aliases {
        let _ = writeln!(tsv, "{old}\t{new}");
    }
    out.text
        .insert("resources/icon-packs/aliases/aws.tsv".into(), tsv);
    let manifest = json!({
        "generator": "cargo xtask icon-packs (docs/ENTERPRISE_HLD_SPEC.md §6)",
        "variants": { "dark": "<prefix>-dark pack: same codes, dark-appearance artwork; never registered with Mermaid" },
        "packs": manifest_packs,
        "icons": manifest_icons,
    });
    let mut text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    text.push('\n');
    out.text
        .insert("resources/icon-packs/generated/manifest.json".into(), text);
    eprintln!(
        "icon-packs: aws {}, azure {}, gcp {}, shape {}, builtin {}; {removed_total} active items removed",
        aws.len(),
        azure.len(),
        gcp.len(),
        shape.len(),
        builtin.len()
    );
    Ok(out)
}

// ---------------------------------------------------------------- vendors

/// SVG entries of a zip (same filter as the prototype), with their bytes.
fn zip_svgs(path: &Path) -> Result<Vec<(String, String)>, String> {
    let f = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| e.to_string())?;
        let n = e
            .name()
            .map(std::borrow::Cow::into_owned)
            .map_err(|er| format!("{}: {er}", path.display()))?;
        if !n.to_lowercase().ends_with(".svg") || n.contains("__MACOSX") || n.contains("/._") {
            continue;
        }
        let mut s = String::new();
        e.read_to_string(&mut s)
            .map_err(|err| format!("{n}: {err}"))?;
        out.push((n, s));
    }
    Ok(out)
}

/// Spec §4.3: lowercase, `&`/`+` → " and ", runs of other characters → `-`, trim `-`.
fn slug(s: &str) -> String {
    let s = s.to_lowercase().replace(['&', '+'], " and ");
    let mut out = String::with_capacity(s.len());
    let mut dash = false;
    for c in s.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// Display text: `-` and `_` become spaces, whitespace collapses.
fn nice(s: &str) -> String {
    s.replace(['-', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn stem(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.rfind('.').map_or(file, |p| &file[..p])
}

/// Split an AWS file stem into `(base, size, dark)`. Both orders occur: `Res_Users_48_Light` /
/// `Res_Users_48_Dark` (General resource icons) and `Arch_AWS-Marketplace_Light_64` /
/// `_Dark_64`. A stem without `_Light`/`_Dark` is light; a size outside 16/32/48/64 is 0.
fn split_size(stem: &str) -> (&str, u32, bool) {
    fn variant(s: &str) -> (&str, Option<bool>) {
        if let Some(b) = s.strip_suffix("_Dark") {
            (b, Some(true))
        } else if let Some(b) = s.strip_suffix("_Light") {
            (b, Some(false))
        } else {
            (s, None)
        }
    }
    let (s, v1) = variant(stem);
    let mut size = 0;
    let mut s = s;
    for n in [16u32, 32, 48, 64] {
        if let Some(b) = s.strip_suffix(&format!("_{n}")) {
            (s, size) = (b, n);
            break;
        }
    }
    let (s, v2) = if v1.is_none() { variant(s) } else { (s, None) };
    (s, size, v1.or(v2).unwrap_or(false))
}

/// AWS icons, plus aliases from the codes the first prototype derived (`old → new`, §6.4).
/// Base name under the first prototype's rule (`_(16|32|48|64)(_Dark)?$` removed), which missed
/// `_Light` and `_Dark` before the size.
fn prototype_v1_base(stem: &str) -> &str {
    let s = stem.strip_suffix("_Dark").unwrap_or(stem);
    for n in [16u32, 32, 48, 64] {
        if let Some(b) = s.strip_suffix(&format!("_{n}")) {
            return b;
        }
    }
    stem
}

fn aws_icons(zip: &Path) -> Result<(Vec<Icon>, BTreeMap<String, String>), String> {
    struct Pick {
        icon: Icon,
        lsize: u32,
        dsize: u32,
        want: u32,
    }
    let better = |cur: Option<u32>, size: u32, want: u32| match cur {
        None => true,
        Some(c) => size == want || (c != want && size > c),
    };
    let mut by_code: BTreeMap<String, Pick> = BTreeMap::new();
    let mut aliases = BTreeMap::new();
    for (path, svg) in zip_svgs(zip)? {
        let parts: Vec<&str> = path.split('/').collect();
        let st = stem(&path);
        let (base, size, dark) = split_size(st);
        let top = parts[0];
        let (set, cat, disp, conf, want) = if top.starts_with("Architecture-Service") {
            let c = parts[1].strip_prefix("Arch_").unwrap_or(parts[1]);
            (
                "Service",
                c,
                base.strip_prefix("Arch_").unwrap_or(base),
                "high",
                64,
            )
        } else if top.starts_with("Resource-Icons") {
            let c = parts[1].strip_prefix("Res_").unwrap_or(parts[1]);
            (
                "Resource",
                c,
                base.strip_prefix("Res_").unwrap_or(base),
                "medium",
                48,
            )
        } else if top.starts_with("Architecture-Group") {
            ("Group", "Groups", base, "low", 32)
        } else if top.starts_with("Category-Icons") {
            let d = base.strip_prefix("Arch-Category_").unwrap_or(base);
            ("Category", "Categories", d, "low", 64)
        } else {
            continue;
        };
        let code = slug(base);
        let old = slug(prototype_v1_base(st));
        if old != code {
            aliases.insert(old, code.clone());
        }
        let p = by_code.entry(code.clone()).or_insert_with(|| Pick {
            icon: Icon {
                code,
                name: nice(disp),
                set,
                category: nice(cat),
                also: Vec::new(),
                source: String::new(),
                light: None,
                dark: None,
                confidence: conf,
            },
            lsize: 0,
            dsize: 0,
            want,
        });
        if dark {
            let cur = p.icon.dark.as_ref().map(|_| p.dsize);
            if better(cur, size, p.want) {
                p.icon.dark = Some(svg);
                p.dsize = size;
            }
        } else {
            let cur = p.icon.light.as_ref().map(|_| p.lsize);
            if better(cur, size, p.want) {
                p.icon.light = Some(svg);
                p.icon.source = path.clone();
                p.lsize = size;
            }
        }
        if p.icon.source.is_empty() {
            p.icon.source = path; // dark-only so far
        }
    }
    aliases.retain(|old, _| !by_code.contains_key(old));
    Ok((by_code.into_values().map(|p| p.icon).collect(), aliases))
}

fn azure_icons(zip: &Path) -> Result<Vec<Icon>, String> {
    // code -> [(folder, path, svg)]
    let mut by_code: BTreeMap<String, Vec<(String, String, String)>> = BTreeMap::new();
    for (path, svg) in zip_svgs(zip)? {
        let parts: Vec<&str> = path.split('/').collect();
        let folder = parts[parts.len().saturating_sub(2)].to_string();
        by_code
            .entry(slug(stem(&path)))
            .or_default()
            .push((folder, path, svg));
    }
    let mut icons = Vec::new();
    for (code, mut files) in by_code {
        // Spec §4.3: the first folder alphabetically is the category; the others are "also in".
        files.sort_by(|a, b| (a.0.to_lowercase(), &a.1).cmp(&(b.0.to_lowercase(), &b.1)));
        let (folder, path, svg) = files[0].clone();
        let st = stem(&path);
        let disp = strip_azure_number(st);
        let also: BTreeSet<String> = files[1..]
            .iter()
            .map(|f| f.0.clone())
            .filter(|f| *f != folder)
            .collect();
        icons.push(Icon {
            code,
            name: nice(disp),
            set: "Service",
            category: folder,
            also: also.into_iter().collect(),
            source: path,
            light: Some(svg),
            dark: None,
            confidence: "medium",
        });
    }
    Ok(icons)
}

/// Prototype regex `^\d+-icon-service-`.
fn strip_azure_number(stem: &str) -> &str {
    let digits = stem.len() - stem.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 {
        if let Some(rest) = stem[digits..].strip_prefix("-icon-service-") {
            return rest;
        }
    }
    stem
}

fn gcp_icons(dir: &Path) -> Result<(Vec<Icon>, String), String> {
    let read = |name: &str| -> Result<Value, String> {
        let p = dir.join(name);
        let t = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        serde_json::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))
    };
    let pack = read("icons.json")?;
    let version = read("package.json")?["version"]
        .as_str()
        .ok_or("vendor/gcp/package.json: no version")?
        .to_string();
    let w = pack["width"].as_u64().unwrap_or(16);
    let h = pack["height"].as_u64().unwrap_or(16);
    let icons = pack["icons"]
        .as_object()
        .ok_or("vendor/gcp/icons.json: no icons")?;
    if pack
        .get("aliases")
        .is_some_and(|a| a.as_object().is_some_and(|m| !m.is_empty()))
    {
        return Err("vendor/gcp/icons.json: aliases are not supported yet".into());
    }
    let mut out = Vec::new();
    for (code, v) in icons {
        let body = v["body"].as_str().ok_or(format!("gcp:{code}: no body"))?;
        let iw = v["width"].as_u64().unwrap_or(w);
        let ih = v["height"].as_u64().unwrap_or(h);
        let disp = code
            .split('-')
            .map(|word| {
                if GCP_ACRONYMS.contains(&word) {
                    word.to_uppercase()
                } else {
                    let mut c = word.chars();
                    c.next()
                        .map(|f| f.to_uppercase().chain(c).collect())
                        .unwrap_or_default()
                }
            })
            .collect::<Vec<String>>()
            .join(" ");
        // Wrap the body so the shared document sanitiser can read it.
        let doc = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 {iw} {ih}">{body}</svg>"#
        );
        out.push(Icon {
            code: code.clone(),
            name: disp,
            set: "Product",
            category: "Google Cloud".into(),
            also: Vec::new(),
            source: format!("@iconify-json/gcp@{version}/icons.json#{code}"),
            light: Some(doc),
            dark: None,
            confidence: "high",
        });
    }
    Ok((out, version))
}

/// Icons from the `*.svg` files of a directory in `resources/icon-packs/` (code = file stem).
fn dir_icons(dir: &Path, set: &'static str, category: &str) -> Result<Vec<Icon>, String> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "svg"))
        .collect();
    paths.sort();
    let mut out = Vec::new();
    for p in paths {
        let code = p
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("bad icon file name")?
            .to_string();
        let svg = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        out.push(Icon {
            name: nice(&code),
            code: code.clone(),
            set,
            category: category.into(),
            also: Vec::new(),
            source: format!(
                "{}/{code}.svg",
                dir.strip_prefix(crate::root()).unwrap_or(dir).display()
            ),
            light: Some(svg),
            dark: None,
            confidence: "high",
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------- outputs

fn is_code(c: &str) -> bool {
    !c.is_empty()
        && c.split('-').all(|w| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn check_codes(prefix: &str, icons: &[Icon]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for i in icons {
        if !is_code(&i.code) {
            return Err(format!("{prefix}:{} breaks the code pattern", i.code));
        }
        if !seen.insert(&i.code) {
            return Err(format!("{prefix}:{} maps from two files", i.code));
        }
    }
    Ok(())
}

/// Iconify JSON for one pack (light artwork, or the dark variants when `dark`).
fn pack_json(
    prefix: &str,
    set_name: &str,
    icons: &[Icon],
    dark: bool,
) -> Result<(String, usize), String> {
    let mut sorted: Vec<&Icon> = icons.iter().collect();
    sorted.sort_by(|a, b| a.code.cmp(&b.code));
    let mut map = Map::new();
    let mut removed = 0;
    for i in sorted {
        let src = if dark {
            match &i.dark {
                Some(s) => s,
                None => continue,
            }
        } else {
            match i.light.as_ref().or(i.dark.as_ref()) {
                Some(s) => s,
                None => continue,
            }
        };
        // Light and dark artwork of one code can share an SVG export, so their ids differ too.
        let id_prefix = if dark {
            format!("{prefix}-dark-{}-", i.code)
        } else {
            format!("{prefix}-{}-", i.code)
        };
        let c = svg::clean_document(src, &id_prefix)
            .map_err(|e| format!("{prefix}:{} ({}): {e}", i.code, i.source))?;
        removed += c.removed;
        map.insert(
            i.code.clone(),
            json!({ "body": c.body, "width": num(c.width), "height": num(c.height) }),
        );
    }
    let pack_prefix = if dark {
        format!("{prefix}-dark")
    } else {
        prefix.to_string()
    };
    let v = json!({
        "prefix": pack_prefix,
        "info": { "name": set_name, "total": map.len() },
        "icons": map,
    });
    let mut s = serde_json::to_string(&v).map_err(|e| e.to_string())?;
    s.push('\n');
    Ok((s, removed))
}

/// The Markdown appendix, byte-identical to the prototype's output.
fn appendix(prefix: &str, title: &str, icons: &[Icon], gcp_version: &str) -> String {
    let order = |s: &str| match s {
        "Service" | "Product" => 0,
        "Resource" => 1,
        "Group" => 2,
        _ => 3,
    };
    let mut rs: Vec<&Icon> = icons.iter().collect();
    rs.sort_by(|a, b| {
        (order(a.set), a.category.to_lowercase(), &a.code).cmp(&(
            order(b.set),
            b.category.to_lowercase(),
            &b.code,
        ))
    });
    let src_desc = match prefix {
        "aws" => "`ZipFiles/AWS Icons.zip`".to_string(),
        "azure" => "`ZipFiles/Azure Icons.zip`".to_string(),
        _ => format!("the Iconify `gcp` set (`@iconify-json/gcp@{gcp_version}`, Apache-2.0)"),
    };
    let mut f = String::new();
    let _ = write!(
        f,
        "# Appendix: {title} icon codes\n\nGenerated from {src_desc} by the icon-pack generator \
         (spec §6). Do not edit by hand. {} icons.\n\n",
        rs.len()
    );
    let _ = write!(
        f,
        "Each code is written into Mermaid as `{prefix}:<code>`, for example \
         `service x({prefix}:{})[{}]`.\n\n",
        rs[0].code, rs[0].name
    );
    let mut sets: Vec<&str> = Vec::new();
    for r in &rs {
        if !sets.contains(&r.set) {
            sets.push(r.set);
        }
    }
    for s in sets {
        let sub: Vec<&&Icon> = rs.iter().filter(|r| r.set == s).collect();
        let _ = write!(
            f,
            "## {s} icons ({})\n\n| Mermaid code | Name | Category | Source file | Dark variant |\n|---|---|---|---|---|\n",
            sub.len()
        );
        for r in sub {
            let _ = writeln!(
                f,
                "| `{prefix}:{}` | {} | {} | `{}` | {} |",
                r.code,
                r.name,
                r.category,
                r.source,
                if r.dark.is_some() { "yes" } else { "" }
            );
        }
        f.push('\n');
    }
    f
}

/// JSON number: an integer when the value is integral (Iconify's usual form), else the float.
fn num(v: f64) -> Value {
    if v.fract() == 0.0 {
        json!(v as u64)
    } else {
        json!(v)
    }
}

fn gzip(text: &str) -> Result<Vec<u8>, String> {
    let mut enc = flate2::GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), flate2::Compression::best());
    enc.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    enc.finish().map_err(|e| e.to_string())
}

fn gunzip(bytes: &[u8]) -> Result<String, String> {
    let mut s = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut s)
        .map_err(|e| e.to_string())?;
    Ok(s)
}

const GENERATED: &str = "resources/icon-packs/generated";

/// Write `target/icon-review.html` and open it (macOS `open`, elsewhere `xdg-open` if present).
/// Committed files are not touched.
fn review(root: &Path, o: &Outputs) -> Result<(), String> {
    let html = review::page(o)?;
    let dir = root.join("target");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("icon-review.html");
    fs::write(&path, html).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("icon-packs: review page at {}", path.display());
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if std::process::Command::new(opener)
        .arg(&path)
        .status()
        .is_err()
    {
        println!("(open it in a browser)");
    }
    Ok(())
}

/// File names `generated/` should hold.
fn expected_generated(o: &Outputs) -> BTreeSet<String> {
    o.packs
        .keys()
        .cloned()
        .chain(std::iter::once("manifest.json".to_string()))
        .collect()
}

fn write(root: &Path, o: &Outputs) -> Result<(), String> {
    let gen = root.join(GENERATED);
    fs::create_dir_all(&gen).map_err(|e| e.to_string())?;
    // Overwrite in place, then delete files no longer produced (never empty the folder first,
    // so an interrupted run leaves the previous outputs).
    let keep = expected_generated(o);
    for e in fs::read_dir(&gen).map_err(|e| e.to_string())?.flatten() {
        if !keep.contains(&e.file_name().to_string_lossy().into_owned()) {
            fs::remove_file(e.path()).map_err(|e| e.to_string())?;
        }
    }
    let mut total = 0u64;
    for (name, text) in &o.packs {
        let bytes = gzip(text)?;
        total += bytes.len() as u64;
        eprintln!(
            "  {GENERATED}/{name}: {} KiB ({} KiB raw)",
            bytes.len() / 1024,
            text.len() / 1024
        );
        fs::write(gen.join(name), bytes).map_err(|e| e.to_string())?;
    }
    for (rel, text) in &o.text {
        if rel.starts_with(GENERATED) {
            total += text.len() as u64;
        }
        let path = root.join(rel);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{rel}: {e}"))?;
        }
        fs::write(path, text).map_err(|e| format!("{rel}: {e}"))?;
    }
    eprintln!("icon-packs: {GENERATED} totals {} KiB", total / 1024);
    Ok(())
}

fn verify(root: &Path, o: &Outputs) -> Result<(), String> {
    let gen = root.join(GENERATED);
    let mut stale = Vec::new();
    for (name, text) in &o.packs {
        let ok = fs::read(gen.join(name))
            .ok()
            .and_then(|b| gunzip(&b).ok())
            .is_some_and(|s| s == *text);
        if !ok {
            stale.push(format!("{GENERATED}/{name}"));
        }
    }
    for (rel, text) in &o.text {
        if fs::read_to_string(root.join(rel)).ok().as_deref() != Some(text.as_str()) {
            stale.push(rel.clone());
        }
    }
    let expected = expected_generated(o);
    if let Ok(rd) = fs::read_dir(&gen) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if !expected.contains(&n) {
                stale.push(format!("{GENERATED}/{n} (unexpected)"));
            }
        }
    }
    if stale.is_empty() {
        println!("icon-packs: up to date");
        Ok(())
    } else {
        Err(format!(
            "icon packs are stale; run `cargo xtask icon-packs`:\n  {}",
            stale.join("\n  ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_matches_the_spec() {
        assert_eq!(slug("Arch_Amazon-EC2"), "arch-amazon-ec2");
        assert_eq!(
            slug("Res_Amazon-VPC_NAT-Gateway"),
            "res-amazon-vpc-nat-gateway"
        );
        assert_eq!(
            slug("10021-icon-service-Virtual-Machine"),
            "10021-icon-service-virtual-machine"
        );
        assert_eq!(
            slug("Management+Governance & Co"),
            "management-and-governance-and-co"
        );
        assert_eq!(slug("--Ünïcode__x--"), "n-code-x");
    }

    #[test]
    fn aws_stems_split_into_base_size_and_variant() {
        assert_eq!(
            split_size("Arch_Amazon-EC2_64"),
            ("Arch_Amazon-EC2", 64, false)
        );
        assert_eq!(
            split_size("Res_Amazon-S3_48_Dark"),
            ("Res_Amazon-S3", 48, true)
        );
        assert_eq!(split_size("Res_Users_48_Light"), ("Res_Users", 48, false));
        assert_eq!(
            split_size("Arch_AWS-Marketplace_Dark_64"),
            ("Arch_AWS-Marketplace", 64, true)
        );
        assert_eq!(
            split_size("Arch_AWS-Marketplace_Light_16"),
            ("Arch_AWS-Marketplace", 16, false)
        );
        assert_eq!(
            split_size("Res_AWS-IoT_Thing_Lightbulb_48"),
            ("Res_AWS-IoT_Thing_Lightbulb", 48, false)
        );
        assert_eq!(split_size("Foo_Dark"), ("Foo", 0, true));
        assert_eq!(split_size("Foo_24"), ("Foo_24", 0, false));
    }

    #[test]
    fn code_pattern() {
        assert!(is_code("arch-amazon-ec2"));
        assert!(is_code("10021-icon-service-x"));
        assert!(!is_code("a--b"));
        assert!(!is_code("-a"));
        assert!(!is_code("A"));
    }

    #[test]
    fn azure_numbers_strip() {
        assert_eq!(
            strip_azure_number("10021-icon-service-Virtual-Machine"),
            "Virtual-Machine"
        );
        assert_eq!(strip_azure_number("icon-service-X"), "icon-service-X");
    }

    #[test]
    fn gzip_round_trips_deterministically() {
        let a = gzip("hello").unwrap();
        assert_eq!(a, gzip("hello").unwrap());
        assert_eq!(gunzip(&a).unwrap(), "hello");
    }
}

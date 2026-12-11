//! Embeds every icon pack and alias table that `cargo xtask icon-packs` wrote, so the registry
//! works the same in tests, screenshots and the app bundle without a resource lookup. The list is
//! read from disk: no pack name appears in Rust source.

use std::fmt::Write as _;
use std::path::Path;
use std::{env, fs};

fn main() {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("manifest dir");
    let manifest = Path::new(&manifest_dir);
    let res = manifest.join("../../resources/icon-packs");
    let generated = res.join("generated");
    let aliases = res.join("aliases");
    println!("cargo:rerun-if-changed={}", generated.display());
    println!("cargo:rerun-if-changed={}", aliases.display());

    let list = |dir: &Path, suffix: &str| -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().into_owned();
                        let stem = name.strip_suffix(suffix)?.to_string();
                        let path = e.path().canonicalize().ok()?;
                        println!("cargo:rerun-if-changed={}", path.display());
                        Some((stem, path.display().to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    };
    let mut out = String::from(
        "/// `(pack prefix, gzip Iconify JSON)`.\npub(crate) static PACKS: &[(&str, &[u8])] = &[\n",
    );
    for (stem, path) in list(&generated, ".json.gz") {
        let _ = writeln!(out, "    ({stem:?}, include_bytes!({path:?})),");
    }
    out.push_str(
        "];\n/// `(pack prefix, alias TSV)`.\npub(crate) static ALIASES: &[(&str, &str)] = &[\n",
    );
    for (stem, path) in list(&aliases, ".tsv") {
        let _ = writeln!(out, "    ({stem:?}, include_str!({path:?})),");
    }
    out.push_str("];\n/// `(preset id, JSON)`.\npub(crate) static PRESETS: &[(&str, &str)] = &[\n");
    for (stem, path) in list(&res.join("presets"), ".json") {
        let _ = writeln!(out, "    ({stem:?}, include_str!({path:?})),");
    }
    out.push_str("];\n");
    let manifest_json = generated
        .join("manifest.json")
        .canonicalize()
        .expect("manifest.json");
    let _ = writeln!(
        out,
        "/// Names and categories of every icon.\npub(crate) static MANIFEST: &str = include_str!({:?});",
        manifest_json.display().to_string()
    );
    println!("cargo:rerun-if-changed={}", res.join("presets").display());
    let dest = Path::new(&env::var("OUT_DIR").expect("out dir")).join("packs.rs");
    fs::write(dest, out).expect("write packs.rs");
}

//! Export helpers that do not need the canvas.
//!
//! [`mermaid_with_icon_packs`] writes a diagram as plain Mermaid plus the icon packs it needs, so
//! the file renders in mermaid-cli and web pages (spec `docs/ENTERPRISE_HLD_SPEC.md` §11.2). The
//! packs hold only the icons the diagram uses, in Iconify JSON, under the codes the text uses.

pub mod pdf;
pub mod tofu;

use alp_icons::registry;

/// Packs Mermaid is told about, in the order the README lists them.
const PACKS: [&str; 4] = ["aws", "azure", "gcp", "shape"];

/// One file of an export, with a path relative to the chosen folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportFile {
    /// Relative path (`diagram.mmd`, `diagram.icons/aws.json`).
    pub path: String,
    /// The file's text.
    pub text: String,
}

/// The files of a "Mermaid + icon packs" export of `source` (Mermaid text without the layout
/// block) named `name`: `<name>.mmd`, one `<name>.icons/<prefix>.json` per vendor pack the
/// diagram uses, and a `<name>.icons/README.md` with the registration snippets. `codes` are the icon codes the
/// diagram uses (as written); codes that no bundled pack knows are ignored.
/// Path separators, consecutive dots and leading dots are removed from `name`; an empty name
/// becomes `diagram`.
#[must_use]
pub fn mermaid_with_icon_packs(name: &str, source: &str, codes: &[String]) -> Vec<ExportFile> {
    let safe_name = name
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':') && !c.is_control())
        .collect::<String>()
        .replace("..", "");
    let safe_name = safe_name.trim().trim_matches('.').trim();
    let name = if safe_name.is_empty() {
        "diagram"
    } else {
        safe_name
    };
    let refs: Vec<&str> = codes.iter().map(String::as_str).collect();
    let mut files = vec![ExportFile {
        path: format!("{name}.mmd"),
        text: source.to_owned(),
    }];
    let mut used = Vec::new();
    for prefix in PACKS {
        if let Some(json) = registry().export_pack(prefix, &refs) {
            files.push(ExportFile {
                path: format!("{name}.icons/{prefix}.json"),
                text: json,
            });
            used.push(prefix);
        }
    }
    // The README sits inside the icons folder, so it never replaces a README next to the file.
    if !used.is_empty() {
        files.push(ExportFile {
            path: format!("{name}.icons/README.md"),
            text: readme(name, &used),
        });
    }
    files
}

fn readme(name: &str, used: &[&str]) -> String {
    let mut r = format!(
        "# {name}\n\n`{name}.mmd` is an `architecture-beta` diagram. Its icons come from icon packs,\nwhich `{name}.icons/` holds (only the icons this diagram uses).\n\n"
    );
    r.push_str("## In a web page\n\n```js\nmermaid.registerIconPacks([\n");
    for p in used {
        r.push_str(&format!(
            "  {{ name: '{p}', loader: () => fetch('./{name}.icons/{p}.json').then((r) => r.json()) }},\n"
        ));
    }
    r.push_str("]);\n```\n\n## With mermaid-cli\n\nUse absolute `file://` URLs:\n\n```sh\nmmdc -i {name}.mmd -o {name}.svg \\\n".replace("{name}", name).as_str());
    let packs: Vec<String> = used
        .iter()
        .map(|p| format!("{p}#file:///abs/path/{name}.icons/{p}.json"))
        .collect();
    r.push_str(&format!(
        "  --iconPacksNamesAndUrls \"{}\"\n```\n\n",
        packs.join(",")
    ));
    r.push_str("## Icons\n\nThe icons are the vendors' artwork. Use them only in architecture diagrams and follow each\nvendor's terms: Amazon Web Services and Microsoft publish theirs for that purpose; the Google\nCloud icons are Apache-2.0 (from the Iconify `gcp` set).\n");
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_diagram_the_used_packs_and_a_readme() {
        let codes: Vec<String> = ["aws:arch-amazon-ec2", "gcp:cloud-run", "cloud", "mystery:x"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let files = mermaid_with_icon_packs("demo", "architecture-beta\n", &codes);
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "demo.mmd",
                "demo.icons/aws.json",
                "demo.icons/gcp.json",
                "demo.icons/README.md"
            ]
        );
        assert_eq!(files[0].text, "architecture-beta\n");
        let readme = &files[3].text;
        assert!(readme.contains("registerIconPacks"));
        assert!(readme.contains("--iconPacksNamesAndUrls"));
        assert!(readme.contains(
            "aws#file:///abs/path/demo.icons/aws.json,gcp#file:///abs/path/demo.icons/gcp.json"
        ));
        assert!(!readme.contains("azure"));
        for f in &files[1..3] {
            let v: serde_json::Value = serde_json::from_str(&f.text).expect("json");
            assert!(v["icons"].as_object().is_some_and(|i| !i.is_empty()));
        }
    }

    #[test]
    fn no_vendor_icons_means_no_packs() {
        let files = mermaid_with_icon_packs("d", "architecture-beta\n", &["cloud".to_owned()]);
        assert_eq!(files.len(), 1, "just the diagram");
    }

    #[test]
    fn export_names_cannot_escape_the_destination() {
        for name in [
            "",
            ".",
            "..",
            "../escape",
            r"..\escape",
            "/absolute",
            "C:escape",
            "a...b",
        ] {
            let files = mermaid_with_icon_packs(name, "source", &["aws:arch-amazon-ec2".into()]);
            for file in files {
                assert!(!file.path.starts_with('.'), "{name:?}: {}", file.path);
                assert!(!file.path.contains(".."), "{name:?}: {}", file.path);
                assert!(
                    !file.path.contains('\\') && !file.path.contains(':'),
                    "{name:?}: {}",
                    file.path
                );
                assert!(file.path.split('/').count() <= 2, "{name:?}: {}", file.path);
            }
        }
    }
}

#[cfg(test)]
mod sample {
    use super::*;

    /// Writes the export of a corpus diagram to `$ALPANA_EXPORT_DIR`, for checking it with
    /// `mmdc --iconPacksNamesAndUrls` by hand (the README's command). Ignored by default.
    #[test]
    #[ignore = "writes files; set ALPANA_EXPORT_DIR"]
    fn write_sample_export() {
        let dir = std::env::var("ALPANA_EXPORT_DIR").expect("ALPANA_EXPORT_DIR");
        let src = include_str!("../../../corpus/architecture/x-hld-aws-three-tier.mmd");
        let codes: Vec<String> = src
            .split(['(', ')'])
            .filter(|t| t.contains(':') && !t.contains(' ') && !t.contains('\n'))
            .map(str::to_owned)
            .collect();
        for f in mermaid_with_icon_packs("sample", src, &codes) {
            let path = std::path::Path::new(&dir).join(&f.path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, f.text).unwrap();
        }
    }
}

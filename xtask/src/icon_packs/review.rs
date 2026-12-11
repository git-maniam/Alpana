//! `cargo xtask icon-packs --review`: a self-contained HTML page showing every generated icon
//! with its exact Mermaid code, for checking the packs by eye (spec §6.2).
//!
//! The page is built from the outputs generated in memory, so it shows exactly what a normal run
//! would write. It is written to `target/icon-review.html` (never committed: it inlines vendor
//! artwork) and opened in the default browser. Development tool only; nothing here ships.

use std::fmt::Write as _;

use serde_json::Value;

use super::Outputs;

/// Pack prefixes in page order, with section titles.
const SECTIONS: &[(&str, &str)] = &[
    ("aws", "Amazon Web Services"),
    ("azure", "Microsoft Azure"),
    ("gcp", "Google Cloud (Iconify gcp)"),
    ("shape", "Alpana basic shapes"),
    ("builtin", "Mermaid built-in icons (unprefixed names)"),
];

pub(super) fn page(o: &Outputs) -> Result<String, String> {
    let pack = |file: &str| -> Result<Value, String> {
        let text = o
            .packs
            .get(file)
            .ok_or_else(|| format!("review: no {file}"))?;
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        Ok(v["icons"].clone())
    };
    let manifest: Value = serde_json::from_str(
        o.text
            .get("resources/icon-packs/generated/manifest.json")
            .ok_or("review: no manifest")?,
    )
    .map_err(|e| e.to_string())?;
    let man = &manifest["icons"];
    let aws_dark = pack("aws-dark.json.gz")?;
    let aliases: Vec<(String, String)> = o
        .text
        .get("resources/icon-packs/aliases/aws.tsv")
        .map(|t| {
            t.lines()
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .filter_map(|l| l.split_once('\t'))
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let mut body = String::new();
    let mut total = 0;
    for (prefix, title) in SECTIONS {
        let icons = pack(&format!("{prefix}.json.gz"))?;
        let icons = icons.as_object().ok_or("review: icons is not an object")?;
        let meta = |code: &str, key: &str| -> String {
            man[format!("{prefix}:{code}")][key]
                .as_str()
                .unwrap_or("")
                .to_string()
        };
        let mut codes: Vec<&String> = icons.keys().collect();
        codes.sort_by_key(|c| {
            (
                meta(c, "set"),
                meta(c, "category").to_lowercase(),
                (*c).clone(),
            )
        });
        total += codes.len();
        let _ = write!(
            body,
            r#"<h2 id="{prefix}">{title} <small>{} icons</small></h2><div class="g">"#,
            codes.len()
        );
        for code in codes {
            let (name, cat, set, conf) = (
                meta(code, "name"),
                meta(code, "category"),
                meta(code, "set"),
                meta(code, "confidence"),
            );
            let dark = if *prefix == "aws" {
                aws_dark.get(code.as_str())
            } else {
                None
            };
            let full = format!("{prefix}:{code}");
            let key = format!("{full} {name} {cat}").to_lowercase();
            let _ = write!(
                body,
                r#"<div class="c" data-k="{}">{}{}<b>{}</b><code>{full}</code><i>{} · {set} · {conf}{}</i></div>"#,
                esc(&key),
                icon_svg("lt", &icons[code.as_str()]),
                dark.map(|d| icon_svg("dk", d)).unwrap_or_default(),
                esc(&name),
                esc(&cat),
                if dark.is_some() { " · dark ✓" } else { "" },
            );
        }
        body.push_str("</div>");
    }
    let _ = write!(
        body,
        r#"<h2 id="alias">AWS aliases (O12) <small>{} old codes → preferred code</small></h2><table>"#,
        aliases.len()
    );
    for (old, new) in &aliases {
        let _ = write!(
            body,
            "<tr><td><code>aws:{old}</code></td><td>→</td><td><code>aws:{new}</code></td></tr>"
        );
    }
    body.push_str("</table>");
    Ok(TEMPLATE
        .replace("{{TOTAL}}", &total.to_string())
        .replace("{{BODY}}", &body))
}

fn icon_svg(class: &str, icon: &Value) -> String {
    format!(
        r#"<svg class="{class}" viewBox="0 0 {} {}">{}</svg>"#,
        icon["width"],
        icon["height"],
        icon["body"].as_str().unwrap_or("")
    )
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

const TEMPLATE: &str = r##"<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>Icon pack review</title><style>
body{font:13px -apple-system,system-ui,sans-serif;margin:0;background:#f7f8fa;color:#1c1f24}
header{position:sticky;top:0;background:#fff;border-bottom:1px solid #ddd;padding:10px 20px;display:flex;gap:16px;align-items:center;z-index:2}
header input[type=search]{font-size:14px;padding:6px 10px;width:320px;border:1px solid #ccc;border-radius:6px}
main{padding:0 20px 40px} h2 small{color:#888;font-weight:400}
.g{display:grid;grid-template-columns:repeat(auto-fill,minmax(150px,1fr));gap:8px}
.c{background:#fff;border:1px solid #e3e5e8;border-radius:8px;padding:10px;display:flex;flex-direction:column;align-items:center;text-align:center;gap:4px;cursor:copy}
.c svg{width:56px;height:56px;color:#333}.c b{font-size:12px}.c code{font-size:10.5px;color:#5046e5;word-break:break-all}.c i{font-size:10px;color:#888;font-style:normal}
.dk{display:none}body.dark{background:#16181c;color:#e6e6e6}body.dark .c{background:#232f3e;border-color:#333}body.dark header{background:#1e2127;border-color:#333}
body.dark .c:has(.dk) .lt{display:none}body.dark .c .dk{display:block}body.dark .c svg{color:#ddd}body.dark .c code{color:#a5b4fc}
table code{color:#5046e5}.note{background:#fff;border:1px solid #e3e5e8;border-radius:8px;padding:12px 16px;max-width:900px}
</style></head><body><header><strong>Icon pack review</strong>
<input type="search" id="q" placeholder="Filter by code, name or category…" autofocus>
<label><input type="checkbox" id="dm"> Dark appearance (AWS dark variants)</label><span id="n"></span>
<a href="#aws">AWS</a><a href="#azure">Azure</a><a href="#gcp">GCP</a><a href="#shape">Shapes</a><a href="#alias">Aliases</a></header><main>
<h2>What to review</h2><div class="note">Every one of the {{TOTAL}} icons that <code>cargo xtask icon-packs</code> writes to
<code>resources/icon-packs/generated/</code>, after sanitising, with its exact Mermaid code. Click a card to copy the code.
Look for icons that are blank or wrong, and for names you expect but cannot find.</div>
{{BODY}}
</main><script>
const q=document.getElementById('q'),cs=[...document.querySelectorAll('.c')],n=document.getElementById('n');
function f(){const v=q.value.toLowerCase().trim();let k=0;cs.forEach(c=>{const s=!v||c.dataset.k.includes(v);c.style.display=s?'':'none';k+=s});n.textContent=k+' shown'}
q.oninput=f;f();document.getElementById('dm').onchange=e=>document.body.classList.toggle('dark',e.target.checked);
cs.forEach(c=>c.onclick=()=>navigator.clipboard.writeText(c.querySelector('code').textContent));
</script></body></html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_lists_icons_dark_variants_and_aliases() {
        let mut o = Outputs::default();
        let icon = r#"{"body":"<path d=\"M0 0\"/>","width":48,"height":48}"#;
        for p in ["aws", "aws-dark", "azure", "gcp", "shape", "builtin"] {
            o.packs.insert(
                format!("{p}.json.gz"),
                format!(r#"{{"prefix":"{p}","icons":{{"x":{icon}}}}}"#),
            );
        }
        let entry = r#"{"name":"X & Y","set":"Service","category":"Cat","confidence":"high"}"#;
        o.text.insert(
            "resources/icon-packs/generated/manifest.json".into(),
            format!(
                r#"{{"icons":{{"aws:x":{entry},"azure:x":{entry},"gcp:x":{entry},"shape:x":{entry},"builtin:x":{entry}}}}}"#
            ),
        );
        o.text.insert(
            "resources/icon-packs/aliases/aws.tsv".into(),
            "# header\nx-48-light\tx\n".into(),
        );
        let html = page(&o).unwrap();
        assert!(html.contains("<code>aws:x</code>"));
        assert!(html.contains("<b>X &amp; Y</b>"));
        assert!(html.contains(r#"class="dk""#), "AWS dark variant is shown");
        assert!(html.contains("<code>aws:x-48-light</code>"));
        assert!(html.contains("Every one of the 5 icons"));
    }
}

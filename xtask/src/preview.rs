//! Code tab preview assets (ADR-0022, decision 7): the two Mermaid script files are checked against
//! `resources/preview/assets.sha256` and copied into `Contents/Resources/preview/`.

use super::root;
use std::path::PathBuf;
use std::process::Command;

/// The file name, its folder under `tools/oracle/node_modules`, and the package it comes from.
const ASSETS: [(&str, &str, &str); 2] = [
    ("mermaid.min.js", "mermaid/dist", "mermaid"),
    (
        "mermaid-zenuml.min.js",
        "@mermaid-js/mermaid-zenuml/dist",
        "@mermaid-js/mermaid-zenuml",
    ),
];

fn modules() -> PathBuf {
    root().join("tools/oracle/node_modules")
}

fn sha256(path: &std::path::Path) -> Result<String, String> {
    let out = Command::new("shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .map_err(|e| format!("shasum: {e}"))?;
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .map(str::to_owned)
        .ok_or_else(|| format!("shasum failed for {}", path.display()))
}

/// One asset: file name, path in `node_modules`, package name.
type Asset = (String, PathBuf, &'static str);

/// `Ok(None)` when the oracle's packages are not installed.
fn sources() -> Result<Option<Vec<Asset>>, String> {
    let files: Vec<_> = ASSETS
        .iter()
        .map(|(name, dir, pkg)| ((*name).to_owned(), modules().join(dir).join(name), *pkg))
        .collect();
    if files.iter().all(|(_, p, _)| !p.is_file()) {
        return Ok(None);
    }
    for (name, p, _) in &files {
        if !p.is_file() {
            return Err(format!("missing {name} at {}", p.display()));
        }
    }
    Ok(Some(files))
}

/// Compare each file with the committed hash. Skips (like the oracle) when the packages are not
/// installed, unless `ALPANA_REQUIRE_ORACLE=1`.
pub fn check() -> Result<(), String> {
    let Some(files) = sources()? else {
        if std::env::var_os("ALPANA_REQUIRE_ORACLE").is_some_and(|v| v == "1") {
            return Err("preview assets missing: run `npm ci` in tools/oracle".into());
        }
        eprintln!("SKIP: preview assets (tools/oracle/node_modules not installed)");
        return Ok(());
    };
    let expected = std::fs::read_to_string(root().join("resources/preview/assets.sha256"))
        .map_err(|e| e.to_string())?;
    for (name, path, _) in files {
        let want = expected
            .lines()
            .filter_map(|l| l.split_once("  "))
            .find(|(_, n)| *n == name)
            .map(|(h, _)| h)
            .ok_or_else(|| format!("{name} has no entry in assets.sha256"))?;
        let got = sha256(&path)?;
        if got != want {
            return Err(format!(
                "{name}: hash {got} does not match assets.sha256 ({want})"
            ));
        }
    }
    println!("preview assets match assets.sha256");
    Ok(())
}

/// Copy the checked files and a notices file into `res/preview`. Without the packages the bundle
/// is still built and the tab shows its "files not found" message.
pub fn bundle_into(res: &std::path::Path) -> Result<(), String> {
    let Some(files) = sources()? else {
        println!("no Preview assets bundled (run `npm ci` in tools/oracle to include them)");
        return Ok(());
    };
    check()?;
    let dest = res.join("preview");
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let mut notices = String::from(
        "# Third-party software in the Code tab preview\n\nBoth packages are MIT licensed and are loaded only into the off-screen preview web view.\n\n",
    );
    for (name, path, pkg) in &files {
        std::fs::copy(path, dest.join(name)).map_err(|e| e.to_string())?;
        let manifest = path.parent().and_then(|d| {
            let mut dir = d;
            loop {
                if dir.join("package.json").is_file() {
                    break Some(dir.join("package.json"));
                }
                dir = dir.parent()?;
            }
        });
        let version = manifest
            .and_then(|m| std::fs::read_to_string(m).ok())
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v["version"].as_str().map(str::to_owned))
            .unwrap_or_else(|| "unknown".into());
        notices.push_str(&format!("- {pkg} {version}: {name}\n"));
    }
    std::fs::write(dest.join("THIRD_PARTY.md"), notices).map_err(|e| e.to_string())?;
    println!("bundled Preview assets into {}", dest.display());
    Ok(())
}

/// ADR-0022, Verification: render a diagram full of network references with the headless dev
/// switch and assert that nothing connects to a local listener. A cargo test cannot do this
/// (`WKWebView` needs the main thread), so it is a step of its own: `cargo xtask check-preview-net`.
pub fn check_network() -> Result<(), String> {
    use std::io::ErrorKind;
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    let bin = root().join("target/debug/Alpana");
    if !bin.is_file() {
        return Err("build the app first: cargo build -p alp-app".into());
    }
    if sources()?.is_none() {
        return Err("preview assets missing: run `npm ci` in tools/oracle".into());
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let url = format!(
        "http://127.0.0.1:{}",
        listener.local_addr().map_err(|e| e.to_string())?.port()
    );

    // Control: the listener does see a connection when one is made.
    std::net::TcpStream::connect(listener.local_addr().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(100));
    if listener.accept().is_err() {
        return Err("control connection was not seen: the listener is broken".into());
    }

    let dir = std::env::temp_dir().join(format!("alpana-net-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let input = dir.join("net.mmd");
    let svg = dir.join("net.svg");
    std::fs::write(
        &input,
        format!(
            "flowchart LR\n  A[\"<img src='{url}/img'> label\"] --> B[\"![x]({url}/md)\"]\n  C --> D\n  click A href \"{url}/href\"\n  click C call fetch(\"{url}/call\")\n"
        ),
    )
    .map_err(|e| e.to_string())?;

    let status = Command::new(&bin)
        .arg(&input)
        .env("ALPANA_PREVIEW_SVG", &svg)
        .status()
        .map_err(|e| e.to_string())?;
    // Give a late request time to show up.
    let until = Instant::now() + Duration::from_secs(1);
    let mut hit = None;
    while Instant::now() < until && hit.is_none() {
        match listener.accept() {
            Ok(_) => hit = Some(()),
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50))
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    // The references must have reached the SVG, or the test proves nothing.
    let rendered = std::fs::read_to_string(&svg).is_ok_and(|t| t.contains(&format!("{url}/href")));
    let _ = std::fs::remove_dir_all(&dir);
    if hit.is_some() {
        return Err(
            "the Preview connected to the local listener: network access is not blocked".into(),
        );
    }
    if !status.success() || !rendered {
        return Err(format!(
            "the headless render did not produce an SVG that carries the link (status {status})"
        ));
    }
    println!("preview made no network connection while rendering links, callbacks and images");
    Ok(())
}

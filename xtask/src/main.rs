//! Build automation: `cargo xtask <bundle|check-minos|oracle|corpus|icon-packs [--check|--review]|ci>`.

mod corpus;
mod icon_packs;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const ARM: &str = "aarch64-apple-darwin";
/// Apple Silicon only, macOS 12 Monterey and later (ADR-0018 supersedes ADR-0002).
const MIN_ARM: &str = "12.0";
const BUNDLE_ID: &str = "in.alpana.app";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn run(cmd: &mut Command) -> Result<(), String> {
    eprintln!("$ {cmd:?}");
    let st = cmd.status().map_err(|e| format!("{cmd:?}: {e}"))?;
    if st.success() {
        Ok(())
    } else {
        Err(format!("{cmd:?} exited with {st}"))
    }
}

fn out(cmd: &mut Command) -> Result<String, String> {
    let o = cmd.output().map_err(|e| format!("{cmd:?}: {e}"))?;
    if !o.status.success() {
        return Err(format!("{cmd:?}: {}", String::from_utf8_lossy(&o.stderr)));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

fn build_release(target: &str, min: &str) -> Result<PathBuf, String> {
    run(Command::new("cargo")
        .args(["build", "--release", "-p", "alp-app", "--target", target])
        .env("MACOSX_DEPLOYMENT_TARGET", min)
        .current_dir(root()))?;
    Ok(root().join("target").join(target).join("release/Alpana"))
}

/// Minimum OS of a single-arch Mach-O: LC_BUILD_VERSION `minos` or LC_VERSION_MIN_MACOSX `version`.
fn minos(bin: &Path, arch: &str) -> Result<String, String> {
    let text = out(Command::new("otool").args(["-arch", arch, "-l"]).arg(bin))?;
    let mut lines = text.lines().map(str::trim);
    while let Some(l) = lines.next() {
        if l == "cmd LC_BUILD_VERSION" {
            for l in lines.by_ref() {
                if let Some(v) = l.strip_prefix("minos ") {
                    return Ok(v.into());
                }
            }
        }
        if l == "cmd LC_VERSION_MIN_MACOSX" {
            for l in lines.by_ref() {
                if let Some(v) = l.strip_prefix("version ") {
                    return Ok(v.into());
                }
            }
        }
    }
    Err(format!("no minimum-OS load command in {}", bin.display()))
}

fn check_minos(bin: &Path) -> Result<(), String> {
    let got = minos(bin, "arm64")?;
    println!("arm64: minos {got} (want {MIN_ARM})");
    if got == MIN_ARM {
        Ok(())
    } else {
        Err(format!("arm64: {got} != {MIN_ARM}"))
    }
}

/// The release binary (arm64 only).
fn release_binary() -> Result<PathBuf, String> {
    build_release(ARM, MIN_ARM)
}

fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn info_plist() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Alpana</string>
<key>CFBundleDisplayName</key><string>Alpana</string>
<key>CFBundleIdentifier</key><string>{BUNDLE_ID}</string>
<key>CFBundleExecutable</key><string>Alpana</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{v}</string>
<key>CFBundleVersion</key><string>{v}</string>
<key>LSMinimumSystemVersion</key><string>12.0</string>
<key>LSArchitecturePriority</key><array><string>arm64</string></array>
<key>NSHighResolutionCapable</key><true/>
<key>NSSupportsAutomaticGraphicsSwitching</key><true/>
<key>CFBundleDocumentTypes</key><array>
<dict><key>CFBundleTypeName</key><string>Mermaid Diagram</string>
<key>CFBundleTypeRole</key><string>Editor</string>
<key>LSItemContentTypes</key><array><string>in.alpana.mermaid</string></array></dict>
<dict><key>CFBundleTypeName</key><string>Alpana Canvas</string>
<key>CFBundleTypeRole</key><string>Editor</string>
<key>LSItemContentTypes</key><array><string>in.alpana.diagram</string></array></dict>
</array>
<key>UTExportedTypeDeclarations</key><array>
<dict><key>UTTypeIdentifier</key><string>in.alpana.mermaid</string>
<key>UTTypeDescription</key><string>Mermaid Diagram</string>
<key>UTTypeConformsTo</key><array><string>public.plain-text</string></array>
<key>UTTypeTagSpecification</key><dict><key>public.filename-extension</key><array><string>mmd</string><string>mermaid</string></array></dict></dict>
<dict><key>UTTypeIdentifier</key><string>in.alpana.diagram</string>
<key>UTTypeDescription</key><string>Alpana Canvas</string>
<key>UTTypeConformsTo</key><array><string>public.json</string></array>
<key>UTTypeTagSpecification</key><dict><key>public.filename-extension</key><array><string>alpdiag</string></array></dict></dict>
</array>
</dict></plist>
"#,
        v = version()
    )
}

fn bundle() -> Result<PathBuf, String> {
    let bin = release_binary()?;
    check_minos(&bin)?;
    let app = root().join("target/bundle/Alpana.app");
    let _ = std::fs::remove_dir_all(&app);
    let macos = app.join("Contents/MacOS");
    let res = app.join("Contents/Resources");
    std::fs::create_dir_all(&macos).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&res).map_err(|e| e.to_string())?;
    std::fs::copy(&bin, macos.join("Alpana")).map_err(|e| e.to_string())?;
    std::fs::write(app.join("Contents/Info.plist"), info_plist()).map_err(|e| e.to_string())?;
    // Rounded-square icon on every macOS version (ADR-0006).
    let iconset = root().join("resources/brand/icon/AppIcon.iconset");
    run(Command::new("iconutil")
        .args(["-c", "icns"])
        .arg(&iconset)
        .arg("-o")
        .arg(res.join("AppIcon.icns")))?;
    // Optional preview runtime (docs/DAC_SPEC.md): a prepared, relocatable directory with
    // `bin/python` (with `diagrams` installed) and `graphviz/bin/dot`. Nothing is bundled by
    // default: redistribution of Python, Graphviz and the Diagrams artwork needs a licence
    // review first.
    if let Some(dir) = std::env::var_os("ALPANA_RUNTIME_DIR") {
        let dest = res.join("runtime");
        run(Command::new("cp").arg("-R").arg(&dir).arg(&dest))?;
        println!("bundled preview runtime from {}", Path::new(&dir).display());
    }
    // Ad-hoc sign by default; set ALPANA_SIGN_IDENTITY for Developer ID.
    let id = std::env::var("ALPANA_SIGN_IDENTITY").unwrap_or_else(|_| "-".into());
    run(Command::new("codesign")
        .args(["--force", "--deep", "-s", &id])
        .arg(&app))?;
    println!("bundled {}", app.display());
    Ok(app)
}

fn oracle() -> Result<(), String> {
    let dir = root().join("tools/oracle");
    if !dir.join("node_modules").exists() {
        if std::env::var("ALPANA_REQUIRE_ORACLE").is_ok() {
            return Err("oracle not installed (tools/oracle: npm ci)".into());
        }
        println!("SKIP: oracle not installed");
        return Ok(());
    }
    run(Command::new("cargo")
        .args(["test", "--workspace", "--", "--ignored", "oracle"])
        .current_dir(root()))
}

fn ci() -> Result<(), String> {
    let r = root();
    icon_packs::run(&["--check".to_string()])?;
    run(Command::new("cargo")
        .args(["fmt", "--check"])
        .current_dir(&r))?;
    run(Command::new("cargo")
        .args([
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ])
        .current_dir(&r))?;
    run(Command::new("cargo")
        .args(["test", "--workspace"])
        .current_dir(&r))?;
    if Command::new("cargo")
        .arg("deny")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        run(Command::new("cargo")
            .args(["deny", "check"])
            .current_dir(&r))?;
    } else {
        eprintln!("SKIP: cargo-deny not installed");
    }
    oracle()?;
    let bin = release_binary()?;
    check_minos(&bin)
}

fn main() -> ExitCode {
    let cmd = std::env::args().nth(1).unwrap_or_default();
    let res = match cmd.as_str() {
        "bundle" => bundle().map(|_| ()),
        "check-minos" => release_binary().and_then(|b| check_minos(&b)),
        "oracle" => oracle(),
        "corpus" => corpus::run(),
        "icon-packs" => icon_packs::run(&std::env::args().skip(2).collect::<Vec<_>>()),
        "ci" => ci(),
        _ => Err(
            "usage: cargo xtask <bundle|check-minos|oracle|corpus|icon-packs [--check|--review]|ci>".into(),
        ),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

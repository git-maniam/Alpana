//! Build automation: `cargo xtask <bundle|installer|dmg|notarize|check-minos|oracle|corpus|icon-packs [--check|--review]|ci>`.

mod corpus;
mod icon_packs;
mod release;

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

/// The runtime to bundle: `ALPANA_RUNTIME_DIR`, else `target/runtime` when it holds a Python.
fn runtime_source() -> Option<PathBuf> {
    let dir = std::env::var_os("ALPANA_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root().join("target/runtime"));
    dir.join("bin/python").exists().then_some(dir)
}

/// `major.minor` of a version such as `12.0` or `11.0.1`.
fn version_pair(v: &str) -> (u32, u32) {
    let mut it = v.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0))
}

/// Every Mach-O file in the runtime must run on macOS 12 and load only system libraries or
/// libraries inside the runtime (`@rpath`, `@loader_path`, `@executable_path`).
fn check_runtime(dir: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() {
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                let in_bin = path
                    .parent()
                    .and_then(|p| p.file_name())
                    .is_some_and(|n| n == "bin");
                if matches!(ext, "so" | "dylib") || in_bin {
                    files.push(path);
                }
            }
        }
    }
    let (mut checked, mut problems) = (0, Vec::new());
    for f in files {
        let build = Command::new("vtool").arg("-show-build").arg(&f).output();
        let Ok(build) = build else { continue };
        let text = String::from_utf8_lossy(&build.stdout);
        let Some(minos) = text.lines().find_map(|l| l.trim().strip_prefix("minos ")) else {
            continue; // not a Mach-O file (a script in bin/)
        };
        checked += 1;
        if version_pair(minos) > version_pair(MIN_ARM) {
            problems.push(format!("{}: minos {minos}", f.display()));
        }
        let libs = Command::new("otool")
            .arg("-L")
            .arg(&f)
            .output()
            .map_err(|e| e.to_string())?;
        for l in String::from_utf8_lossy(&libs.stdout).lines().skip(1) {
            let name = l.trim().split(" (").next().unwrap_or("");
            let ok = name.starts_with("/usr/lib/")
                || name.starts_with("/System/")
                || name.starts_with('@')
                || !name.starts_with('/');
            if !ok {
                problems.push(format!("{}: links {name}", f.display()));
            }
        }
        let rp = Command::new("otool")
            .arg("-l")
            .arg(&f)
            .output()
            .map_err(|e| e.to_string())?;
        let rp = String::from_utf8_lossy(&rp.stdout);
        for l in rp.lines().filter(|l| l.trim().starts_with("path ")) {
            let path = l
                .trim()
                .trim_start_matches("path ")
                .split(" (")
                .next()
                .unwrap_or("");
            if path.starts_with('/') {
                problems.push(format!("{}: rpath {path}", f.display()));
            }
        }
    }
    println!("runtime: {checked} Mach-O files checked (minos <= {MIN_ARM}, no outside libraries)");
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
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
<key>CFBundleTypeIconFile</key><string>DocumentIcon</string>
<key>LSItemContentTypes</key><array><string>in.alpana.mermaid</string></array></dict>
<dict><key>CFBundleTypeName</key><string>Alpana Canvas</string>
<key>CFBundleTypeRole</key><string>Editor</string>
<key>CFBundleTypeIconFile</key><string>DocumentIcon</string>
<key>LSItemContentTypes</key><array><string>in.alpana.diagram</string></array></dict>
<dict><key>CFBundleTypeName</key><string>Markdown Document</string>
<key>CFBundleTypeRole</key><string>Editor</string>
<key>LSHandlerRank</key><string>Alternate</string>
<key>LSItemContentTypes</key><array><string>net.daringfireball.markdown</string></array></dict>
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

/// Compiles `resources/windows/alpana.iss` with Inno Setup over the portable folder (ADR-0028).
fn installer() -> Result<(), String> {
    if !cfg!(windows) {
        return Err("the installer is built on Windows".into());
    }
    let iscc = [
        ("LOCALAPPDATA", "Programs"),
        ("ProgramFiles(x86)", ""),
        ("ProgramFiles", ""),
    ]
    .iter()
    .filter_map(|(var, sub)| std::env::var_os(var).map(|p| PathBuf::from(p).join(sub)))
    .map(|p| p.join("Inno Setup 6").join("ISCC.exe"))
    .find(|p| p.exists())
    .ok_or("Inno Setup 6 not found (winget install JRSoftware.InnoSetup)")?;
    bundle_windows()?;
    let r = root();
    let version = version();
    let source = r
        .join("target")
        .join("bundle")
        .join(format!("Alpana-{version}-win-x64"));
    run(Command::new(iscc)
        .arg(format!("/DAppVersion={version}"))
        .arg(format!("/DSourceDir={}", source.display()))
        .arg(format!("/O{}", r.join("target").join("bundle").display()))
        .arg(r.join("resources").join("windows").join("alpana.iss")))
}

/// Windows x64: a portable folder and zip, `target/bundle/Alpana-<version>-win-x64.zip`, holding
/// `Alpana.exe` and, when `ALPANA_RUNTIME_DIR` is set, the preview runtime.
fn bundle_windows() -> Result<PathBuf, String> {
    let r = root();
    run(Command::new("cargo")
        .args(["build", "--release", "-p", "alp-app"])
        .current_dir(&r))?;
    let name = format!("Alpana-{}-win-x64", version());
    let dir = r.join("target/bundle").join(&name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::copy(r.join("target/release/Alpana.exe"), dir.join("Alpana.exe"))
        .map_err(|e| e.to_string())?;
    // Authenticode: set ALPANA_WIN_SIGN_THUMBPRINT to a code-signing certificate in the user's
    // store (`signtool` from the Windows SDK must be on PATH). Unset: the exe stays unsigned.
    if let Ok(thumb) = std::env::var("ALPANA_WIN_SIGN_THUMBPRINT") {
        let exe = dir.join("Alpana.exe");
        run(Command::new("signtool")
            .args(["sign", "/sha1", &thumb, "/fd", "SHA256"])
            .args(["/tr", "http://timestamp.digicert.com", "/td", "SHA256"])
            .arg(&exe))?;
        run(Command::new("signtool").args(["verify", "/pa"]).arg(&exe))?;
    } else {
        println!("unsigned: set ALPANA_WIN_SIGN_THUMBPRINT to sign Alpana.exe");
    }
    if let Ok(rt) = std::env::var("ALPANA_RUNTIME_DIR") {
        // robocopy exits 0-7 on success and 8 or more on failure.
        let status = Command::new("robocopy")
            .arg(&rt)
            .arg(dir.join("runtime"))
            .args(["/E", "/NFL", "/NDL", "/NJH", "/NJS"])
            .status()
            .map_err(|e| format!("robocopy: {e}"))?;
        if !status.code().is_some_and(|c| c < 8) {
            return Err(format!("robocopy {rt}: {status}"));
        }
    }
    let zip = r.join("target/bundle").join(format!("{name}.zip"));
    let _ = std::fs::remove_file(&zip);
    run(Command::new("powershell")
        .args(["-NoProfile", "-Command"])
        .arg(format!(
            "Compress-Archive -Path '{}' -DestinationPath '{}'",
            dir.display(),
            zip.display()
        )))?;
    println!("wrote {}", zip.display());
    Ok(zip)
}

fn bundle() -> Result<PathBuf, String> {
    if cfg!(windows) {
        return bundle_windows();
    }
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
    // Document icon for .mmd / .mermaid / .alpdiag (CFBundleTypeIconFile).
    run(Command::new("iconutil")
        .args(["-c", "icns"])
        .arg(root().join("resources/brand/icon/DocumentIcon.iconset"))
        .arg("-o")
        .arg(res.join("DocumentIcon.icns")))?;
    // Preview runtime (docs/DAC_SPEC.md): `tools/build-runtime.sh` output, or the directory in
    // `ALPANA_RUNTIME_DIR`. Without either, the app still works and finds a runtime on the
    // machine at run time.
    if let Some(dir) = runtime_source() {
        check_runtime(&dir)?;
        let dest = res.join("runtime");
        run(Command::new("cp").arg("-R").arg(&dir).arg(&dest))?;
        println!("bundled preview runtime from {}", dir.display());
    } else {
        println!("no preview runtime bundled (run tools/build-runtime.sh to include one)");
    }
    // Ad-hoc sign by default; set ALPANA_SIGN_IDENTITY for Developer ID.
    let id = std::env::var("ALPANA_SIGN_IDENTITY").unwrap_or_else(|_| "-".into());
    let mut sign = Command::new("codesign");
    sign.args(["--force", "--deep", "-s", &id]);
    if id != "-" {
        // Notarization requires the hardened runtime and a secure timestamp.
        sign.args(["--options", "runtime", "--timestamp"]);
    }
    run(sign.arg(&app))?;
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
    if !cfg!(target_os = "macos") {
        // The arm64 slice and its minos check are macOS-only; elsewhere build the host binary.
        return run(Command::new("cargo")
            .args(["build", "--release", "-p", "alp-app"])
            .current_dir(&r));
    }
    let bin = release_binary()?;
    check_minos(&bin)
}

fn main() -> ExitCode {
    let cmd = std::env::args().nth(1).unwrap_or_default();
    let res = match cmd.as_str() {
        "bundle" => bundle().map(|_| ()),
        "check-runtime" => runtime_source()
            .ok_or_else(|| "no runtime (run tools/build-runtime.sh)".to_string())
            .and_then(|d| check_runtime(&d)),
        "check-minos" => release_binary().and_then(|b| check_minos(&b)),
        "oracle" => oracle(),
        "corpus" => corpus::run(),
        "icon-packs" => icon_packs::run(&std::env::args().skip(2).collect::<Vec<_>>()),
        "installer" => installer(),
        "dmg" => release::dmg(),
        "notarize" => release::notarize(),
        "ci" => ci(),
        _ => Err(
            "usage: cargo xtask <bundle|installer|check-minos|oracle|corpus|icon-packs [--check|--review]|ci>".into(),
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

#[cfg(test)]
mod tests {
    use super::info_plist;

    #[test]
    fn plist_registers_markdown_as_alternate_editor() {
        let p = info_plist();
        let at = p
            .find("net.daringfireball.markdown")
            .expect("markdown type");
        let start = p[..at].rfind("<dict>").unwrap();
        let end = at + p[at..].find("</dict>").unwrap();
        let entry = &p[start..end];
        assert!(entry.contains("<key>CFBundleTypeRole</key><string>Editor</string>"));
        assert!(entry.contains("<key>LSHandlerRank</key><string>Alternate</string>"));
        assert_eq!(p.matches("<dict>").count(), p.matches("</dict>").count());
    }

    #[test]
    fn plist_is_valid() {
        let dir = std::env::temp_dir().join(format!("xtask-plist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("Info.plist");
        std::fs::write(&f, info_plist()).unwrap();
        if let Ok(out) = std::process::Command::new("plutil")
            .arg("-lint")
            .arg(&f)
            .output()
        {
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stdout)
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

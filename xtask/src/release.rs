//! Release steps after `cargo xtask bundle`: the disk image and notarization (M9).
//!
//! `dmg` needs the bundle signed with a Developer ID (`ALPANA_SIGN_IDENTITY`), or it warns and
//! builds an unsigned image for local testing. `notarize` uploads the image to Apple with the
//! notarytool keychain profile (default `alpana-notary`, override with `ALPANA_NOTARY_PROFILE`),
//! waits, and staples the ticket. It never runs as part of `ci`.

use std::path::PathBuf;
use std::process::Command;

use crate::{root, run, version};

/// Where the finished image goes.
pub fn dmg_path() -> PathBuf {
    root().join(format!("target/bundle/Alpana-{}.dmg", version()))
}

/// Builds `target/bundle/Alpana-<version>.dmg` from the existing bundle: the app next to an
/// Applications shortcut, compressed, and signed when an identity is set.
#[cfg(target_os = "macos")]
pub fn dmg() -> Result<(), String> {
    let app = root().join("target/bundle/Alpana.app");
    if !app.exists() {
        return Err("no bundle: run `cargo xtask bundle` first".into());
    }
    let stage = root().join("target/bundle/dmg-stage");
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    // `ditto` keeps the signature and extended attributes that a plain copy can lose.
    run(Command::new("ditto")
        .arg(&app)
        .arg(stage.join("Alpana.app")))?;
    std::os::unix::fs::symlink("/Applications", stage.join("Applications"))
        .map_err(|e| e.to_string())?;
    let dmg = dmg_path();
    let _ = std::fs::remove_file(&dmg);
    run(Command::new("hdiutil")
        .args([
            "create",
            "-volname",
            "Alpana",
            "-format",
            "UDZO",
            "-ov",
            "-srcfolder",
        ])
        .arg(&stage)
        .arg(&dmg))?;
    let _ = std::fs::remove_dir_all(&stage);
    match std::env::var("ALPANA_SIGN_IDENTITY") {
        Ok(id) if id != "-" => {
            run(Command::new("codesign")
                .args(["--force", "--timestamp", "-s", &id])
                .arg(&dmg))?;
        }
        _ => eprintln!("warning: ALPANA_SIGN_IDENTITY not set, the image is not signed"),
    }
    println!("disk image {}", dmg.display());
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn dmg() -> Result<(), String> {
    Err("building a disk image requires macOS".into())
}

/// Submits the image to Apple, waits for the verdict and staples the ticket.
pub fn notarize() -> Result<(), String> {
    let dmg = dmg_path();
    if !dmg.exists() {
        return Err("no disk image: run `cargo xtask dmg` first".into());
    }
    let profile = std::env::var("ALPANA_NOTARY_PROFILE").unwrap_or_else(|_| "alpana-notary".into());
    run(Command::new("xcrun")
        .args(["notarytool", "submit"])
        .arg(&dmg)
        .args(["--keychain-profile", &profile, "--wait"]))?;
    run(Command::new("xcrun").args(["stapler", "staple"]).arg(&dmg))?;
    run(Command::new("xcrun")
        .args(["stapler", "validate"])
        .arg(&dmg))?;
    Ok(())
}

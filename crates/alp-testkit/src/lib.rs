//! Test support: the `mmdc` oracle.

pub mod corpus;

use std::path::{Path, PathBuf};
use std::process::Command;

fn oracle_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/oracle")
}

/// True when the oracle is installed. Otherwise tests SKIP, unless `ALPANA_REQUIRE_ORACLE` is set,
/// in which case this panics so CI cannot silently skip.
pub fn oracle_available() -> bool {
    let ok = oracle_dir().join("node_modules").exists();
    if !ok && std::env::var_os("ALPANA_REQUIRE_ORACLE").is_some() {
        panic!("oracle required but tools/oracle/node_modules is missing (run `npm ci`)");
    }
    ok
}

/// Render `source` with the pinned mmdc. `Err` carries mmdc's message.
pub fn render(source: &str) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!(
        "alp-oracle-{}-{:x}",
        std::process::id(),
        fxhash(source)
    ));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let f = dir.join("in.mmd");
    std::fs::write(&f, source).map_err(|e| e.to_string())?;
    let out = Command::new("node")
        .arg(oracle_dir().join("render.mjs"))
        .arg(&f)
        .current_dir(oracle_dir())
        .output()
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&dir);
    let line = String::from_utf8_lossy(&out.stdout);
    if line.contains("\"ok\":true") {
        Ok(())
    } else {
        Err(line.into_owned() + &String::from_utf8_lossy(&out.stderr))
    }
}

fn fxhash(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "oracle"]
    fn oracle_accepts_valid_and_rejects_invalid() {
        if !oracle_available() {
            eprintln!("SKIP: oracle not installed");
            return;
        }
        assert!(render("flowchart TD\n    A --> B\n").is_ok());
        assert!(render("flowchart TD\n    A --> --> ((\n").is_err());
    }
}

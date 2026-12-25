//! Logging and crash reports (NFR-014).
//!
//! Finder launches have no visible stderr, so records go to `~/Library/Logs/Alpana/alpana.log`
//! (owner-only, rotated to `alpana.log.1` at 1 MiB, once per start). The default level is `warn`
//! in release builds and `info` in debug builds; `RUST_LOG` overrides it. When stderr is a
//! terminal the records go there too. The panic hook logs the place, thread and a backtrace but
//! never the panic message, which can carry diagram text.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, IsTerminal};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tracing_subscriber::fmt::writer::MakeWriterExt;
use tracing_subscriber::EnvFilter;

/// A log this big is moved aside at the next start.
const MAX_LOG_BYTES: u64 = 1 << 20;

/// `~/Library/Logs/Alpana`, from `HOME` (no path is hard-coded).
fn log_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Logs/Alpana"))
}

/// Opens `alpana.log` in `dir` for appending, creating the folder (0700) and the file (0600) and
/// rotating a full log first. Keeps one older log, `alpana.log.1`.
fn open_log(dir: &Path) -> io::Result<File> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let path = dir.join("alpana.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() >= MAX_LOG_BYTES) {
        let _ = fs::rename(&path, dir.join("alpana.log.1"));
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)
}

/// Starts logging and installs the panic hook. Call first in `main`.
pub fn init() {
    let default = if cfg!(debug_assertions) {
        "info"
    } else {
        "warn"
    };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false);
    let file = log_dir().and_then(|d| open_log(&d).ok());
    match (file, io::stderr().is_terminal()) {
        (Some(f), true) => builder.with_writer(io::stderr.and(Mutex::new(f))).init(),
        (Some(f), false) => builder.with_writer(Mutex::new(f)).init(),
        (None, _) => builder.with_writer(io::stderr).init(),
    }
    install_panic_hook();
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info
            .location()
            .map_or_else(String::new, |l| format!("{}:{}", l.file(), l.line()));
        let thread = std::thread::current();
        let backtrace = std::backtrace::Backtrace::force_capture();
        tracing::error!(
            place = %place,
            thread = thread.name().unwrap_or("unnamed"),
            backtrace = %backtrace,
            "panic (message withheld: it may hold diagram text)"
        );
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("alp-diag-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn the_log_is_private_and_a_full_one_is_rotated() {
        let dir = temp("rotate");
        drop(open_log(&dir).unwrap());
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("alpana.log")), 0o600);

        fs::write(dir.join("alpana.log"), vec![b'x'; MAX_LOG_BYTES as usize]).unwrap();
        drop(open_log(&dir).unwrap());
        assert_eq!(fs::metadata(dir.join("alpana.log")).unwrap().len(), 0);
        assert_eq!(
            fs::metadata(dir.join("alpana.log.1")).unwrap().len(),
            MAX_LOG_BYTES
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}

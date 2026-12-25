//! OpenTofu folder export (CR-010 T6, spec `docs/OPENTOFU.md` §8.1 and §13).
//!
//! Writes the five files of a generated configuration into a folder. [`plan`] says what the
//! export would overwrite, shadow or refuse; [`write`] stages all five files and replaces the
//! targets with a rollback; [`format`] optionally runs `tofu fmt -` over each file.
//! Nothing here runs a shell or touches the network, and no error carries file content.

use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The five files, in section order (`versions`, `providers`, `variables`, `main`, `outputs`).
pub const FILE_NAMES: [&str; 5] = [
    "versions.tofu",
    "providers.tofu",
    "variables.tofu",
    "main.tofu",
    "outputs.tofu",
];

/// Longest the formatter may run for one file.
pub const FORMAT_TIMEOUT: Duration = Duration::from_secs(5);
/// Most output the formatter may produce for one file.
pub const FORMAT_MAX_OUTPUT: usize = 10 * 1024 * 1024;
/// Where `tofu` is looked for when `PATH` has none (GUI launches on macOS).
const FALLBACKS: [&str; 2] = ["/opt/homebrew/bin/tofu", "/usr/local/bin/tofu"];
/// The only `PATH` the formatter sees.
const FORMAT_PATH: &str = "/usr/bin:/bin";

/// Why an export could not be planned or written. No variant carries file content.
#[derive(Debug)]
pub enum ExportError {
    /// The target folder is not a directory.
    NotADirectory(PathBuf),
    /// A target file is a symbolic link; the export refuses to write through it.
    Symlink(PathBuf),
    /// A file operation failed; nothing was replaced, or everything was restored.
    Io {
        /// What was being done.
        action: &'static str,
        /// The path involved.
        path: PathBuf,
        /// The OS error kind.
        kind: io::ErrorKind,
    },
    /// A replacement failed and the old files could not all be restored.
    RollbackFailed {
        /// Backups that still hold the previous content.
        recovery: Vec<PathBuf>,
    },
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotADirectory(p) => write!(f, "{} is not a folder", p.display()),
            Self::Symlink(p) => write!(f, "{} is a symbolic link; refusing to write", p.display()),
            Self::Io { action, path, kind } => {
                write!(f, "could not {action} {}: {kind}", path.display())
            }
            Self::RollbackFailed { recovery } => {
                write!(f, "restore failed; previous files are kept at")?;
                for p in recovery {
                    write!(f, " {}", p.display())?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ExportError {}

/// A same-base-name file that hides or is hidden by one of the five.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shadow {
    /// The exported file (`variables.tofu`).
    pub target: &'static str,
    /// The existing file with the same base name (`variables.tf`).
    pub existing: String,
    /// The exported file is zero bytes, so it hides the existing one without replacing it.
    pub target_is_empty: bool,
}

/// What an export into a folder would do, for the confirmation dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// Exact paths that exist and will be overwritten.
    pub overwrite: Vec<PathBuf>,
    /// Same-base-name `.tf` files (and `.tofu` files other than the five names).
    pub shadows: Vec<Shadow>,
    /// `override.*` and `*_override.*` files in the folder.
    pub overrides: Vec<String>,
    /// Every `.tf` / `.tofu` file already in the folder (confirm before writing).
    pub existing_config: Vec<String>,
}

impl Plan {
    /// The folder already holds configuration, so the user must confirm.
    #[must_use]
    pub fn needs_confirmation(&self) -> bool {
        !self.existing_config.is_empty()
    }
}

fn io_err(action: &'static str, path: &Path, e: &io::Error) -> ExportError {
    ExportError::Io {
        action,
        path: path.to_path_buf(),
        kind: e.kind(),
    }
}

fn is_config(name: &str) -> bool {
    name.ends_with(".tf") || name.ends_with(".tofu")
}

fn is_override(name: &str) -> bool {
    let stem = name
        .strip_suffix(".tofu")
        .or_else(|| name.strip_suffix(".tf"));
    stem.is_some_and(|s| s == "override" || s.ends_with("_override"))
}

/// Refuses a symlink among the five target paths. Parent directories are not checked.
fn check_symlinks(dir: &Path) -> Result<(), ExportError> {
    for name in FILE_NAMES {
        let path = dir.join(name);
        match fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_symlink() => return Err(ExportError::Symlink(path)),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err("inspect", &path, &e)),
        }
    }
    Ok(())
}

/// Describes what writing `files` into `dir` would overwrite and shadow.
///
/// # Errors
/// `dir` is not a folder, a target is a symbolic link, or the folder cannot be read.
pub fn plan(dir: &Path, files: &[String; 5]) -> Result<Plan, ExportError> {
    if !dir.is_dir() {
        return Err(ExportError::NotADirectory(dir.to_path_buf()));
    }
    check_symlinks(dir)?;
    let mut plan = Plan::default();
    for name in FILE_NAMES {
        let path = dir.join(name);
        if fs::symlink_metadata(&path).is_ok() {
            plan.overwrite.push(path);
        }
    }
    let mut names: Vec<String> = fs::read_dir(dir)
        .map_err(|e| io_err("read", dir, &e))?
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_config(n))
        .collect();
    names.sort();
    for (name, text) in FILE_NAMES.iter().zip(files) {
        let base = name.trim_end_matches(".tofu");
        for ext in ["tf", "tofu"] {
            let other = format!("{base}.{ext}");
            if other != *name && names.contains(&other) {
                plan.shadows.push(Shadow {
                    target: name,
                    existing: other,
                    target_is_empty: text.is_empty(),
                });
            }
        }
    }
    plan.overrides = names.iter().filter(|n| is_override(n)).cloned().collect();
    plan.existing_config = names;
    Ok(plan)
}

/// Writes the five files into `dir`, all or nothing.
///
/// # Errors
/// See [`ExportError`]; on any error the folder holds its previous files.
pub fn write(dir: &Path, files: &[String; 5]) -> Result<(), ExportError> {
    write_with(dir, files, &|from, to| fs::rename(from, to))
}

/// [`write`] with the replacing rename supplied, so a test can fail the Nth replacement. Only
/// the step that puts a staged file in place goes through `rename`; restoring does not.
///
/// # Errors
/// See [`write`].
pub fn write_with(
    dir: &Path,
    files: &[String; 5],
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> Result<(), ExportError> {
    if !dir.is_dir() {
        return Err(ExportError::NotADirectory(dir.to_path_buf()));
    }
    check_symlinks(dir)?;
    let id = unique_id();
    let targets: Vec<PathBuf> = FILE_NAMES.iter().map(|n| dir.join(n)).collect();
    let staged: Vec<PathBuf> = FILE_NAMES
        .iter()
        .map(|n| dir.join(format!(".{n}.alpana-new-{id}")))
        .collect();
    let backups: Vec<PathBuf> = FILE_NAMES
        .iter()
        .map(|n| dir.join(format!(".{n}.alpana-bak-{id}")))
        .collect();
    let cleanup = |paths: &[PathBuf]| {
        for p in paths {
            let _ = fs::remove_file(p);
        }
    };

    // 1. Stage all five next to their targets.
    for (path, text) in staged.iter().zip(files) {
        let res = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()));
        if let Err(e) = res {
            cleanup(&staged);
            return Err(io_err("stage", path, &e));
        }
    }
    // 2. Snapshot every existing target before the first replacement.
    let mut had = [false; 5];
    for i in 0..5 {
        if fs::symlink_metadata(&targets[i]).is_ok() {
            if let Err(e) = fs::copy(&targets[i], &backups[i]) {
                cleanup(&staged);
                cleanup(&backups);
                return Err(io_err("back up", &targets[i], &e));
            }
            had[i] = true;
        }
    }
    // 3. Replace; on a failure put everything back.
    let mut replaced = 0;
    let mut failure = None;
    for i in 0..5 {
        match rename(&staged[i], &targets[i]) {
            Ok(()) => replaced += 1,
            Err(e) => {
                failure = Some(io_err("replace", &targets[i], &e));
                break;
            }
        }
    }
    let Some(err) = failure else {
        cleanup(&backups);
        return Ok(());
    };
    let recovery = roll_back(replaced, &had, &backups, &targets);
    // A target whose replace failed is untouched (rename is atomic), so its backup is spare.
    cleanup(&staged);
    if recovery.is_empty() {
        cleanup(&backups);
        Err(err)
    } else {
        cleanup(&backups[replaced..]);
        Err(ExportError::RollbackFailed { recovery })
    }
}

/// Undo the first `replaced` replacements: put each backup back, or remove a file that was new.
/// Returns every path that could not be restored (the backup that stays, or the new file left behind).
fn roll_back(
    replaced: usize,
    had: &[bool],
    backups: &[PathBuf],
    targets: &[PathBuf],
) -> Vec<PathBuf> {
    let mut recovery = Vec::new();
    for i in 0..replaced {
        if had[i] {
            if fs::rename(&backups[i], &targets[i]).is_err() {
                recovery.push(backups[i].clone());
            }
        } else if fs::remove_file(&targets[i]).is_err() {
            recovery.push(targets[i].clone());
        }
    }
    recovery
}

/// Whether `name` is a plain file name of an added file (`terraform.tfvars`, `extra.tofu`):
/// no folder part, no leading dot, a known extension, and not one of the five.
fn is_added_name(name: &str) -> bool {
    let known = [".tofu", ".tf", ".tfvars", ".tfvars.json"]
        .iter()
        .find_map(|e| name.strip_suffix(e))
        .is_some_and(|stem| !stem.is_empty());
    known
        && !name.starts_with('.')
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && !FILE_NAMES.contains(&name)
}

/// The paths among `files` (name, text) that already exist in `dir`, for the overwrite prompt.
/// Names that are not plain file names are left out; [`write_added`] refuses them.
///
/// # Errors
/// A target is a symbolic link.
pub fn plan_added(dir: &Path, files: &[(String, String)]) -> Result<Vec<PathBuf>, ExportError> {
    let mut existing = Vec::new();
    for (name, _) in files.iter().filter(|(n, _)| is_added_name(n)) {
        let path = dir.join(name);
        match fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_symlink() => return Err(ExportError::Symlink(path)),
            Ok(_) => existing.push(path),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err("inspect", &path, &e)),
        }
    }
    Ok(existing)
}

/// Writes the files the user added beside the five, each through a staged file and a rename.
/// A name that is not a plain file name is skipped.
///
/// # Errors
/// `dir` is not a folder, a target is a symbolic link, or a write fails; files written before
/// the failure stay.
pub fn write_added(dir: &Path, files: &[(String, String)]) -> Result<(), ExportError> {
    if !dir.is_dir() {
        return Err(ExportError::NotADirectory(dir.to_path_buf()));
    }
    plan_added(dir, files)?;
    for (name, text) in files.iter().filter(|(n, _)| is_added_name(n)) {
        let staged = dir.join(format!(".{name}.alpana-new-{}", unique_id()));
        let res = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged)
            .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()));
        if let Err(e) = res {
            let _ = fs::remove_file(&staged);
            return Err(io_err("stage", &staged, &e));
        }
        let target = dir.join(name);
        if let Err(e) = fs::rename(&staged, &target) {
            let _ = fs::remove_file(&staged);
            return Err(io_err("replace", &target, &e));
        }
    }
    Ok(())
}

fn unique_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!(
        "{}-{nanos:x}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// Why `tofu fmt -` gave no result. The caller keeps the unformatted text. No variant carries
/// output of the formatter, which may echo a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatError {
    /// No `tofu` binary was found.
    NotFound,
    /// The process could not be started or fed.
    Io(io::ErrorKind),
    /// It exited with a failure (the code, if it had one).
    Failed(Option<i32>),
    /// It ran past [`FORMAT_TIMEOUT`] and was killed.
    TimedOut,
    /// It wrote more than [`FORMAT_MAX_OUTPUT`] bytes.
    TooLarge,
    /// Its output was not UTF-8.
    NotUtf8,
    /// The caller cancelled the run and the process was killed.
    Cancelled,
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("the tofu binary was not found"),
            Self::Io(k) => write!(f, "could not run tofu fmt: {k}"),
            Self::Failed(Some(c)) => write!(f, "tofu fmt failed with exit code {c}"),
            Self::Failed(None) => f.write_str("tofu fmt was stopped by a signal"),
            Self::TimedOut => f.write_str("tofu fmt took longer than 5 seconds"),
            Self::TooLarge => f.write_str("tofu fmt wrote more than 10 MiB"),
            Self::NotUtf8 => f.write_str("tofu fmt wrote text that is not UTF-8"),
            Self::Cancelled => f.write_str("tofu fmt was cancelled"),
        }
    }
}

impl std::error::Error for FormatError {}

/// Finds `tofu` on `PATH`, then in the macOS fallbacks. Read-only.
#[must_use]
pub fn locate_tofu() -> Option<PathBuf> {
    let from_path = std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p)
            .map(|d| d.join("tofu"))
            .find(|c| c.is_file())
    });
    from_path.or_else(|| FALLBACKS.iter().map(PathBuf::from).find(|c| c.is_file()))
}

/// Formats each file with `tofu fmt -` over stdin: no shell, an empty temporary working
/// folder, a cleared environment with only `PATH` and `TMPDIR`, 5 s and 10 MiB per file.
/// `tofu_path` overrides [`locate_tofu`]. Empty files are returned as they are.
///
/// # Errors
/// Any [`FormatError`]; nothing is returned partially.
pub fn format(files: &[String; 5], tofu_path: Option<&Path>) -> Result<[String; 5], FormatError> {
    format_cancellable(files, tofu_path, &AtomicBool::new(false))
}

/// [`format`], stopping early with [`FormatError::Cancelled`] once `cancel` is set (checked
/// about every 5 ms; the running `tofu` is killed). Meant for a worker thread.
///
/// # Errors
/// Any [`FormatError`]; nothing is returned partially.
pub fn format_cancellable(
    files: &[String; 5],
    tofu_path: Option<&Path>,
    cancel: &AtomicBool,
) -> Result<[String; 5], FormatError> {
    let bin = match tofu_path {
        Some(p) => p.to_path_buf(),
        None => locate_tofu().ok_or(FormatError::NotFound)?,
    };
    if !bin.is_file() {
        return Err(FormatError::NotFound);
    }
    let cwd = std::env::temp_dir().join(format!("alpana-fmt-{}", unique_id()));
    fs::create_dir(&cwd).map_err(|e| FormatError::Io(e.kind()))?;
    let result = (|| {
        let mut out: [String; 5] = Default::default();
        for (slot, text) in out.iter_mut().zip(files) {
            *slot = if text.is_empty() {
                String::new()
            } else {
                format_one(&bin, &cwd, text, cancel)?
            };
        }
        Ok(out)
    })();
    let _ = fs::remove_dir_all(&cwd);
    result
}

fn format_one(
    bin: &Path,
    cwd: &Path,
    text: &str,
    cancel: &AtomicBool,
) -> Result<String, FormatError> {
    let mut child = Command::new(bin)
        .args(["fmt", "-"])
        .env_clear()
        .env("PATH", FORMAT_PATH)
        .env("TMPDIR", cwd)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| FormatError::Io(e.kind()))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or(FormatError::Io(io::ErrorKind::Other))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or(FormatError::Io(io::ErrorKind::Other))?;
    let bytes = text.as_bytes().to_vec();
    // Detached on purpose: a hung child must not hold the caller.
    std::thread::spawn(move || {
        let _ = stdin.write_all(&bytes);
    });
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let n = (&mut stdout)
            .take(FORMAT_MAX_OUTPUT as u64 + 1)
            .read_to_end(&mut buf);
        let _ = tx.send(n.map(|_| buf));
    });
    let deadline = Instant::now() + FORMAT_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if cancel.load(Ordering::Relaxed) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(FormatError::Cancelled);
            }
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(FormatError::TimedOut);
            }
            Ok(None) => {
                // A flood of output ends the read early; stop the child then.
                if let Ok(Ok(buf)) = rx.try_recv() {
                    if buf.len() > FORMAT_MAX_OUTPUT {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(FormatError::TooLarge);
                    }
                    // Output complete but the child lingers: keep waiting for exit.
                    let status = wait_until(&mut child, deadline, cancel)?;
                    return finish(status, buf);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => return Err(FormatError::Io(e.kind())),
        }
    };
    let remaining = deadline.saturating_duration_since(Instant::now());
    let buf = rx
        .recv_timeout(remaining.max(Duration::from_millis(50)))
        .map_err(|_| FormatError::TimedOut)?
        .map_err(|e| FormatError::Io(e.kind()))?;
    finish(status, buf)
}

fn wait_until(
    child: &mut std::process::Child,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<std::process::ExitStatus, FormatError> {
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return Ok(s),
            Ok(None) if cancel.load(Ordering::Relaxed) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(FormatError::Cancelled);
            }
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(FormatError::TimedOut);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => return Err(FormatError::Io(e.kind())),
        }
    }
}

fn finish(status: std::process::ExitStatus, buf: Vec<u8>) -> Result<String, FormatError> {
    // Size first: the reader stops at the cap, so a flood ends the child with SIGPIPE.
    if buf.len() > FORMAT_MAX_OUTPUT {
        return Err(FormatError::TooLarge);
    }
    if !status.success() {
        return Err(FormatError::Failed(status.code()));
    }
    String::from_utf8(buf).map_err(|_| FormatError::NotUtf8)
}

#[cfg(test)]
mod rollback_tests {
    use super::*;

    #[test]
    fn a_new_file_that_cannot_be_removed_is_reported() {
        let dir = std::env::temp_dir().join(format!("alp-rb-{}", unique_id()));
        fs::create_dir_all(dir.join("stuck/inner")).unwrap();
        let targets = vec![dir.join("stuck"), dir.join("fresh.tofu")];
        fs::write(&targets[1], "x").unwrap();
        let backups = vec![dir.join("b0"), dir.join("b1")];
        // `stuck` is a non-empty folder, so remove_file fails; `fresh.tofu` is removed cleanly.
        let left = roll_back(2, &[false, false], &backups, &targets);
        assert_eq!(left, vec![targets[0].clone()]);
        assert!(!targets[1].exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_backup_that_cannot_be_restored_is_reported_and_kept() {
        let dir = std::env::temp_dir().join(format!("alp-rb-{}", unique_id()));
        fs::create_dir_all(&dir).unwrap();
        let targets = vec![dir.join("a.tofu"), dir.join("b.tofu")];
        let backups = vec![dir.join("missing-backup"), dir.join("b.bak")];
        fs::write(&backups[1], "old").unwrap();
        let left = roll_back(2, &[true, true], &backups, &targets);
        assert_eq!(left, vec![backups[0].clone()]);
        assert_eq!(fs::read_to_string(&targets[1]).unwrap(), "old");
        fs::remove_dir_all(&dir).unwrap();
    }
}

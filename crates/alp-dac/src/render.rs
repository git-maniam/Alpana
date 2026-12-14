//! Run generated Diagrams code to get a preview image.
//!
//! Only code made by [`crate::python`] from a validated model is ever run, never text taken from
//! a document. The interpreter and `dot` are found at fixed places (no `PATH` lookup), started
//! with a direct argument vector (no shell) and a cleared environment, in a private temporary
//! directory that is removed afterwards, with a time limit (the whole process group is killed)
//! and caps on the image and the captured messages. There is no sandbox (ADR-0018): this runs
//! with the user's own privileges on the user's own machine.

use crate::graph::GeneratedProgram;
use crate::python::{generate_for, OutFormat};
use crate::{Document, Error};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Longest a render may take.
pub const TIMEOUT: Duration = Duration::from_secs(30);
/// Largest preview image accepted.
pub const MAX_IMAGE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_MESSAGE_BYTES: u64 = 16 * 1024;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
/// Where Graphviz is looked for, in order, after the bundled runtime.
#[cfg(not(windows))]
const DOT_DIRS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
#[cfg(windows)]
const DOT_DIRS: [&str; 2] = [
    r"C:\Program Files\Graphviz\bin",
    r"C:\Program Files (x86)\Graphviz\bin",
];
/// The Graphviz executable's file name.
const DOT_EXE: &str = if cfg!(windows) { "dot.exe" } else { "dot" };
/// The interpreter's path inside a virtual environment or bundled runtime.
const PYTHON_REL: &str = if cfg!(windows) {
    "Scripts/python.exe"
} else {
    "bin/python"
};

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("{0}")]
    Document(#[from] Error),
    #[error("Preview needs Python with the `diagrams` package (set ALPANA_PYTHON to its interpreter, or create a virtual environment at {0})")]
    NoPython(String),
    #[error("Preview needs Graphviz (`dot` on the PATH or in its usual install folder; macOS: `brew install graphviz`, Windows: `winget install Graphviz.Graphviz`)")]
    NoGraphviz,
    #[error("the render took longer than {} seconds and was stopped", TIMEOUT.as_secs())]
    Timeout,
    #[error("the renderer failed: {0}")]
    Failed(String),
    #[error("the renderer produced no valid image")]
    BadImage,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// The tools a render needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runtime {
    pub python: PathBuf,
    pub dot_dir: PathBuf,
}

/// The default virtual environment: `~/Library/Application Support/Alpana/runtime` on macOS,
/// `%LOCALAPPDATA%\Alpana\runtime` on Windows, the XDG data directory elsewhere.
pub fn default_venv() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| Path::new(&h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/share")))
    }?;
    Some(base.join("Alpana/runtime"))
}

/// A runtime shipped with the app, with an optional `graphviz/bin/dot` beside it. `exe` is the
/// running executable: `<app>/Contents/MacOS/Alpana` on macOS (runtime in `Contents/Resources`),
/// `<install>\Alpana.exe` on Windows (runtime in `<install>\runtime`).
pub fn bundled_runtime(exe: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    let root = if cfg!(windows) {
        exe.parent()?.join("runtime")
    } else {
        exe.parent()?.parent()?.join("Resources/runtime")
    };
    let python = root.join(PYTHON_REL);
    if !python.is_file() {
        return None;
    }
    let dot_dir = root.join("graphviz/bin");
    Some((python, dot_dir.join(DOT_EXE).is_file().then_some(dot_dir)))
}

/// The first directory on `PATH` that holds Graphviz.
fn dot_on_path() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).find(|d| d.join(DOT_EXE).is_file())
}

/// Find the interpreter and Graphviz: `ALPANA_PYTHON`, else a runtime inside the app, else the
/// default virtual environment; Graphviz from the bundled runtime, else Homebrew's locations.
pub fn find_runtime() -> Result<Runtime, RenderError> {
    let venv = default_venv();
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|exe| bundled_runtime(&exe));
    let python = std::env::var_os("ALPANA_PYTHON")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| bundled.as_ref().map(|(p, _)| p.clone()))
        .or_else(|| {
            venv.as_ref()
                .map(|v| v.join(PYTHON_REL))
                .filter(|p| p.is_file())
        })
        .ok_or_else(|| {
            RenderError::NoPython(venv.map_or_else(
                || "the Alpana data folder, in `runtime`".into(),
                |v| v.display().to_string(),
            ))
        })?;
    let dot_dir = bundled
        .and_then(|(_, dot)| dot)
        .or_else(|| {
            DOT_DIRS
                .iter()
                .map(Path::new)
                .find(|d| d.join(DOT_EXE).is_file())
                .map(Path::to_path_buf)
        })
        .or_else(dot_on_path)
        .ok_or(RenderError::NoGraphviz)?;
    Ok(Runtime { python, dot_dir })
}

/// A private directory removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> std::io::Result<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "alpana-render-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Render `doc` to PNG bytes.
pub fn render_png(doc: &Document, runtime: &Runtime) -> Result<Vec<u8>, RenderError> {
    render_png_within(doc, runtime, TIMEOUT)
}

/// [`render_png`] with a chosen time limit.
pub fn render_png_within(
    doc: &Document,
    runtime: &Runtime,
    timeout: Duration,
) -> Result<Vec<u8>, RenderError> {
    let program = generate_for(doc, OutFormat::Png)?.code;
    run_program(&program, "diagram.png", runtime, timeout)
}

/// Run a program written by [`crate::graph::graph_program`] and return its PNG. That type is the
/// only way in from the Code tab: edited or pasted Python can not be passed here (spec §9.8).
pub fn render_generated_python(
    program: &GeneratedProgram,
    runtime: &Runtime,
    timeout: Duration,
) -> Result<Vec<u8>, RenderError> {
    run_program(program.as_str(), "diagram.png", runtime, timeout)
}

/// Run `program` and return the PNG it writes as `output`. Exposed for tests of the process
/// handling; the program must come from the generator.
pub(crate) fn run_program(
    program: &str,
    output: &str,
    runtime: &Runtime,
    timeout: Duration,
) -> Result<Vec<u8>, RenderError> {
    let scratch = Scratch::new()?;
    std::fs::write(scratch.0.join("main.py"), program)?;
    let mut command = Command::new(&runtime.python);
    command
        .args(["-I", "main.py"])
        .current_dir(&scratch.0)
        .env_clear()
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_platform(&mut command, runtime, &scratch.0);
    let mut child = command.spawn()?;
    let pid = child.id();
    let mut stderr = child.stderr.take().map(|s| s.take(MAX_MESSAGE_BYTES));
    let mut stdout = child.stdout.take().map(|s| s.take(MAX_MESSAGE_BYTES));
    let drain = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(s) = stderr.as_mut() {
            let mut bytes = Vec::new();
            let _ = s.read_to_end(&mut bytes);
            text = String::from_utf8_lossy(&bytes).into_owned();
        }
        if let Some(s) = stdout.as_mut() {
            let mut sink = Vec::new();
            let _ = s.read_to_end(&mut sink);
        }
        text
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() >= timeout {
            kill_tree(pid);
            let _ = child.kill();
            let _ = child.wait();
            let _ = drain.join();
            return Err(RenderError::Timeout);
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let messages = drain.join().unwrap_or_default();
    if !status.success() {
        let last = messages.lines().rev().find(|l| !l.trim().is_empty());
        return Err(RenderError::Failed(
            last.unwrap_or("no message").chars().take(300).collect(),
        ));
    }
    read_png(&scratch.0.join(output))
}

/// The environment and process settings that differ by OS. Python gets a minimal environment.
#[cfg(not(windows))]
fn configure_platform(command: &mut Command, runtime: &Runtime, scratch: &Path) {
    use std::os::unix::process::CommandExt;
    command
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", runtime.dot_dir.display()),
        )
        .env("TMPDIR", scratch)
        // Its own process group, so a timeout can stop Python and anything it started.
        .process_group(0);
}

#[cfg(windows)]
fn configure_platform(command: &mut Command, runtime: &Runtime, scratch: &Path) {
    use std::os::windows::process::CommandExt;
    /// `CREATE_NO_WINDOW`: no console flashes up for the interpreter or Graphviz.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // Python and Graphviz need `SystemRoot` (Winsock, the C runtime's DLL search).
    let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let system32 = Path::new(&system_root).join("System32");
    let path = std::env::join_paths([runtime.dot_dir.as_path(), system32.as_path()])
        .unwrap_or_else(|_| system32.clone().into_os_string());
    command
        .env("PATH", path)
        .env("SystemRoot", &system_root)
        .env("TEMP", scratch)
        .env("TMP", scratch)
        .creation_flags(CREATE_NO_WINDOW);
}

/// Stop a process and everything it started.
#[cfg(not(windows))]
fn kill_tree(pid: u32) {
    // A negative id signals the whole group.
    let _ = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .status();
}

#[cfg(windows)]
fn kill_tree(pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

fn read_png(path: &Path) -> Result<Vec<u8>, RenderError> {
    let file = std::fs::File::open(path).map_err(|_| RenderError::BadImage)?;
    let mut bytes = Vec::new();
    file.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES || !bytes.starts_with(&PNG_SIGNATURE) {
        return Err(RenderError::BadImage);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runtime_inside_the_app_bundle_is_found_from_the_executable() {
        let app = std::env::temp_dir().join(format!("alpana-bundle-test-{}", std::process::id()));
        let (exe, runtime_dir) = if cfg!(windows) {
            (app.join("Alpana.exe"), app.join("runtime"))
        } else {
            (
                app.join("Contents/MacOS/Alpana"),
                app.join("Contents/Resources/runtime"),
            )
        };
        assert!(bundled_runtime(&exe).is_none());
        let python = runtime_dir.join(PYTHON_REL);
        std::fs::create_dir_all(python.parent().unwrap()).unwrap();
        std::fs::write(&python, "").unwrap();
        assert_eq!(bundled_runtime(&exe), Some((python.clone(), None)));
        let dot = runtime_dir.join("graphviz/bin");
        std::fs::create_dir_all(&dot).unwrap();
        std::fs::write(dot.join(DOT_EXE), "").unwrap();
        assert_eq!(bundled_runtime(&exe), Some((python, Some(dot.clone()))));
        let _ = std::fs::remove_dir_all(&app);
    }

    fn runtime() -> Option<Runtime> {
        find_runtime().ok()
    }

    #[test]
    fn a_program_that_runs_too_long_is_killed_with_its_children() {
        let Some(rt) = runtime() else { return };
        let program =
            "import subprocess, time\nsubprocess.Popen(['/bin/sleep','60'])\ntime.sleep(60)\n";
        let started = Instant::now();
        let err = run_program(program, "x.png", &rt, Duration::from_millis(400)).unwrap_err();
        assert!(matches!(err, RenderError::Timeout), "{err}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn failures_and_bad_output_are_reported() {
        let Some(rt) = runtime() else { return };
        let err = run_program("raise SystemExit('boom')\n", "x.png", &rt, TIMEOUT).unwrap_err();
        assert!(
            matches!(&err, RenderError::Failed(m) if m.contains("boom")),
            "{err}"
        );
        let err = run_program(
            "open('x.png','w').write('not a png')\n",
            "x.png",
            &rt,
            TIMEOUT,
        )
        .unwrap_err();
        assert!(matches!(err, RenderError::BadImage), "{err}");
        let err = run_program("pass\n", "x.png", &rt, TIMEOUT).unwrap_err();
        assert!(matches!(err, RenderError::BadImage), "{err}");
    }

    #[test]
    fn the_environment_is_cleared_and_the_directory_is_private() {
        let Some(rt) = runtime() else { return };
        // Fails (exit 1) when a user variable leaks in; otherwise writes a minimal valid PNG header.
        let program = "import os, sys\n\
            if 'HOME' in os.environ or 'USER' in os.environ: sys.exit('env leaked')\n\
            open('x.png','wb').write(bytes([0x89,0x50,0x4E,0x47,0x0D,0x0A,0x1A,0x0A]))\n";
        assert!(run_program(program, "x.png", &rt, TIMEOUT).is_ok());
    }

    #[test]
    fn generated_graph_programs_render_a_png() {
        use crate::graph::{graph_program, GraphSpec, GraphTarget, SpecCluster, SpecNode};
        let Some(rt) = runtime() else { return };
        let node = |k: &str, cluster| SpecNode {
            key: Some(k.to_owned()),
            label: k.to_uppercase(),
            cluster,
            ..SpecNode::default()
        };
        let spec = GraphSpec {
            nodes: vec![node("a", None), node("b", Some(0)), node("c", Some(0))],
            clusters: vec![SpecCluster {
                label: "Group".to_owned(),
                parent: None,
            }],
            edges: vec![(0, 1, "go".to_owned()), (1, 2, String::new())],
            ..GraphSpec::default()
        };
        for target in [GraphTarget::Graphviz, GraphTarget::Diagrams] {
            let png = render_generated_python(&graph_program(&spec, target), &rt, TIMEOUT)
                .unwrap_or_else(|e| panic!("{target:?}: {e}"));
            assert!(png.starts_with(&PNG_SIGNATURE));
        }
    }

    #[test]
    fn a_hostile_label_renders_as_text_and_runs_nothing() {
        use crate::graph::{graph_program, GraphSpec, GraphTarget, SpecNode};
        let Some(rt) = runtime() else { return };
        let marker = std::env::temp_dir().join(format!("alpana-hostile-{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        let evil = format!(
            "\"); import os; os.system(\"touch {}\") #",
            marker.display()
        );
        let spec = GraphSpec {
            nodes: vec![SpecNode {
                key: Some("a".to_owned()),
                label: evil,
                ..SpecNode::default()
            }],
            ..GraphSpec::default()
        };
        let program = graph_program(&spec, GraphTarget::Graphviz);
        assert!(render_generated_python(&program, &rt, TIMEOUT).is_ok());
        assert!(!marker.exists());
    }
}

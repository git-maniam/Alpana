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
/// Where Graphviz is looked for, in order.
const DOT_DIRS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("{0}")]
    Document(#[from] Error),
    #[error("Preview needs Python with the `diagrams` package (set ALPANA_PYTHON to its interpreter, or create a virtual environment at {0})")]
    NoPython(String),
    #[error("Preview needs Graphviz (`dot` in /opt/homebrew/bin or /usr/local/bin; `brew install graphviz`)")]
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

/// The default virtual environment, `~/Library/Application Support/Alpana/runtime`.
pub fn default_venv() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(Path::new(&home).join("Library/Application Support/Alpana/runtime"))
}

/// A runtime shipped inside the app bundle: `<app>/Contents/Resources/runtime/bin/python`, with an
/// optional `graphviz/bin/dot` beside it. `exe` is the running executable
/// (`<app>/Contents/MacOS/Alpana`).
pub fn bundled_runtime(exe: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    let root = exe.parent()?.parent()?.join("Resources/runtime");
    let python = root.join("bin/python");
    if !python.is_file() {
        return None;
    }
    let dot_dir = root.join("graphviz/bin");
    Some((python, dot_dir.join("dot").is_file().then_some(dot_dir)))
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
                .map(|v| v.join("bin/python"))
                .filter(|p| p.is_file())
        })
        .ok_or_else(|| {
            RenderError::NoPython(venv.map_or_else(
                || "~/Library/Application Support/Alpana/runtime".into(),
                |v| v.display().to_string(),
            ))
        })?;
    let dot_dir = bundled
        .and_then(|(_, dot)| dot)
        .or_else(|| {
            DOT_DIRS
                .iter()
                .map(Path::new)
                .find(|d| d.join("dot").is_file())
                .map(Path::to_path_buf)
        })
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
    use std::os::unix::process::CommandExt;
    let scratch = Scratch::new()?;
    std::fs::write(scratch.0.join("main.py"), program)?;
    let path = format!("{}:/usr/bin:/bin", runtime.dot_dir.display());
    let mut child = Command::new(&runtime.python)
        .args(["-I", "main.py"])
        .current_dir(&scratch.0)
        .env_clear()
        .env("PATH", path)
        .env("TMPDIR", &scratch.0)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Its own process group, so a timeout can stop Python and anything it started.
        .process_group(0)
        .spawn()?;
    let pid = child.id();
    // Both pipes are read to the end on their own threads (a full pipe would block the child);
    // only the first MAX_MESSAGE_BYTES of stderr are kept and stdout is discarded.
    let err_thread = child
        .stderr
        .take()
        .map(|s| std::thread::spawn(move || drain_keeping(s, MAX_MESSAGE_BYTES as usize)));
    let out_thread = child
        .stdout
        .take()
        .map(|s| std::thread::spawn(move || drain_keeping(s, 0)));
    let join_all = move || {
        let _ = out_thread.map(|t| t.join());
        err_thread
            .and_then(|t| t.join().ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    };
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() >= timeout {
            // A negative id signals the whole group.
            let _ = Command::new("/bin/kill")
                .args(["-KILL", "--", &format!("-{pid}")])
                .status();
            let _ = child.kill();
            let _ = child.wait();
            let _ = join_all();
            return Err(RenderError::Timeout);
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let messages = join_all();
    if !status.success() {
        let last = messages.lines().rev().find(|l| !l.trim().is_empty());
        return Err(RenderError::Failed(
            last.unwrap_or("no message").chars().take(300).collect(),
        ));
    }
    read_png(&scratch.0.join(output))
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
        let exe = app.join("Contents/MacOS/Alpana");
        assert!(bundled_runtime(&exe).is_none());
        let bin = app.join("Contents/Resources/runtime/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("python"), "").unwrap();
        assert_eq!(bundled_runtime(&exe), Some((bin.join("python"), None)));
        let dot = app.join("Contents/Resources/runtime/graphviz/bin");
        std::fs::create_dir_all(&dot).unwrap();
        std::fs::write(dot.join("dot"), "").unwrap();
        assert_eq!(
            bundled_runtime(&exe),
            Some((bin.join("python"), Some(dot.clone())))
        );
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

/// Read `stream` to its end, keeping at most the first `keep` bytes.
fn drain_keeping(mut stream: impl Read, keep: usize) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut buf = [0u8; 8192];
    while let Ok(n) = stream.read(&mut buf) {
        if n == 0 {
            break;
        }
        let room = keep.saturating_sub(kept.len());
        kept.extend_from_slice(&buf[..n.min(room)]);
    }
    kept
}

#[cfg(test)]
mod drain_tests {
    use super::drain_keeping;

    #[test]
    fn drains_everything_but_keeps_only_the_cap() {
        let data = vec![b'x'; 200_000];
        assert_eq!(drain_keeping(&data[..], 16).len(), 16);
        assert!(drain_keeping(&data[..], 0).is_empty());
        assert_eq!(drain_keeping(&b"abc"[..], 16), b"abc");
    }
}

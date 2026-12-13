use alp_dac::persistence::{open, save_new, PersistenceError};
use alp_dac::{Document, Graph, OpenDocument, ENGINE, MAGIC, MAX_BYTES, SCHEMA_VERSION};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "alp-dac-persistence-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn entries(&self) -> usize {
        fs::read_dir(&self.0).unwrap().count()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn document() -> Document {
    Document {
        magic: MAGIC.into(),
        schema_version: SCHEMA_VERSION,
        engine: ENGINE.into(),
        generator_version: "1".into(),
        catalog_version: "1".into(),
        graph: Graph {
            id: "graph".into(),
            revision: 0,
            layout_revision: 0,
            nodes: vec![],
            edges: vec![],
            clusters: vec![],
        },
    }
}

#[test]
fn save_new_open_edit_save_and_reopen() {
    let dir = Scratch::new();
    let path = dir.path("drawing.alpdiag");
    let mut doc = document();
    let mut file = save_new(&path, &doc).unwrap();
    assert_eq!(
        open(&path).unwrap().document(),
        &OpenDocument::Editable(doc.clone())
    );
    doc.graph.revision = 1;
    file.save(&doc).unwrap();
    assert_eq!(
        open(&path).unwrap().document(),
        &OpenDocument::Editable(doc)
    );
    assert_eq!(dir.entries(), 1);
}

#[test]
fn long_valid_filename_can_be_created_and_updated() {
    let dir = Scratch::new();
    let path = dir.path(&format!("{}.alpdiag", "x".repeat(240)));
    let mut doc = document();
    let mut stored = save_new(&path, &doc).unwrap();
    doc.graph.revision = 1;
    stored.save(&doc).unwrap();
    assert_eq!(
        open(&path).unwrap().document(),
        &OpenDocument::Editable(doc)
    );
    assert_eq!(dir.entries(), 1);
}

#[test]
fn external_edit_or_deletion_blocks_save_and_preserves_newer_content() {
    let dir = Scratch::new();
    let path = dir.path("drawing.alpdiag");
    let mut doc = document();
    let mut file = save_new(&path, &doc).unwrap();
    fs::write(&path, b"external change").unwrap();
    doc.graph.revision = 1;
    assert!(matches!(file.save(&doc), Err(PersistenceError::Conflict)));
    assert_eq!(fs::read(&path).unwrap(), b"external change");
    assert_eq!(dir.entries(), 1);
    fs::remove_file(&path).unwrap();
    assert!(matches!(file.save(&doc), Err(PersistenceError::Conflict)));
    assert!(!path.exists());
    assert_eq!(dir.entries(), 0);
}

#[test]
fn failed_conflict_save_keeps_session_usable_after_original_is_restored() {
    let dir = Scratch::new();
    let path = dir.path("drawing.alpdiag");
    let mut doc = document();
    let mut file = save_new(&path, &doc).unwrap();
    let original = fs::read(&path).unwrap();

    fs::File::create(&path)
        .unwrap()
        .set_len(MAX_BYTES as u64 + 1)
        .unwrap();
    doc.graph.revision = 1;
    assert!(matches!(file.save(&doc), Err(PersistenceError::Conflict)));
    assert_eq!(fs::metadata(&path).unwrap().len(), MAX_BYTES as u64 + 1);
    assert_eq!(dir.entries(), 1);
    assert_eq!(file.document(), &OpenDocument::Editable(document()));

    fs::write(&path, original).unwrap();
    file.save(&doc).unwrap();
    assert_eq!(
        open(&path).unwrap().document(),
        &OpenDocument::Editable(doc)
    );
    assert_eq!(dir.entries(), 1);
}

#[test]
fn replacing_open_file_with_directory_fails_without_leaving_temporary_file() {
    let dir = Scratch::new();
    let path = dir.path("drawing.alpdiag");
    let backup = dir.path("original.alpdiag");
    let mut file = save_new(&path, &document()).unwrap();
    let original = fs::read(&path).unwrap();
    fs::rename(&path, &backup).unwrap();
    fs::create_dir(&path).unwrap();

    assert!(matches!(
        file.save(&document()),
        Err(PersistenceError::UnsupportedFile)
    ));
    assert!(path.is_dir());
    assert_eq!(fs::read(backup).unwrap(), original);
    assert_eq!(dir.entries(), 2);
}

#[test]
fn saving_new_does_not_overwrite_existing_file() {
    let dir = Scratch::new();
    let path = dir.path("drawing.alpdiag");
    fs::write(&path, b"existing").unwrap();
    assert!(
        matches!(save_new(&path, &document()), Err(PersistenceError::Io(ref e)) if e.kind() == std::io::ErrorKind::AlreadyExists)
    );
    assert_eq!(fs::read(&path).unwrap(), b"existing");
    assert_eq!(dir.entries(), 1);
}

#[test]
fn unknown_future_document_stays_exact_and_read_only() {
    let dir = Scratch::new();
    let path = dir.path("future.alpdiag");
    let bytes = br#"{ "magic":"alpana.managed-diagram", "schema_version":2, "engine":"diagrams_python_managed", "future":true }"#;
    fs::write(&path, bytes).unwrap();
    let mut file = open(&path).unwrap();
    assert!(
        matches!(file.document(), OpenDocument::ReadOnlyFuture { original, .. } if original == bytes)
    );
    assert!(matches!(
        file.save(&document()),
        Err(PersistenceError::ReadOnly)
    ));
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(dir.entries(), 1);
}

#[test]
fn corrupt_and_oversized_files_are_rejected_without_modification() {
    let dir = Scratch::new();
    let path = dir.path("bad.alpdiag");
    fs::write(&path, b"broken").unwrap();
    assert!(matches!(open(&path), Err(PersistenceError::Codec(_))));
    assert_eq!(fs::read(&path).unwrap(), b"broken");
    fs::File::create(&path)
        .unwrap()
        .set_len(MAX_BYTES as u64 + 1)
        .unwrap();
    assert!(matches!(open(&path), Err(PersistenceError::TooLarge)));
    assert_eq!(fs::metadata(&path).unwrap().len(), MAX_BYTES as u64 + 1);
}

#[cfg(unix)]
#[test]
fn named_pipe_is_rejected_without_waiting_for_a_writer() {
    let dir = Scratch::new();
    let path = dir.path("pipe.alpdiag");
    assert!(std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .unwrap()
        .success());
    assert!(matches!(
        open(&path),
        Err(PersistenceError::UnsupportedFile)
    ));
}

#[test]
fn invalid_document_cannot_replace_a_valid_existing_file() {
    let dir = Scratch::new();
    let path = dir.path("drawing.alpdiag");
    let mut file = save_new(&path, &document()).unwrap();
    let before = fs::read(&path).unwrap();
    let mut invalid = document();
    invalid.magic = "invalid".into();
    assert!(matches!(
        file.save(&invalid),
        Err(PersistenceError::Codec(_))
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(dir.entries(), 1);
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_opened_or_overwritten() {
    use std::os::unix::fs::symlink;
    let dir = Scratch::new();
    let target = dir.path("target");
    let link = dir.path("link.alpdiag");
    fs::write(&target, b"keep").unwrap();
    symlink(Path::new("target"), &link).unwrap();
    assert!(matches!(
        open(&link),
        Err(PersistenceError::UnsupportedFile)
    ));
    assert!(save_new(&link, &document()).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"keep");
    assert_eq!(dir.entries(), 2);
}

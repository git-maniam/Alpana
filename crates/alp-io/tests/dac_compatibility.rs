use alp_io::{load, save_atomic, IoError, LineEnding, TextFile};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock is after Unix epoch")
            .as_nanos();
        // A counter keeps parallel tests apart: macOS clocks tick in microseconds.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("alp-io-dac-{}-{nonce}-{n}", std::process::id()));
        fs::create_dir(&path).expect("create unique scratch directory");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn existing_mermaid_text_round_trips_bom_and_uniform_line_endings() {
    let fixtures: &[&[u8]] = &[
        b"flowchart TD\n  A[Start] --> B[End]\n",
        b"\xEF\xBB\xBFflowchart TD\r\n  A[Start] --> B[End]\r\n",
        b"sequenceDiagram\r\n  Alice->>Bob: Hello\r\n",
        b"\xEF\xBB\xBF%%{init: { 'theme': 'dark' }}%%\nflowchart LR\nA-->B",
    ];

    for original in fixtures {
        let decoded = TextFile::decode(original).expect("valid Mermaid UTF-8");
        assert_eq!(decoded.encode(), *original);
    }
}

#[test]
fn decode_normalizes_crlf_for_editing_and_retains_bom_and_ending_metadata() {
    let decoded =
        TextFile::decode(b"\xEF\xBB\xBFflowchart TD\r\nA-->B\r\n").expect("valid Mermaid source");

    assert_eq!(decoded.text, "flowchart TD\nA-->B\n");
    assert!(decoded.bom);
    assert_eq!(decoded.line_ending, LineEnding::Crlf);
    assert_eq!(decoded.encode(), b"\xEF\xBB\xBFflowchart TD\r\nA-->B\r\n");
}

#[test]
fn utf8_size_limit_accepts_exact_limit_and_rejects_one_byte_over() {
    const MAX: usize = 10 * 1024 * 1024;
    let at_limit = vec![b'a'; MAX];
    assert_eq!(TextFile::decode(&at_limit).unwrap().text.len(), MAX);

    let over_limit = vec![b'a'; MAX + 1];
    assert!(matches!(
        TextFile::decode(&over_limit),
        Err(IoError::TooLarge)
    ));
}

#[test]
fn load_rejects_files_larger_than_the_text_limit() {
    let dir = ScratchDir::new();
    let path = dir.path().join("oversized.mmd");
    let file = fs::File::create(&path).unwrap();
    file.set_len(10 * 1024 * 1024 + 1).unwrap();

    assert!(matches!(load(&path), Err(IoError::TooLarge)));
}

#[test]
fn decode_rejects_binary_invalid_utf8_and_utf16_or_utf32_boms() {
    for bytes in [
        b"a\0b".as_slice(),
        &[0xff, 0xfe, 0x41, 0x00][..],
        &[0xfe, 0xff, 0x00, 0x41][..],
        &[0x00, 0x00, 0xfe, 0xff][..],
    ] {
        assert!(matches!(
            TextFile::decode(bytes),
            Err(IoError::NotText | IoError::UnsupportedEncoding)
        ));
    }
    assert!(matches!(
        TextFile::decode(&[0xf0, 0x28, 0x8c, 0x28]),
        Err(IoError::NotText)
    ));
}

#[test]
fn load_reports_missing_files_as_io_errors() {
    let dir = ScratchDir::new();
    assert!(matches!(
        load(&dir.path().join("missing.mmd")),
        Err(IoError::Io(_))
    ));
}

#[test]
fn atomic_save_preserves_mermaid_bytes_and_replaces_existing_file() {
    let dir = ScratchDir::new();
    let path = dir.path().join("diagram.mmd");
    fs::write(&path, b"old source").unwrap();
    let original = b"\xEF\xBB\xBFflowchart TD\r\nA[Start] --> B[Done]\r\n";
    let file = TextFile::decode(original).unwrap();

    save_atomic(&path, &file).unwrap();

    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(load(&path).unwrap(), file);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn failed_atomic_save_keeps_existing_directory_and_cleans_temporary_file() {
    let dir = ScratchDir::new();
    let target = dir.path().join("diagram.mmd");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("keep.txt"), b"preserve").unwrap();
    let file = TextFile {
        text: "flowchart TD\nA-->B\n".into(),
        ..TextFile::default()
    };

    assert!(matches!(save_atomic(&target, &file), Err(IoError::Io(_))));

    assert_eq!(fs::read(target.join("keep.txt")).unwrap(), b"preserve");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

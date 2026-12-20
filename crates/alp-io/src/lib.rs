//! File I/O: text loading that remembers BOM and line endings, and atomic saves.

pub mod layout_block;
pub mod markdown;

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

const MAX_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineEnding {
    #[default]
    Lf,
    Crlf,
}

/// Text as loaded from disk, normalised to LF in `text`, with the original format remembered.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextFile {
    pub text: String,
    pub bom: bool,
    pub line_ending: LineEnding,
}

#[derive(Debug, thiserror::Error)]
pub enum IoError {
    #[error("file is larger than the 10 MB limit")]
    TooLarge,
    #[error("file is binary or not valid UTF-8")]
    NotText,
    #[error("file uses UTF-16 or UTF-32; save it as UTF-8 before opening")]
    UnsupportedEncoding,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl TextFile {
    pub fn decode(bytes: &[u8]) -> Result<Self, IoError> {
        if bytes.len() as u64 > MAX_BYTES {
            return Err(IoError::TooLarge);
        }
        if bytes.starts_with(b"\xff\xfe")
            || bytes.starts_with(b"\xfe\xff")
            || bytes.starts_with(b"\x00\x00\xfe\xff")
        {
            return Err(IoError::UnsupportedEncoding);
        }
        let (bom, body) = match bytes.strip_prefix(b"\xEF\xBB\xBF") {
            Some(rest) => (true, rest),
            None => (false, bytes),
        };
        if body.contains(&0) {
            return Err(IoError::NotText);
        }
        let s = std::str::from_utf8(body).map_err(|_| IoError::NotText)?;
        let crlf = s.matches("\r\n").count();
        let lf = s.matches('\n').count() - crlf;
        let line_ending = if crlf > lf {
            LineEnding::Crlf
        } else {
            LineEnding::Lf
        };
        let text = if crlf > 0 {
            s.replace("\r\n", "\n")
        } else {
            s.to_owned()
        };
        Ok(Self {
            text,
            bom,
            line_ending,
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.text.len() + 3);
        if self.bom {
            out.extend_from_slice(b"\xEF\xBB\xBF");
        }
        match self.line_ending {
            LineEnding::Lf => out.extend_from_slice(self.text.as_bytes()),
            LineEnding::Crlf => out.extend_from_slice(self.text.replace('\n', "\r\n").as_bytes()),
        }
        out
    }
}

pub fn load(path: &Path) -> Result<TextFile, IoError> {
    // Read at most one byte over the cap from one handle, so a file that grows after a size
    // check cannot slip past the limit.
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(IoError::TooLarge);
    }
    TextFile::decode(&bytes)
}

/// Write via temp file in the same directory, fsync, then rename over the target.
pub fn save_atomic(path: &Path, file: &TextFile) -> Result<(), IoError> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = dir.join(format!(
        ".{name}.alpana-tmp-{}-{nanos}-{n}",
        std::process::id()
    ));
    let result = (|| {
        // create_new: never write through a file or symlink already at the temp path.
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(&file.encode())?;
        f.sync_all()?;
        if let Ok(meta) = fs::metadata(path) {
            let _ = fs::set_permissions(&tmp, meta.permissions());
        }
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(result?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_preserves_bom_and_crlf() {
        for bytes in [
            &b"a\r\nb\r\n"[..],
            b"\xEF\xBB\xBFa\nb\n",
            b"\xEF\xBB\xBFa\r\nb",
            b"plain",
            b"",
        ] {
            let t = TextFile::decode(bytes).unwrap();
            assert_eq!(t.encode(), bytes);
        }
    }

    #[test]
    fn normalises_to_lf() {
        let t = TextFile::decode(b"a\r\nb\r\n").unwrap();
        assert_eq!(t.text, "a\nb\n");
        assert_eq!(t.line_ending, LineEnding::Crlf);
    }

    #[test]
    fn rejects_binary() {
        assert!(matches!(TextFile::decode(b"ab\0cd"), Err(IoError::NotText)));
        assert!(matches!(
            TextFile::decode(&[0xff, 0xfe, 0x41]),
            Err(IoError::UnsupportedEncoding)
        ));
        assert!(matches!(
            TextFile::decode(b"\xfe\xff\x00a"),
            Err(IoError::UnsupportedEncoding)
        ));
        assert!(matches!(
            TextFile::decode(b"\x00\x00\xfe\xff"),
            Err(IoError::UnsupportedEncoding)
        ));
    }

    #[test]
    fn rejects_huge() {
        let big = vec![b'a'; (MAX_BYTES + 1) as usize];
        assert!(matches!(TextFile::decode(&big), Err(IoError::TooLarge)));
    }

    #[test]
    fn atomic_save_replaces_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("alp-io-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("x.mmd");
        fs::write(&p, "old").unwrap();
        let f = TextFile {
            text: "new\n".into(),
            bom: true,
            line_ending: LineEnding::Crlf,
        };
        save_atomic(&p, &f).unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"\xEF\xBB\xBFnew\r\n");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(load(&p).unwrap(), f);
        fs::remove_dir_all(&dir).unwrap();
    }
}

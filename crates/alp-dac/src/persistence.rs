//! Bounded file loading and atomic, conflict-aware managed document saves.
//!
//! A content check immediately before rename detects ordinary external edits, but the check and
//! rename are not atomic together: concurrent writers can still race. Symlinks are rejected when
//! observed; path replacement can also race these checks. This is not a secure directory API.

use crate::{decode, encode, Document, Error as CodecError, OpenDocument, MAX_BYTES};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, thiserror::Error)]
pub enum PersistenceError {
    #[error(transparent)]
    Codec(#[from] CodecError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("file is larger than the managed document limit")]
    TooLarge,
    #[error("the file changed on disk; save as a new file")]
    Conflict,
    #[error("future-version documents are read-only")]
    ReadOnly,
    #[error("symbolic links and non-regular files are not supported")]
    UnsupportedFile,
}

/// An opened file plus the digest needed to detect subsequent external modification.
#[derive(Debug)]
pub struct StoredDocument {
    path: PathBuf,
    opened: OpenDocument,
    digest: [u8; 32],
}

impl StoredDocument {
    pub fn document(&self) -> &OpenDocument {
        &self.opened
    }

    /// Save an editable document to its original path. A changed or removed file is a conflict.
    /// No atomic compare-and-swap is available here; a concurrent writer can race the final check.
    pub fn save(&mut self, document: &Document) -> Result<(), PersistenceError> {
        if matches!(self.opened, OpenDocument::ReadOnlyFuture { .. }) {
            return Err(PersistenceError::ReadOnly);
        }
        let bytes = encode(document)?;
        let path = &self.path;
        let (temporary, mut file) = create_temporary(path)?;
        let result = (|| {
            file.write_all(&bytes)?;
            file.sync_all()?;
            let existing = match read_bounded(path) {
                Ok(bytes) => bytes,
                Err(PersistenceError::Io(err)) if err.kind() == io::ErrorKind::NotFound => {
                    return Err(PersistenceError::Conflict)
                }
                Err(PersistenceError::TooLarge) => return Err(PersistenceError::Conflict),
                Err(error) => return Err(error),
            };
            if digest(&existing) != self.digest {
                return Err(PersistenceError::Conflict);
            }
            let permissions = fs::metadata(path)?.permissions();
            file.set_permissions(permissions)?;
            file.sync_all()?;
            fs::rename(&temporary, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result?;
        self.digest = digest(&bytes);
        self.opened = OpenDocument::Editable(document.clone());
        Ok(())
    }
}

/// Open a bounded document without changing it. Future versions retain exact bytes read-only.
pub fn open(path: &Path) -> Result<StoredDocument, PersistenceError> {
    let bytes = read_bounded(path)?;
    let opened = decode(&bytes)?;
    Ok(StoredDocument {
        path: path.to_owned(),
        opened,
        digest: digest(&bytes),
    })
}

/// Save to a new path only. An existing path is never overwritten, including a concurrent create.
pub fn save_new(path: &Path, document: &Document) -> Result<StoredDocument, PersistenceError> {
    let bytes = encode(document)?;
    let (temporary, mut file) = create_temporary(path)?;
    let result = (|| {
        file.write_all(&bytes)?;
        file.sync_all()?;
        // Atomic creation on the same filesystem, without replacing an existing destination.
        fs::hard_link(&temporary, path)?;
        Ok::<_, io::Error>(())
    })();
    let _ = fs::remove_file(&temporary);
    result?;
    Ok(StoredDocument {
        path: path.to_owned(),
        opened: OpenDocument::Editable(document.clone()),
        digest: digest(&bytes),
    })
}

fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn read_bounded(path: &Path) -> Result<Vec<u8>, PersistenceError> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.file_type().is_file() {
        return Err(PersistenceError::UnsupportedFile);
    }
    if meta.len() > MAX_BYTES as u64 {
        return Err(PersistenceError::TooLarge);
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES {
        return Err(PersistenceError::TooLarge);
    }
    Ok(bytes)
}

fn create_temporary(path: &Path) -> Result<(PathBuf, File), io::Error> {
    let directory = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    path.file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing filename"))?;
    for _ in 0..32 {
        let serial = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temporary_name = format!(".alpana-dac-{}-{serial}", std::process::id());
        let temporary = directory.join(temporary_name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&temporary) {
            Ok(file) => return Ok((temporary, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "temporary file collision",
    ))
}

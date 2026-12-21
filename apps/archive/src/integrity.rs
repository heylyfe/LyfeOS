//! Streaming SHA-256 integrity checking.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::ArchiveError;

/// Computes the lowercase hex SHA-256 of a file, streaming in 64 KiB chunks
/// so arbitrarily large archives never fit in memory.
pub fn sha256_file(path: &Path) -> Result<String, ArchiveError> {
    sha256_file_with_progress(path, |_, _| Ok(()))
}

pub(crate) fn sha256_file_with_progress(
    path: &Path,
    mut progress: impl FnMut(u64, u64) -> Result<(), ArchiveError>,
) -> Result<String, ArchiveError> {
    let mut file = File::open(path)?;
    let total = file.metadata()?.len();
    let mut completed = 0u64;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    progress(0, total)?;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        completed += n as u64;
        progress(completed, total)?;
    }
    Ok(crate::extract::hex_digest(&hasher))
}

/// Verifies that the file's SHA-256 matches `expected_hex` (case-insensitive,
/// surrounding whitespace ignored).
pub fn verify_archive_digest(path: &Path, expected_hex: &str) -> Result<(), ArchiveError> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ArchiveError::DigestMismatch {
            expected: expected_hex.to_string(),
            actual: "<invalid expected digest>".to_string(),
        });
    }
    let actual = sha256_file(path)?;
    if actual != expected {
        return Err(ArchiveError::DigestMismatch { expected, actual });
    }
    Ok(())
}

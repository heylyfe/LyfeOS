use std::fmt;
use std::path::PathBuf;

/// Errors returned by archive operations. Every variant has a human-readable
/// message that names the offending entry or path where applicable.
#[derive(Debug)]
pub enum ArchiveError {
    /// Underlying I/O failure while reading the archive or writing output.
    Io(std::io::Error),
    /// The archive is malformed, truncated, or fails its own checksums.
    CorruptArchive {
        format: &'static str,
        detail: String,
    },
    /// The entry uses a compression method this build does not support.
    UnsupportedCompression {
        format: &'static str,
        method: String,
    },
    /// The archive is encrypted and no password was given.
    Encrypted { format: &'static str },
    /// The password does not open the archive (or the encrypted data is damaged:
    /// the formats cannot always tell the two apart).
    WrongPassword { format: &'static str },
    /// Nothing was given to put in a new archive, or an item has no name.
    NothingToAdd,
    /// Two items would get the same name inside the new archive.
    DuplicateName(String),
    /// A valid but unsupported archive feature (e.g. multi-disk zip).
    UnsupportedFeature {
        format: &'static str,
        detail: String,
    },
    /// An entry name is unsafe (traversal, absolute path, drive/ADS syntax...).
    InvalidEntryPath {
        entry: String,
        reason: &'static str,
    },
    /// An entry is a symlink/hardlink/reparse point and the policy is `Error`.
    SymlinkEntry { entry: String },
    /// Writing this entry would escape the extraction destination, e.g. through
    /// a pre-existing symlink inside the destination.
    EscapesDestination { entry: String },
    /// A configured extraction limit was exceeded.
    LimitExceeded {
        limit: &'static str,
        limit_value: u64,
        actual: u64,
    },
    /// The archive contains more entries than `max_entries`.
    TooManyEntries { max: usize, actual: usize },
    /// The extraction destination exists but is not a directory.
    DestinationNotDirectory(PathBuf),
    /// The extraction destination itself is a symlink.
    DestinationSymlink(PathBuf),
    /// The output file already exists and the overwrite policy is `Error`.
    AlreadyExists(PathBuf),
    OverwriteConfirmationRequired(PathBuf),
    Cancelled,
    /// Overwriting this path is unsafe (it is a symlink or not a regular file).
    UnsafeOverwrite(PathBuf),
    /// Extracted data does not match the checksum stored in the archive.
    ChecksumMismatch { entry: String },
    /// The archive file does not match the expected SHA-256 digest.
    DigestMismatch { expected: String, actual: String },
    /// The archive format could not be recognised.
    UnknownFormat(PathBuf),
}

impl ArchiveError {
    pub(crate) fn corrupt(format: &'static str, detail: impl Into<String>) -> Self {
        ArchiveError::CorruptArchive {
            format,
            detail: detail.into(),
        }
    }

    pub(crate) fn invalid_path(entry: &str, reason: &'static str) -> Self {
        ArchiveError::InvalidEntryPath {
            entry: entry.to_string(),
            reason,
        }
    }
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArchiveError::Io(e) => write!(f, "I/O error: {e}"),
            ArchiveError::CorruptArchive { format, detail } => {
                write!(f, "corrupt {format} archive: {detail}")
            }
            ArchiveError::UnsupportedCompression { format, method } => write!(
                f,
                "unsupported compression method '{method}' in {format} archive"
            ),
            ArchiveError::Encrypted { format } => {
                write!(f, "this {format} archive needs a password")
            }
            ArchiveError::WrongPassword { format } => write!(
                f,
                "that password does not open this {format} archive (or the archive is damaged)"
            ),
            ArchiveError::NothingToAdd => write!(f, "there is nothing to put in the archive"),
            ArchiveError::DuplicateName(name) => {
                write!(f, "two items would both be called '{name}' in the archive")
            }
            ArchiveError::UnsupportedFeature { format, detail } => {
                write!(f, "unsupported {format} feature: {detail}")
            }
            ArchiveError::InvalidEntryPath { entry, reason } => {
                write!(f, "unsafe entry path '{entry}': {reason}")
            }
            ArchiveError::SymlinkEntry { entry } => write!(
                f,
                "entry '{entry}' is a symlink/hardlink; link entries are never extracted"
            ),
            ArchiveError::EscapesDestination { entry } => write!(
                f,
                "entry '{entry}' would be written outside the extraction destination"
            ),
            ArchiveError::LimitExceeded {
                limit,
                limit_value,
                actual,
            } => write!(
                f,
                "extraction limit '{limit}' exceeded: limit {limit_value} bytes, reached {actual} bytes"
            ),
            ArchiveError::TooManyEntries { max, actual } => write!(
                f,
                "archive contains at least {actual} entries, limit is {max}"
            ),
            ArchiveError::DestinationNotDirectory(p) => {
                write!(f, "extraction destination '{}' is not a directory", p.display())
            }
            ArchiveError::DestinationSymlink(p) => write!(
                f,
                "extraction destination '{}' is a symlink; refusing to extract through it",
                p.display()
            ),
            ArchiveError::AlreadyExists(p) => write!(
                f,
                "output file '{}' already exists and overwrite policy is 'error'",
                p.display()
            ),
            ArchiveError::OverwriteConfirmationRequired(p) => write!(
                f,
                "output file '{}' already exists; explicit overwrite confirmation is required",
                p.display()
            ),
            ArchiveError::Cancelled => write!(f, "cancelled by user"),
            ArchiveError::UnsafeOverwrite(p) => write!(
                f,
                "refusing to overwrite '{}': it is a symlink or not a regular file",
                p.display()
            ),
            ArchiveError::ChecksumMismatch { entry } => write!(
                f,
                "checksum mismatch for entry '{entry}': archive data is corrupt"
            ),
            ArchiveError::DigestMismatch { expected, actual } => write!(
                f,
                "archive SHA-256 mismatch: expected {expected}, got {actual}"
            ),
            ArchiveError::UnknownFormat(p) => write!(
                f,
                "unrecognised archive format for '{}'; supported: zip, tar, tar.gz, 7z",
                p.display()
            ),
        }
    }
}

impl std::error::Error for ArchiveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ArchiveError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for ArchiveError {
    fn from(e: std::io::Error) -> Self {
        ArchiveError::Io(e)
    }
}

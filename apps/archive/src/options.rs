//! Extraction options, limits, and the extraction report.

use std::path::PathBuf;

/// Behaviour when an output file already exists in the destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OverwriteBehavior {
    /// Fail the extraction with [`ArchiveError::AlreadyExists`](crate::ArchiveError::AlreadyExists).
    /// This is the safe default.
    #[default]
    Error,
    /// Keep the existing file, skip the entry, and record it in the report.
    Skip,
    /// Ask the supplied [`ExtractionControl`](crate::ExtractionControl) before
    /// replacing a regular file. Without confirmation, extraction fails with
    /// [`ArchiveError::OverwriteConfirmationRequired`](crate::ArchiveError::OverwriteConfirmationRequired).
    /// Symlinks and non-regular files are always refused.
    Replace,
}

/// Behaviour when an archive entry is a symlink, hardlink, or reparse point.
/// Link entries are never created on disk under any policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SymlinkPolicy {
    /// Skip link entries and record them in the report. This is the default.
    #[default]
    Skip,
    /// Fail the whole extraction with
    /// [`ArchiveError::SymlinkEntry`](crate::ArchiveError::SymlinkEntry).
    Error,
}

/// Resource limits applied during extraction. All limits are enforced while
/// streaming; reaching one aborts the extraction with
/// [`ArchiveError::LimitExceeded`](crate::ArchiveError::LimitExceeded) and the
/// partially written file is deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractionLimits {
    /// Maximum number of entries in one archive.
    pub max_entries: usize,
    /// Maximum size of a single extracted entry in bytes.
    pub max_entry_size_bytes: u64,
    /// Maximum total bytes written across all entries.
    pub max_total_size_bytes: u64,
    /// Maximum ratio of uncompressed to compressed size for an entry, checked
    /// up front when the archive declares both sizes (zip, 7z). Entries
    /// smaller than 4096 bytes are exempt so tiny files are not penalised.
    /// Set to `u64::MAX` to disable.
    pub max_compression_ratio: u64,
}

impl Default for ExtractionLimits {
    fn default() -> Self {
        ExtractionLimits {
            max_entries: 100_000,
            max_entry_size_bytes: 1 << 30,       // 1 GiB per entry
            max_total_size_bytes: 8 << 30,       // 8 GiB total
            max_compression_ratio: 1000,
        }
    }
}

/// A password that never shows up in debug output.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(pub String);

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Password(***)")
    }
}

/// Options for [`extract_archive`](crate::extract_archive).
#[derive(Debug, Clone, Default)]
pub struct ExtractionOptions {
    pub limits: ExtractionLimits,
    pub overwrite: OverwriteBehavior,
    pub symlinks: SymlinkPolicy,
    /// Used only for the entries that are encrypted (zip and 7z).
    pub password: Option<Password>,
}

/// Why an entry was not extracted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// Symlink, hardlink, or reparse point entry (see [`SymlinkPolicy`]).
    Link,
    /// Special file (device, fifo, socket...); never created.
    SpecialFile,
    /// 7z anti-item (deletion marker).
    AntiItem,
    /// Output existed and [`OverwriteBehavior::Skip`] was set.
    AlreadyExists,
}

/// One entry that was not written to disk.
#[derive(Debug, Clone)]
pub struct SkippedEntry {
    pub name: String,
    pub reason: SkipReason,
}

/// Integrity record for one extracted file.
#[derive(Debug, Clone)]
pub struct EntryReport {
    /// Path relative to the extraction destination.
    pub path: PathBuf,
    pub size_bytes: u64,
    /// Lowercase hex SHA-256 of the extracted content.
    pub sha256: String,
}

/// Result of a successful extraction.
#[derive(Debug, Clone)]
pub struct ExtractionReport {
    /// Lowercase hex SHA-256 of the whole archive file.
    pub archive_sha256: String,
    /// Files that were written, in archive order.
    pub entries: Vec<EntryReport>,
    /// Entries that were deliberately not written.
    pub skipped: Vec<SkippedEntry>,
    /// Total bytes written across all entries.
    pub total_bytes_written: u64,
}

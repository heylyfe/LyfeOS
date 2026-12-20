//! Format-specific extraction backends and the shared planning/streaming core.
//!
//! Every backend works in two passes:
//! 1. **Plan**: read entry metadata only and validate every entry name,
//!    link type, and declared size against the configured limits. Any hostile
//!    entry aborts before a single byte is written.
//! 2. **Extract**: stream each planned entry to disk through a metering pump
//!    that enforces the byte limits, computes SHA-256, and deletes partial
//!    files on failure.

pub(crate) mod sevenz;
pub(crate) mod tar;
pub(crate) mod zip;

use std::io::Read;

use sha2::{Digest, Sha256};

use crate::dest::{Destination, ExistingFile};
use crate::error::ArchiveError;
use crate::options::{
    EntryReport, ExtractionLimits, ExtractionOptions, SkipReason, SkippedEntry, SymlinkPolicy,
};
use crate::path::validate_entry_name;

/// Metadata for one archive entry, normalised across formats.
pub(crate) struct RawEntry {
    pub name: String,
    pub is_dir: bool,
    /// Symlink, hardlink, or reparse point.
    pub is_link: bool,
    /// Device, fifo, socket, or other special file.
    pub is_special: bool,
    /// 7z anti-item (deletion marker).
    pub is_anti_item: bool,
    pub declared_size: u64,
    /// Compressed size when the format declares it (used for the ratio cap).
    pub compressed_size: Option<u64>,
}

pub(crate) enum PlanAction {
    Directory,
    File,
    Skip(SkipReason),
}

pub(crate) struct PlannedEntry {
    pub name: String,
    pub rel: std::path::PathBuf,
    pub action: PlanAction,
}

/// Validates all entries up front and returns the extraction plan. Skipped
/// entries stay in the plan as [`PlanAction::Skip`] and are recorded in the
/// report when applied. Any unsafe name or limit violation aborts here,
/// before anything is written to disk.
pub(crate) fn plan_entries(
    raw_entries: impl IntoIterator<Item = RawEntry>,
    options: &ExtractionOptions,
) -> Result<Vec<PlannedEntry>, ArchiveError> {
    let limits = &options.limits;
    let mut plan = Vec::new();
    let mut count = 0usize;

    for raw in raw_entries {
        count += 1;
        if count > limits.max_entries {
            return Err(ArchiveError::TooManyEntries {
                max: limits.max_entries,
                actual: count,
            });
        }

        if raw.is_anti_item {
            plan.push(PlannedEntry {
                name: raw.name,
                rel: std::path::PathBuf::new(),
                action: PlanAction::Skip(SkipReason::AntiItem),
            });
            continue;
        }

        let rel = validate_entry_name(&raw.name)?;

        if raw.is_link {
            match options.symlinks {
                SymlinkPolicy::Error => {
                    return Err(ArchiveError::SymlinkEntry { entry: raw.name })
                }
                SymlinkPolicy::Skip => {
                    plan.push(PlannedEntry {
                        name: raw.name,
                        rel,
                        action: PlanAction::Skip(SkipReason::Link),
                    });
                    continue;
                }
            }
        }
        if raw.is_special {
            plan.push(PlannedEntry {
                name: raw.name,
                rel,
                action: PlanAction::Skip(SkipReason::SpecialFile),
            });
            continue;
        }

        let action = if raw.is_dir {
            PlanAction::Directory
        } else {
            check_declared_limits(&raw, limits)?;
            PlanAction::File
        };
        plan.push(PlannedEntry {
            name: raw.name,
            rel,
            action,
        });
    }
    Ok(plan)
}

fn check_declared_limits(raw: &RawEntry, limits: &ExtractionLimits) -> Result<(), ArchiveError> {
    if raw.declared_size > limits.max_entry_size_bytes {
        return Err(ArchiveError::LimitExceeded {
            limit: "max_entry_size_bytes",
            limit_value: limits.max_entry_size_bytes,
            actual: raw.declared_size,
        });
    }
    if let Some(compressed) = raw.compressed_size {
        const RATIO_FLOOR: u64 = 4096;
        if compressed > 0
            && raw.declared_size >= RATIO_FLOOR
            && raw.declared_size / compressed > limits.max_compression_ratio
        {
            return Err(ArchiveError::LimitExceeded {
                limit: "max_compression_ratio",
                limit_value: limits.max_compression_ratio,
                actual: raw.declared_size / compressed,
            });
        }
    }
    Ok(())
}

/// Streams planned entries to disk, enforcing limits and hashing content.
pub(crate) struct Extractor<'a> {
    dest: &'a Destination,
    options: &'a ExtractionOptions,
    pub entries: Vec<EntryReport>,
    pub skipped: Vec<SkippedEntry>,
    pub total_bytes: u64,
}

impl<'a> Extractor<'a> {
    pub(crate) fn new(dest: &'a Destination, options: &'a ExtractionOptions) -> Self {
        Extractor {
            dest,
            options,
            entries: Vec::new(),
            skipped: Vec::new(),
            total_bytes: 0,
        }
    }

    /// Applies one planned entry. `reader` yields the entry's decompressed
    /// content (empty for directories). `map_read_error` converts format
    /// specific read failures into [`ArchiveError`].
    pub(crate) fn apply(
        &mut self,
        plan: &PlannedEntry,
        reader: &mut dyn Read,
        map_read_error: &dyn Fn(std::io::Error, &str) -> ArchiveError,
    ) -> Result<(), ArchiveError> {
        match &plan.action {
            PlanAction::Directory => self.dest.create_directory(&plan.rel, &plan.name),
            PlanAction::Skip(reason) => {
                // The reader must be drained even for skipped entries: in
                // solid archives (7z, tar.gz) later entries depend on earlier
                // stream position. Drained bytes still count toward the total
                // cap so a skipped bomb entry cannot bypass the limits.
                drain(reader, &mut self.total_bytes, &self.options.limits, &plan.name, map_read_error)?;
                self.skipped.push(SkippedEntry {
                    name: plan.name.clone(),
                    reason: *reason,
                });
                Ok(())
            }
            PlanAction::File => self.write_file(plan, reader, map_read_error),
        }
    }

    fn write_file(
        &mut self,
        plan: &PlannedEntry,
        reader: &mut dyn Read,
        map_read_error: &dyn Fn(std::io::Error, &str) -> ArchiveError,
    ) -> Result<(), ArchiveError> {
        match self
            .dest
            .open_output(&plan.rel, &plan.name, self.options.overwrite)?
        {
            ExistingFile::Skip => {
                drain(
                    reader,
                    &mut self.total_bytes,
                    &self.options.limits,
                    &plan.name,
                    map_read_error,
                )?;
                self.skipped.push(SkippedEntry {
                    name: plan.name.clone(),
                    reason: SkipReason::AlreadyExists,
                });
                Ok(())
            }
            ExistingFile::Write(mut file) => {
                match pump(
                    reader,
                    &mut file,
                    &mut self.total_bytes,
                    &self.options.limits,
                    &plan.name,
                    map_read_error,
                ) {
                    Ok((size, sha256)) => {
                        self.entries.push(EntryReport {
                            path: plan.rel.clone(),
                            size_bytes: size,
                            sha256,
                        });
                        Ok(())
                    }
                    Err(e) => {
                        self.dest.cleanup_partial(&plan.rel);
                        Err(e)
                    }
                }
            }
        }
    }
}

/// Copies `reader` to `writer` in 64 KiB chunks while enforcing the byte
/// limits and computing SHA-256. Never buffers a whole entry in memory.
fn pump(
    reader: &mut dyn Read,
    writer: &mut impl std::io::Write,
    total: &mut u64,
    limits: &ExtractionLimits,
    entry_name: &str,
    map_read_error: &dyn Fn(std::io::Error, &str) -> ArchiveError,
) -> Result<(u64, String), ArchiveError> {
    let mut hasher = Sha256::new();
    let mut entry_bytes = 0u64;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| map_read_error(e, entry_name))?;
        if n == 0 {
            break;
        }
        entry_bytes += n as u64;
        *total += n as u64;
        if entry_bytes > limits.max_entry_size_bytes {
            return Err(ArchiveError::LimitExceeded {
                limit: "max_entry_size_bytes",
                limit_value: limits.max_entry_size_bytes,
                actual: entry_bytes,
            });
        }
        if *total > limits.max_total_size_bytes {
            return Err(ArchiveError::LimitExceeded {
                limit: "max_total_size_bytes",
                limit_value: limits.max_total_size_bytes,
                actual: *total,
            });
        }
        hasher.update(&buf[..n]);
        writer.write_all(&buf[..n])?;
    }
    Ok((entry_bytes, hex_digest(&hasher)))
}

/// Reads and discards an entry stream while enforcing the total byte cap.
fn drain(
    reader: &mut dyn Read,
    total: &mut u64,
    limits: &ExtractionLimits,
    entry_name: &str,
    map_read_error: &dyn Fn(std::io::Error, &str) -> ArchiveError,
) -> Result<(), ArchiveError> {
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| map_read_error(e, entry_name))?;
        if n == 0 {
            return Ok(());
        }
        *total += n as u64;
        if *total > limits.max_total_size_bytes {
            return Err(ArchiveError::LimitExceeded {
                limit: "max_total_size_bytes",
                limit_value: limits.max_total_size_bytes,
                actual: *total,
            });
        }
    }
}

pub(crate) fn hex_digest(hasher: &Sha256) -> String {
    let digest = hasher.clone().finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Maps a zip `Read` failure to a clear error. The zip crate reports CRC
/// failures as `InvalidData` with the message "Invalid checksum".
pub(crate) fn map_zip_read_error(e: std::io::Error, entry: &str) -> ArchiveError {
    if e.kind() == std::io::ErrorKind::InvalidData {
        let msg = e.to_string();
        if msg.to_ascii_lowercase().contains("checksum") {
            return ArchiveError::ChecksumMismatch {
                entry: entry.to_string(),
            };
        }
        return ArchiveError::corrupt("zip", msg);
    }
    ArchiveError::Io(e)
}

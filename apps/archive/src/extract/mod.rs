//! Format-specific extraction backends and the shared planning/streaming core.
//!
//! Every backend works in two passes:
//! 1. **Plan**: read entry metadata only and validate every entry name,
//!    link type, and declared size against the configured limits. Any hostile
//!    entry aborts before a single byte is written.
//! 2. **Extract**: stream each planned entry to disk through a metering pump
//!    that enforces the byte limits, computes SHA-256, and deletes partial
//!    files on failure.

pub(crate) mod gz;
pub(crate) mod sevenz;
pub(crate) mod tar;
pub(crate) mod zip;

use std::io::Read;
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use crate::control::{ExtractionControl, ExtractionPhase, ExtractionProgress};
use crate::dest::{Destination, ExistingFile, OutputFile};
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
    pub modified: Option<SystemTime>,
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
    pub declared_size: u64,
    pub modified: Option<SystemTime>,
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
        let declared_size = raw.declared_size;
        let modified = raw.modified;

        if raw.is_anti_item {
            plan.push(PlannedEntry {
                name: raw.name,
                rel: std::path::PathBuf::new(),
                action: PlanAction::Skip(SkipReason::AntiItem),
                declared_size,
                modified,
            });
            continue;
        }

        // `tar czf x.tgz .` starts with `./`, the destination itself.
        let itself = raw.is_dir
            && raw.name.contains('.')
            && raw.name.split(['/', '\\']).all(|part| matches!(part, "" | "."))
            && !raw.name.starts_with(['/', '\\']);
        let rel = if itself {
            std::path::PathBuf::new()
        } else {
            validate_entry_name(&raw.name)?
        };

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
                        declared_size,
                        modified,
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
                declared_size,
                modified,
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
            declared_size,
            modified,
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
    control: &'a mut dyn ExtractionControl,
    pub entries: Vec<EntryReport>,
    pub skipped: Vec<SkippedEntry>,
    pub total_bytes: u64,
    total_entries: usize,
    total_bytes_expected: u64,
    completed_entries: usize,
}

impl<'a> Extractor<'a> {
    pub(crate) fn new(
        dest: &'a Destination,
        options: &'a ExtractionOptions,
        control: &'a mut dyn ExtractionControl,
    ) -> Self {
        Extractor {
            dest,
            options,
            control,
            entries: Vec::new(),
            skipped: Vec::new(),
            total_bytes: 0,
            total_entries: 0,
            total_bytes_expected: 0,
            completed_entries: 0,
        }
    }

    pub(crate) fn start(&mut self, plan: &[PlannedEntry]) -> Result<(), ArchiveError> {
        self.total_entries = plan.len();
        self.total_bytes_expected = plan.iter().fold(0u64, |total, entry| {
            total.saturating_add(entry.declared_size)
        });
        self.control.progress(ExtractionProgress::planning(
            self.total_entries,
            self.total_bytes_expected,
        ))
    }

    pub(crate) fn finish(&mut self) -> Result<(), ArchiveError> {
        self.control.progress(ExtractionProgress {
            phase: ExtractionPhase::Completed,
            entry_index: self.total_entries,
            completed_entries: self.completed_entries,
            total_entries: self.total_entries,
            current_entry: None,
            current_entry_bytes: 0,
            current_entry_size: 0,
            total_bytes_processed: self.total_bytes,
            total_bytes_expected: self.total_bytes_expected,
        })
    }

    pub(crate) fn apply(
        &mut self,
        plan: &PlannedEntry,
        reader: &mut dyn Read,
        map_read_error: &dyn Fn(std::io::Error, &str) -> ArchiveError,
    ) -> Result<(), ArchiveError> {
        let entry_index = self.completed_entries;
        self.emit_entry(plan, entry_index, 0)?;
        let result = match &plan.action {
            PlanAction::Directory => self.dest.create_directory(&plan.rel, &plan.name),
            PlanAction::Skip(reason) => {
                self.drain(reader, plan, map_read_error)?;
                self.skipped.push(SkippedEntry {
                    name: plan.name.clone(),
                    reason: *reason,
                });
                Ok(())
            }
            PlanAction::File => self.write_file(plan, reader, map_read_error),
        };
        if result.is_ok() {
            self.completed_entries += 1;
        }
        result
    }

    fn emit_entry(
        &mut self,
        plan: &PlannedEntry,
        entry_index: usize,
        entry_bytes: u64,
    ) -> Result<(), ArchiveError> {
        self.control.progress(ExtractionProgress {
            phase: ExtractionPhase::Extracting,
            entry_index,
            completed_entries: self.completed_entries,
            total_entries: self.total_entries,
            current_entry: Some(plan.name.as_str()),
            current_entry_bytes: entry_bytes,
            current_entry_size: plan.declared_size,
            total_bytes_processed: self.total_bytes,
            total_bytes_expected: self.total_bytes_expected,
        })
    }

    fn write_file(
        &mut self,
        plan: &PlannedEntry,
        reader: &mut dyn Read,
        map_read_error: &dyn Fn(std::io::Error, &str) -> ArchiveError,
    ) -> Result<(), ArchiveError> {
        match self.dest.open_output(
            &plan.rel,
            &plan.name,
            self.options.overwrite,
            &mut *self.control,
        )? {
            ExistingFile::Skip => {
                self.drain(reader, plan, map_read_error)?;
                self.skipped.push(SkippedEntry {
                    name: plan.name.clone(),
                    reason: SkipReason::AlreadyExists,
                });
                Ok(())
            }
            ExistingFile::Write(output) => {
                let OutputFile {
                    mut file,
                    temporary,
                    destination,
                } = output;
                let cleanup = temporary.clone().unwrap_or_else(|| destination.clone());
                match self.pump(reader, &mut file, plan, map_read_error) {
                    Ok((size, sha256)) => {
                        // A date that cannot be set is no reason to lose the file.
                        if let Some(modified) = plan.modified {
                            let _ = file.set_modified(modified);
                        }
                        // Only a file that replaces another must be on the disk
                        // first. For thousands of new ones the wait adds up.
                        if temporary.is_some() {
                            if let Err(error) = file.sync_all() {
                                drop(file);
                                self.dest.cleanup_output(&cleanup);
                                return Err(error.into());
                            }
                        }
                        drop(file);
                        if let Some(temporary) = temporary {
                            if let Err(error) = self.dest.commit_replace(&temporary, &destination) {
                                self.dest.cleanup_output(&cleanup);
                                return Err(error);
                            }
                        }
                        self.entries.push(EntryReport {
                            path: plan.rel.clone(),
                            size_bytes: size,
                            sha256,
                        });
                        Ok(())
                    }
                    Err(error) => {
                        drop(file);
                        self.dest.cleanup_output(&cleanup);
                        Err(error)
                    }
                }
            }
        }
    }

    fn pump(
        &mut self,
        reader: &mut dyn Read,
        writer: &mut dyn std::io::Write,
        plan: &PlannedEntry,
        map_read_error: &dyn Fn(std::io::Error, &str) -> ArchiveError,
    ) -> Result<(u64, String), ArchiveError> {
        let limits = self.options.limits;
        let mut hasher = Sha256::new();
        let mut entry_bytes = 0u64;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| map_read_error(e, &plan.name))?;
            if n == 0 {
                break;
            }
            entry_bytes += n as u64;
            self.total_bytes += n as u64;
            if entry_bytes > limits.max_entry_size_bytes {
                return Err(ArchiveError::LimitExceeded {
                    limit: "max_entry_size_bytes",
                    limit_value: limits.max_entry_size_bytes,
                    actual: entry_bytes,
                });
            }
            if self.total_bytes > limits.max_total_size_bytes {
                return Err(ArchiveError::LimitExceeded {
                    limit: "max_total_size_bytes",
                    limit_value: limits.max_total_size_bytes,
                    actual: self.total_bytes,
                });
            }
            hasher.update(&buf[..n]);
            writer.write_all(&buf[..n])?;
            self.emit_entry(plan, self.completed_entries, entry_bytes)?;
        }
        Ok((entry_bytes, hex_digest(&hasher)))
    }

    fn drain(
        &mut self,
        reader: &mut dyn Read,
        plan: &PlannedEntry,
        map_read_error: &dyn Fn(std::io::Error, &str) -> ArchiveError,
    ) -> Result<(), ArchiveError> {
        let limits = self.options.limits;
        let mut entry_bytes = 0u64;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| map_read_error(e, &plan.name))?;
            if n == 0 {
                return Ok(());
            }
            entry_bytes += n as u64;
            self.total_bytes += n as u64;
            if self.total_bytes > limits.max_total_size_bytes {
                return Err(ArchiveError::LimitExceeded {
                    limit: "max_total_size_bytes",
                    limit_value: limits.max_total_size_bytes,
                    actual: self.total_bytes,
                });
            }
            self.emit_entry(plan, self.completed_entries, entry_bytes)?;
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

use std::path::{Path, PathBuf};

use crate::ArchiveError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtractionPhase {
    Hashing,
    Planning,
    Extracting,
    Completed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtractionProgress<'a> {
    pub phase: ExtractionPhase,
    pub entry_index: usize,
    pub completed_entries: usize,
    pub total_entries: usize,
    pub current_entry: Option<&'a str>,
    pub current_entry_bytes: u64,
    pub current_entry_size: u64,
    pub total_bytes_processed: u64,
    pub total_bytes_expected: u64,
}

impl ExtractionProgress<'static> {
    pub(crate) fn hashing(current_entry_bytes: u64, current_entry_size: u64) -> Self {
        Self {
            phase: ExtractionPhase::Hashing,
            entry_index: 0,
            completed_entries: 0,
            total_entries: 0,
            current_entry: None,
            current_entry_bytes,
            current_entry_size,
            total_bytes_processed: 0,
            total_bytes_expected: 0,
        }
    }

    pub(crate) fn planning(total_entries: usize, total_bytes_expected: u64) -> Self {
        Self {
            phase: ExtractionPhase::Planning,
            entry_index: 0,
            completed_entries: 0,
            total_entries,
            current_entry: None,
            current_entry_bytes: 0,
            current_entry_size: 0,
            total_bytes_processed: 0,
            total_bytes_expected,
        }
    }
}

impl ExtractionProgress<'_> {
    pub fn current_percent(&self) -> Option<f64> {
        percentage(self.current_entry_bytes, self.current_entry_size)
    }

    pub fn total_percent(&self) -> Option<f64> {
        if self.phase == ExtractionPhase::Completed {
            Some(100.0)
        } else {
            percentage(self.total_bytes_processed, self.total_bytes_expected)
        }
    }
}

fn percentage(completed: u64, total: u64) -> Option<f64> {
    if total == 0 {
        None
    } else {
        Some((completed as f64 / total as f64 * 100.0).clamp(0.0, 100.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverwriteDecision {
    Skip,
    Replace,
}

pub trait ExtractionControl {
    fn progress(&mut self, _progress: ExtractionProgress<'_>) -> Result<(), ArchiveError> {
        Ok(())
    }

    fn confirm_overwrite(&mut self, path: &Path) -> Result<OverwriteDecision, ArchiveError> {
        Err(ArchiveError::OverwriteConfirmationRequired(PathBuf::from(
            path,
        )))
    }
}

pub(crate) struct NoopControl;

impl ExtractionControl for NoopControl {}

use crate::image::{decode_png, ClipboardPayload, Frame, ImageError};
use std::collections::VecDeque;
use std::error::Error;
use std::fmt;
use std::sync::Arc;

pub const CAPTURE_HISTORY_LIMIT: usize = 20;
pub const CAPTURE_HISTORY_MEMORY_BUDGET: usize = 64 * 1024 * 1024;
pub const CAPTURE_THUMBNAIL_SIZE: u32 = 160;

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    png: Arc<[u8]>,
    thumbnail: Frame,
    width: u32,
    height: u32,
}

impl HistoryEntry {
    pub fn png(&self) -> &[u8] {
        &self.png
    }

    pub fn thumbnail(&self) -> &Frame {
        &self.thumbnail
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn to_payload(&self) -> Result<ClipboardPayload, ImageError> {
        ClipboardPayload::new(decode_png(&self.png)?)
    }

    fn byte_len(&self) -> usize {
        self.png.len() + self.thumbnail.byte_len()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryError {
    Image(ImageError),
    EntryTooLarge { bytes: usize, budget: usize },
}

impl fmt::Display for HistoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Image(error) => write!(formatter, "could not record capture history: {error}"),
            Self::EntryTooLarge { bytes, budget } => write!(
                formatter,
                "capture needs {bytes} history bytes; the per-entry budget is {budget}"
            ),
        }
    }
}

impl Error for HistoryError {}

impl From<ImageError> for HistoryError {
    fn from(error: ImageError) -> Self {
        Self::Image(error)
    }
}

#[derive(Debug)]
pub struct CaptureHistory {
    entries: VecDeque<HistoryEntry>,
    memory_bytes: usize,
    limit: usize,
    memory_budget: usize,
    recopy_cursor: usize,
}

impl Default for CaptureHistory {
    fn default() -> Self {
        Self::with_limits(CAPTURE_HISTORY_LIMIT, CAPTURE_HISTORY_MEMORY_BUDGET)
    }
}

impl CaptureHistory {
    pub fn with_limits(limit: usize, memory_budget: usize) -> Self {
        assert!(limit > 0, "history limit must be non-zero");
        Self {
            entries: VecDeque::new(),
            memory_bytes: 0,
            limit,
            memory_budget,
            recopy_cursor: 0,
        }
    }

    pub fn push_frame(&mut self, frame: &Frame) -> Result<(), HistoryError> {
        self.recopy_cursor = 0;
        let entry = HistoryEntry {
            png: frame.encode_png()?.into(),
            thumbnail: frame.thumbnail(CAPTURE_THUMBNAIL_SIZE)?,
            width: frame.width(),
            height: frame.height(),
        };
        let bytes = entry.byte_len();
        if bytes > self.memory_budget {
            return Err(HistoryError::EntryTooLarge {
                bytes,
                budget: self.memory_budget,
            });
        }
        while !self.entries.is_empty()
            && (self.entries.len() >= self.limit || self.memory_bytes + bytes > self.memory_budget)
        {
            if let Some(removed) = self.entries.pop_front() {
                self.memory_bytes -= removed.byte_len();
            }
        }
        self.memory_bytes += bytes;
        self.entries.push_back(entry);
        Ok(())
    }

    pub fn previous(&self) -> Option<&HistoryEntry> {
        self.entries.back()
    }

    pub fn previous_payload(&self) -> Result<Option<ClipboardPayload>, ImageError> {
        self.previous().map(HistoryEntry::to_payload).transpose()
    }

    pub fn recopy_payload(&self) -> Result<Option<ClipboardPayload>, ImageError> {
        self.entries()
            .nth(self.recopy_cursor)
            .map(HistoryEntry::to_payload)
            .transpose()
    }

    pub fn mark_recopied(&mut self) {
        if !self.entries.is_empty() {
            self.recopy_cursor = (self.recopy_cursor + 1).min(self.entries.len() - 1);
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = &HistoryEntry> {
        self.entries.iter().rev()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn memory_bytes(&self) -> usize {
        self.memory_bytes
    }
}
